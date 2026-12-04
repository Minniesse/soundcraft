//! Tiny synthetic movies, generated in code (for tests, demos and screenshots; nothing binary is
//! committed). H.264 pictures are made of I_PCM macroblocks, so their decoded samples are known
//! exactly; ProRes comes from the bundled encoder and Motion JPEG from craft-video's `mjpeg` encoder. All
//! are muxed with the bundled MP4/MOV writer.

use crate::isobmff::{Brand, Mp4Writer, SampleEntry, TrackConfig, WriteSample, WriterOptions};
use crate::{Result, VideoError};
use std::io::Cursor;

#[cfg(feature = "patent-codecs")]
mod h264;
#[cfg(feature = "patent-codecs")]
pub use h264::{MB_H, MB_W, frame_color, h264_mp4, h264_mp4_with, test_pattern_mp4};

fn err(e: impl std::fmt::Display) -> VideoError {
    VideoError::Container(e.to_string())
}

/// A MOV with `n` ProRes 422 HQ frames (64x48) at 25 fps; frame i has luma 16 + 8 i (8-bit scale).
#[cfg(feature = "patent-codecs")]
pub fn prores_mov(n: usize) -> Result<Vec<u8>> {
    use crate::isobmff::FourCc;
    use crate::prores::{ChromaFormat, Encoder, Frame, Profile};
    let (w, h) = (64u32, 48u32);
    let mut enc = Encoder::new(Profile::Hq, w, h);
    let mut mw = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mov)).map_err(err)?;
    let t = mw.add_track(TrackConfig::new(SampleEntry::prores(FourCc(*b"apch"), w as u16, h as u16), 25)).map_err(err)?;
    for i in 0..n.min(10_000) {
        let mut f = Frame::new(w, h, ChromaFormat::Yuv422, 10, false).map_err(err)?;
        let y = ((16 + 8 * (i as u32 % 27)) << 2) as u16;
        f.y.iter_mut().for_each(|s| *s = y);
        let data = enc.encode(&f).map_err(err)?;
        mw.write_sample(t, WriteSample { data: &data, duration: 1, composition_offset: 0, is_sync: true }).map_err(err)?;
    }
    Ok(mw.finish().map_err(err)?.into_inner())
}

/// A MOV with `n` Motion JPEG frames (32x24) at 10 fps; frame i is grey level 30 i.
pub fn mjpeg_mov(n: usize) -> Result<Vec<u8>> {
    let (w, h) = (32u32, 24u32);
    let mut mw = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mov)).map_err(err)?;
    let t = mw.add_track(TrackConfig::new(SampleEntry::jpeg(w as u16, h as u16), 10)).map_err(err)?;
    let encoder = craft_video::mjpeg::Encoder::new(craft_video::mjpeg::EncoderConfig { quality: 95, ..Default::default() }).map_err(err)?;
    for i in 0..n.min(10_000) {
        let pixels = vec![(30 * (i % 9)) as u8; (w * h * 3) as usize];
        let jpg = encoder.encode(w, h, 3, &pixels).map_err(err)?;
        mw.write_sample(t, WriteSample { data: &jpg, duration: 1, composition_offset: 0, is_sync: true }).map_err(err)?;
    }
    Ok(mw.finish().map_err(err)?.into_inner())
}
