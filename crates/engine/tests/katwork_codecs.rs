//! The test subprocess encodes an original synthetic image and tone.
#![cfg(not(feature = "patent-codecs"))]

use std::path::PathBuf;
use std::process::Command;

use serde_json::json;
use soundcraft_engine::{Engine, io};

const DISABLED: &str = "codec not available in this build";

fn fixture(extension: &str, formats: &[&str], audio_only: bool) -> Vec<u8> {
    let tool = std::env::var_os("SOUNDCRAFT_FFMPEG").map_or_else(|| PathBuf::from("ffmpeg"), PathBuf::from);
    let mut cmd = Command::new(tool);
    cmd.args(["-v", "error", "-filter_threads", "1", "-filter_complex_threads", "1", "-threads", "1"]);
    if !audio_only {
        cmd.args(["-f", "lavfi", "-i", "testsrc2=size=64x48:rate=25"]);
    }
    cmd.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "0.12", "-threads", "1"]).args(formats);
    if matches!(extension, "mov" | "mp4") {
        cmd.args(["-movflags", "frag_keyframe+empty_moov"]);
    }
    let output = cmd.args(["-f", extension, "pipe:1"]).output().expect("FFmpeg is required for the codec fixtures");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

#[test]
fn excluded_video_cannot_fall_back_to_audio_when_oversize() {
    let mut bytes = fixture("mp4", &["-c:v", "libx264", "-tag:v", "avc1", "-c:a", "alac"], false);
    // Patch the visual sample entry's width and height, keeping the audio and samples intact.
    let avc = bytes.windows(8).position(|chunk| chunk == b"avc1\0\0\0\0").unwrap();
    assert_eq!(&bytes[avc + 28..avc + 32], &[0, 64, 0, 48]);
    bytes[avc + 28..avc + 32].copy_from_slice(&[0x20, 2, 0x20, 2]);

    let mut engine = Engine::default();
    let before = engine.session_arc();
    let name = "คลิป ภาพใหญ่.mp4";
    let result = io::import_video_bytes(&mut engine, name, bytes, 0);
    assert!(matches!(result, Err(ref e) if e.to_string().contains(DISABLED) && e.to_string().contains(name)), "{result:?}");
    assert!(std::sync::Arc::ptr_eq(&before, &engine.session_arc()), "refused import changed the session");
}

