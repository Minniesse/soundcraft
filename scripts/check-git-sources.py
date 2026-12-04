#!/usr/bin/env python3
"""Verify the checked-in dependency origins and Cargo's locked resolution."""

from pathlib import Path
import re
import subprocess
import sys
import tomllib

STORYTOLD = "git+https://github.com/storytold/"
KATWORK = re.compile(r"git\+https://github\.com/Minniesse/craft-libs\?rev=([0-9a-f]{40})#\1")


def approved(source):
    return not source.startswith("git+") or source.startswith(STORYTOLD) or KATWORK.fullmatch(source) is not None


def main():
    root = Path(__file__).resolve().parent.parent
    for name in (".cargo/config", ".cargo/config.toml"):
        path = root / name
        if path.is_file():
            overrides = tomllib.loads(path.read_text(encoding="utf-8"))
            if {"patch", "paths"} & overrides.keys():
                raise ValueError(f"{name} overrides Cargo's locked sources")
            if any("replace-with" in source for source in overrides.get("source", {}).values()):
                raise ValueError(f"{name} replaces a Cargo source")

    lock = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))
    sources = {package["source"] for package in lock["package"] if "source" in package}
    rejected = sorted(source for source in sources if not approved(source))
    if rejected:
        raise ValueError("unapproved git sources:\n" + "\n".join(rejected))
    revisions = {match[1] for source in sources if (match := KATWORK.fullmatch(source))}
    if len(revisions) > 1:
        raise ValueError("multiple Minniesse/craft-libs revisions: " + ", ".join(sorted(revisions)))
    subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1"], cwd=root, stdout=subprocess.DEVNULL, check=True)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"error: {error}", file=sys.stderr)
        sys.exit(1)
