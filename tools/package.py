"""Build and check one native CLI archive. Run from the Stagehand source root."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def output(*args):
    return subprocess.check_output(args, encoding="utf-8").strip()


def notices(packages, destination):
    """Include the original license and notice files for each resolved dependency."""
    with destination.open("wb") as stream:
        for package in sorted(packages, key=lambda p: (p["name"], p["version"])):
            if package["source"] is None:  # Both workspace crates use the root LICENSE.
                continue
            directory = Path(package["manifest_path"]).parent
            names = ("license", "licence", "notice", "copying", "copyright", "unlicense")
            files = sorted(p for p in directory.iterdir()
                           if p.is_file() and p.name.lower().startswith(names))
            label = f'{package["name"]} {package["version"]}'
            if not files:
                raise SystemExit(f"Review missing license files for {label}")
            stream.write(f'{label} ({package["license"]})\n'.encode())
            for path in files:
                stream.write(f"\n--- {path.name} ---\n".encode())
                stream.write(path.read_bytes())
                stream.write(b"\n\n")


def main():
    host = next(line.removeprefix("host: ") for line in output("rustc", "-vV").splitlines()
                if line.startswith("host: "))
    platform, binary, archive = {
        "x86_64-pc-windows-msvc": ("windows-x86_64", "stagehand.exe", "zip"),
        "x86_64-unknown-linux-gnu": ("linux-x86_64", "stagehand", "gztar"),
    }[host]
    meta = json.loads(output("cargo", "metadata", "--locked", "--format-version", "1",
                             "--filter-platform", host))
    root = Path(meta["workspace_root"])
    target = Path(meta["target_directory"])
    version = next(p["version"] for p in meta["packages"] if p["id"] == meta["resolve"]["root"])
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS=(
        f"--remap-path-prefix={cargo_home}=cargo\x1f--remap-path-prefix={root}=stagehand"
    ))
    subprocess.run(["cargo", "build", "--locked", "--release", "--bin", "stagehand",
                    "--target", host], env=env, check=True)
    dist = target / "dist"
    dist.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target) as scratch:
        files = Path(scratch) / "files"
        files.mkdir()
        shutil.copy2(target / host / "release" / binary, files)
        for name in ("LICENSE", "NOTICES.md", "CHANGELOG.md"):
            shutil.copyfile(root / name, files / name)
        rust = Path(output("rustc", "--print", "sysroot"))
        shutil.copy2(rust / "share/doc/rust/COPYRIGHT-library.html", files)
        notices(meta["packages"], files / "THIRD-PARTY.txt")
        name = dist / f"stagehand-{version}-{platform}"
        # Keep the build account out of tar headers. ZIP has no owner fields.
        path = Path(shutil.make_archive(str(name), archive, files, owner="root", group="root"))
        extracted = Path(scratch) / "extracted"
        shutil.unpack_archive(path, extracted)
        exe = extracted / binary
        if output(exe, "--version") != f"stagehand {version}":
            raise SystemExit("Packaged version mismatch")
        for mode in ("deploy", "runner", "managed"):
            subprocess.run([sys.executable, "-B", root / "examples/integration.py", exe, mode],
                           cwd=extracted, check=True)
    print(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}")


if __name__ == "__main__":
    main()
