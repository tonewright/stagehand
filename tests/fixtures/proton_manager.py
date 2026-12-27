"""Only mounted by proton.sh --manager in its disposable sandbox."""
import os
from pathlib import Path

from stagehand import Stagehand

home = Path.home()
prefix = Path(os.environ["WINEPREFIX"])
if not (__debug__ and home == Path(os.environ["STAGEHAND_TEST_ROOT"])
        and prefix == home / "compat/pfx" and (prefix / "drive_c/windows").is_dir()
        and Path(__file__) == Path("/check.py")):
    raise RuntimeError("Run through tests/fixtures/proton.sh --manager")

stage = Stagehand("/stagehand", "fixture.umu")
for name in ("wuwa", "zzz"):
    root = home / f"inert-{name}"
    dest = root / "Client/Binaries/Win64" if name == "wuwa" else root
    dest.mkdir(parents=True)
    (root / ("Wuthering Waves.exe" if name == "wuwa" else "ZenlessZoneZero.exe")).touch()
    if name == "wuwa":
        (dest / "Client-Win64-Shipping.exe").touch()
    library = home / f"mods-{name}"
    library.mkdir()
    original = dest / "dxcompiler.dll"
    original.write_bytes(b"fixture")
    game = stage.game(name, root=root, prefix=prefix, guest_user="steamuser")
    assert game.status()["state"] == "unregistered"
    plan = game.plan_install(source="/signed", library=library)
    assert plan.ready and plan.apply()["changed"]
    assert game.status()["state"] == "installed"
    assert not game.update(source="/signed", confirm=False)["changed"]
    runtime = dest / "d3d12.dll"
    runtime.unlink()
    assert game.repair(confirm=False)["changed"] and runtime.is_file()
    assert game.remove(confirm=False)["changed"]
    assert not runtime.exists() and library.exists() and original.read_bytes() == b"fixture"
    print("UMU prefix", name, "passed", flush=True)
