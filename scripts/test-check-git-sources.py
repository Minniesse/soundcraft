#!/usr/bin/env python3
"""Exercise the git source check on isolated Cargo files."""

from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("check-git-sources.py")


class CheckGitSources(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        (self.root / "scripts").mkdir()
        self.script = self.root / "scripts" / SCRIPT.name
        shutil.copyfile(SCRIPT, self.script)
        (self.root / "Cargo.toml").write_text(
            '[package]\nname = "test-workspace"\nversion = "0.1.0"\nedition = "2021"\n',
            encoding="utf-8",
        )
        (self.root / "src").mkdir()
        (self.root / "src" / "lib.rs").touch()
        self.lock()

    def lock(self, extra=""):
        (self.root / "Cargo.lock").write_text(
            'version = 3\n[[package]]\nname = "test-workspace"\nversion = "0.1.0"\n' + extra,
            encoding="utf-8",
        )

    def run_guard(self):
        return subprocess.run([sys.executable, self.script], capture_output=True, text=True, check=False)

    def assert_refused(self, message):
        result = self.run_guard()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn(message, result.stderr)

    def config(self, value):
        (self.root / ".cargo").mkdir()
        (self.root / ".cargo" / "config.toml").write_text(value, encoding="utf-8")

    def test_clean_workspace_passes(self):
        result = self.run_guard()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_unapproved_git_source_is_refused(self):
        self.lock(
            '\n[[package]]\nname = "other"\nversion = "0.1.0"\n'
            'source = "git+https://github.com/other/craft-libs#0123456789abcdef0123456789abcdef01234567"\n'
        )
        self.assert_refused("unapproved git sources")

    def test_multiple_craft_library_revisions_are_refused(self):
        extra = ""
        for name, pin in (("craft-audio", "a" * 40), ("craft-video", "b" * 40)):
            extra += (
                f'\n[[package]]\nname = "{name}"\nversion = "0.1.0"\n'
                f'source = "git+https://github.com/Minniesse/craft-libs?rev={pin}#{pin}"\n'
            )
        self.lock(extra)
        self.assert_refused("multiple Minniesse/craft-libs revisions")

    def test_cargo_config_patch_is_refused(self):
        self.config('[patch.crates-io]\nother = { path = "unapproved" }\n')
        self.assert_refused("overrides Cargo's locked sources")

    def test_cargo_config_replace_with_is_refused(self):
        self.config('[source.crates-io]\nreplace-with = "other"\n[source.other]\ndirectory = "vendor"\n')
        self.assert_refused("replaces a Cargo source")


if __name__ == "__main__":
    unittest.main(verbosity=2)
