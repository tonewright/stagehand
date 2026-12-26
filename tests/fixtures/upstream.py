"""Generate disposable Linux manifests for unpublished, read-only upstream sources."""
import json
from pathlib import Path
import re
import sys

root = Path(__file__).resolve().parents[2]
prelude, backline = (Path(arg).resolve(strict=True) for arg in sys.argv[1:])
out = root / "target/upstream"
(out / "backline").mkdir(parents=True, exist_ok=True)
(out / "target").mkdir(exist_ok=True)


def manifest(source, dependency, checkout):
    text = (source / "Cargo.toml").read_text()
    text, count = re.subn(
        rf"(?m)^{dependency} = .*",
        lambda _: f'{dependency} = {{ path = {json.dumps(checkout.as_posix())} }}',
        text,
    )
    assert count == 1
    return text + f'\n[lib]\npath = {json.dumps((source / "src/lib.rs").as_posix())}\n'


owner = manifest(backline, "prelude-launch", prelude)
owner = re.sub(r"(?ms)^\[\[(?:bin|bench)\]\].*?(?=^\[)", "", owner)
(out / "backline/Cargo.toml").write_text(owner)
stagehand = manifest(root, "backline-deploy", out / "backline")
stagehand = stagehand.replace('members = [".", "crates/index"]', 'members = ["."]')
stagehand = stagehand.replace('path = "crates/index"', 'path = "../../crates/index"')
stagehand += """
[[test]]
name = "pilot"
path = "../../tests/pilot.rs"

[[test]]
name = "lifecycle"
path = "../../tests/lifecycle.rs"
"""
(out / "Cargo.toml").write_text(stagehand)
(out / "build.rs").write_text('fn main() { println!("cargo:rustc-cfg=stagehand_next"); }\n')