#[test]
fn patent_codecs_are_refused_cleanly() {
    let mut engine = Engine::default();
    let state = (engine.session().tracks.len(), engine.session().sources.len(), engine.session().videos.len());
    let movies = [
        ("คลิป AVC ร่วมเสียง.mp4", &["-c:v", "libx264", "-tag:v", "avc1", "-c:a", "alac"][..], "mp4"),
        ("คลิป AVC3.mp4", &["-c:v", "libx264", "-tag:v", "avc3", "-an"], "mp4"),
        ("คลิป HEVC.mp4", &["-c:v", "libx265", "-x265-params", "pools=1:frame-threads=1:log-level=error", "-tag:v", "hvc1", "-an"], "mp4"),
        ("คลิป HEV1.mp4", &["-c:v", "libx265", "-x265-params", "pools=1:frame-threads=1:log-level=error", "-tag:v", "hev1", "-an"], "mp4"),
        ("คลิป ProRes.mov", &["-c:v", "prores", "-profile:v", "2", "-an"], "mov"),
        ("คลิป MJPEG+AAC.mov", &["-c:v", "mjpeg", "-c:a", "aac"], "mov"),
    ];
    let mut failures = Vec::new();
    for (name, formats, ext) in movies {
        let result = io::import_video_bytes(&mut engine, name, fixture(ext, formats, false), 0);
        if !matches!(result, Err(ref e) if e.to_string().contains(DISABLED) && e.to_string().contains(name)) {
            failures.push(format!("{name}: {result:?}"));
        }
    }
    let name = "เสียง ทดสอบ.wav";
    let bytes = fixture("mp4", &["-c:a", "aac"], true);
    let aac = io::import_audio_bytes(&mut engine, name, &bytes, None, None, 0);
    if !matches!(aac, Err(ref e) if e.to_string().contains(DISABLED) && e.to_string().contains(name)) {
        failures.push(format!("{name}: {aac:?}"));
    }
    for (format, encoder) in [("adts", "aac"), ("ac3", "ac3"), ("eac3", "eac3")] {
        let name = format!("เสียง ทดสอบ.{format}");
        let bytes = fixture(format, &["-c:a", encoder], true);
        let result = io::import_audio_bytes(&mut engine, &name, &bytes, None, None, 0);
        if !matches!(result, Err(ref e) if e.to_string().contains(DISABLED) && e.to_string().contains(&name)) {
            failures.push(format!("{name}: {result:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!((engine.session().tracks.len(), engine.session().sources.len(), engine.session().videos.len()), state);
    let allowed = fixture("mov", &["-c:v", "mjpeg", "-an"], false);
    let imported = io::import_video_bytes(&mut engine, "คลิป ทดสอบ.mov", allowed, 0).expect("next import");
    assert_eq!(imported["video"]["info"]["decodable"], true);
}

#[test]
fn royalty_free_codecs_still_work() {
    let bytes = fixture("mov", &["-c:v", "mjpeg", "-an"], false);
    let mut movie = soundcraft_video::Movie::open(bytes).expect("open MJPEG");
    let first = movie.frame(0).expect("decode picture");
    assert_eq!((first.width, first.height, first.rgba.len()), (64, 48, 64 * 48 * 4));
    assert!(first.rgba.chunks_exact(4).any(|pixel| pixel[..3] != first.rgba[..3]), "the MJPEG frame should have more than one colour");

    let mut engine = Engine::default();
    let bytes = fixture("mp4", &["-c:a", "alac"], true);
    io::import_audio_bytes(&mut engine, "เสียง ALAC.m4a", &bytes, None, None, 0).expect("import ALAC");
    let source = engine.session().sources.last().expect("imported source");
    let audio = engine.session().pool.get(source.id).expect("decoded source");
    assert!(audio.buffer.channels.iter().flatten().any(|sample| sample.abs() > 0.05));
}

#[test]
fn sampler_refuses_excluded_audio_without_changing_the_session() {
    let mut engine = Engine::default();
    engine.execute("track.new", &json!({"kind": "instrument", "format": "stereo"})).expect("instrument track");
    let track = engine.session().tracks.last().expect("new track").id;
    let before = engine.session_arc();
    for (name, container, encoder) in [("เสียง AAC.m4a", "mp4", "aac"), ("เสียง Dolby.ac3", "ac3", "ac3")] {
        let bytes = fixture(container, &["-c:a", encoder], true);
        let result = io::load_sampler_bytes(&mut engine, track, name, &bytes);
        assert!(matches!(result, Err(ref e) if e.to_string().contains(DISABLED) && e.to_string().contains(name)), "{result:?}");
        assert!(std::sync::Arc::ptr_eq(&before, &engine.session_arc()), "refused sample changed the session");
    }
}

#[test]
fn prefixed_vorbis_imports_into_the_timeline_and_sampler() {
    // The Vorbis tone and prefixes are the Craft Libraries reduced-reader regression fixtures.
    let tone = include_bytes!("fixtures/katwork-tone.ogg");
    let mut engine = Engine::default();
    engine.execute("track.new", &json!({"kind": "instrument", "format": "stereo"})).expect("instrument track");
    let track = engine.session().tracks.last().expect("new track").id;
    let mut failures = Vec::new();
    for (name, prefix) in [
        ("เสียง Vorbis Dolby.ogg", [0x0b, 0x77, 0, 0, 0, 0x40, 0x40, 0]),
        ("เสียง Vorbis ADTS.ogg", [0xff, 0xf1, 0x50, 0x80, 0x06, 0x1f, 0xfc, 0]),
    ] {
        let bytes = [&prefix[..], tone].concat();
        match io::import_audio_bytes(&mut engine, name, &bytes, None, None, 0) {
            Ok(_) => {
                let source = engine.session().sources.last().expect("imported source");
                let audio = engine.session().pool.get(source.id).expect("decoded source");
                assert!(audio.buffer.channels.iter().flatten().any(|sample| sample.abs() > 0.01));
            }
            Err(error) => failures.push(format!("{name}: import returned {error}")),
        }
        let loaded = io::load_sampler_bytes(&mut engine, track, name, &bytes);
        if !matches!(loaded, Ok(ref result) if result["frames"].as_u64().is_some_and(|frames| frames > 0)) {
            failures.push(format!("{name}: sampler returned {loaded:?}"));
        }
        let malformed = io::import_audio_bytes(&mut engine, name, &prefix, None, None, 0).expect_err("incomplete frame");
        if malformed.to_string().contains(DISABLED) {
            failures.push(format!("{name}: an incomplete frame was called a disabled codec"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
