"""End-to-end client test on disposable layouts. No game, installer or DLL is run."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
from unittest.mock import patch

from integration import Manager, environment

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from stagehand import Stagehand, StagehandError


def refused(code, fn):
    try:
        fn()
    except StagehandError as error:
        assert error.code == code, (error.code, error)
    else:
        raise AssertionError(f"expected {code}")


def interrupt(exe, base, dest, revision, location, task):
    # The only worker we ever stop is this fixture's disposable CLI process.
    raw = json.dumps(dict(version=1, manager="example-manager",
                          request=dict(command="workflow", location=location,
                                       task=task, revision=revision))).encode()
    with subprocess.Popen([exe, "integration"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          cwd=base) as worker:
        worker.stdin.write(raw)
        worker.stdin.close()
        deadline = time.monotonic() + 180
        while worker.poll() is None and time.monotonic() < deadline:
            if any(dest.glob(".backline-*.tmp")):
                break
            time.sleep(0.001)
        worker.kill()
        worker.wait(timeout=10)


def test(base, name, exe, source):
    env = environment(base)
    proton = {k: v for k, v in env.items() if k != "kind"}
    sdk = Stagehand(exe, manager="example-manager")
    root = base / name
    root.mkdir()
    dest = root
    if name == "wuwa":
        (root / "Wuthering Waves.exe").touch()
        dest = root / "Client/Binaries/Win64"
        dest.mkdir(parents=True)
        (dest / "Client-Win64-Shipping.exe").touch()
    else:
        (root / "ZenlessZoneZero.exe").touch()
    lib = base / "mods with spaces"
    lib.mkdir()
    marker = lib / "kept.zip"
    marker.write_bytes(b"untouched")
    compiler = dest / "dxcompiler.dll"
    compiler.write_bytes(b"original")
    settings = dest / "overtone.settings.json"
    shutil.copyfile(source / settings.name, settings)
    dll = dest / "d3d12.dll"
    roaming = (Path(os.environ["APPDATA"]) if os.name == "nt" else
               Path(env["prefix"]) / "drive_c/users/player/AppData/Roaming")
    prefs = roaming / "Overtone/settings.ini"
    prefs.parent.mkdir()
    original = f"[Game.{name}]\nOrganize=1\nLibrary=old\nOther=private-value\n".encode()
    prefs.write_bytes(original)

    game = sdk.game(name, root=root, **proton)
    # Verify the Python defaults without sending a network request. The Rust
    # suite exercises the same official requests with an offline mirror.
    with patch.object(Stagehand, "_call", return_value=dict(
            ready=True, changed=False, preview={}, revision="fixture")) as helper:
        game.install(library=lib, confirm=False)
        assert helper.call_args.kwargs["task"]["source"] == "official"
        game.update(confirm=False)
        assert helper.call_args.kwargs["task"]["source"] == "official"
        game.repair(confirm=False)
        assert helper.call_args.kwargs["task"]["source"] is None
        try:
            game.install(library=lib, confirm=True)
        except TypeError:
            assert helper.call_count == 3
        else:
            raise AssertionError("invalid policy triggered a download")
    assert game.status()["state"] == "unregistered"
    assert len(sdk.discover(name, manual=[str(root)])["candidates"]) == 1
    options = dict(source=source, library=lib)
    for bad in ({}, {"confirm": True}, {"confirm": None}):
        try:
            game.install(**options, **bad)
        except TypeError:
            pass
        else:
            raise AssertionError("invalid confirmation policy accepted")
    refused("release_rejected", lambda: game.plan_install(**options, version="1.0.0"))
    for decline in (lambda _: False, lambda _: 1):
        assert game.install(**options, confirm=decline)["declined"]
    try:
        game.install(**options, confirm=lambda p: 1 / 0)
    except ZeroDivisionError:
        pass
    else:
        raise AssertionError("callback error ignored")
    assert prefs.read_bytes() == original and not dll.exists()
    assert game.status()["state"] == "unregistered"

    plan = game.plan_install(**options)
    assert plan.ready and plan.changed and plan.paths["reset_organize"]
    assert {step["action"] for step in plan.steps} == {"borrow", "create", "preserve"}
    assert "private-value" not in str(plan.preview)
    prefs.write_bytes(original + b"Other2=value\n")
    refused("stale_plan", plan.apply)
    prefs.write_bytes(original)
    prior = lib.rename(base / "old-library")
    lib.mkdir()
    refused("stale_plan", plan.apply)
    lib.rmdir()
    prior.rename(lib)
    dll.write_bytes(b"foreign")
    refused("stale_plan", plan.apply)
    refused("conflict", lambda: game.install(**options, confirm=False))
    assert game.status()["state"] == "occupied" and dll.read_bytes() == b"foreign"
    dll.unlink()
    assert game.status()["state"] == "unregistered" and prefs.read_bytes() == original

    # A cached payload cannot authorize a changed signed source.
    copy = base / "release"
    copy.mkdir()
    for item in ("index.toml", "index.toml.sig"):
        shutil.copyfile(source / item, copy / item)
    signed_plan = game.plan_install(source=copy, library=lib)
    (copy / "index.toml").write_bytes(b"edited")
    refused("release_rejected", signed_plan.apply)
    assert game.status()["state"] == "unregistered" and prefs.read_bytes() == original

    first = game.plan_install(**options)
    task = dict(kind="install", source=str(source), library=str(lib), version=None)
    location = dict(game=name, root=str(root), environment=env)
    interrupt(exe, base, dest, first.revision, location, task)
    status = game.status()
    assert status["state"] == "recovery_required" and status["checkpoint"] == first.revision, status
    assert status["operation"]["action"] == "install"
    refused("recovery_required", first.apply)
    assert game.recover(confirm=lambda _: False)["declined"]
    assert game.plan("recover").effect == "restore_interrupted"
    assert game.recover(confirm=False)["rolled_back"]
    assert compiler.read_bytes() == b"original" and not dll.exists()
    assert game.status()["state"] == "registered" and not game.status()["paths_pending"]

    approvals = []

    def accept(plan):
        # A fresh call from inside the callback must not deadlock.
        assert game.status()["state"] == "registered"
        assert {step["action"] for step in plan.steps} == {"borrow", "create", "preserve"}
        approvals.append(plan.revision)
        return True

    assert game.install(source=source, confirm=accept)["changed"]
    assert len(approvals) == 1
    assert b"private-value" in prefs.read_bytes() and b"Organize" not in prefs.read_bytes()
    after = prefs.read_bytes()
    installed = game.status()
    assert installed["state"] == "installed"
    assert not game.install(**options, confirm=accept)["changed"]
    assert not game.update(source=source, confirm=accept)["changed"]
    assert len(approvals) == 1
    rival = Stagehand(exe, "other-manager").game(name, root=root, **proton)
    assert rival.status()["state"] == "unmanaged"
    refused("conflict", lambda: rival.install(**options, confirm=False))
    assert game.status()["status"]["generation"] == installed["status"]["generation"]

    dll.unlink()
    assert game.repair(confirm=False)["changed"] and dll.is_file()
    prefs.write_bytes(original)
    assert game.status()["paths_pending"]
    assert game.configure(confirm=False)["changed"]
    assert prefs.read_bytes() == after
    assert game.remove(confirm=False)["changed"]
    assert not dll.exists() and compiler.read_bytes() == b"original"
    assert marker.read_bytes() == b"untouched" and prefs.read_bytes() == after
    assert settings.read_bytes() == (source / settings.name).read_bytes()
    # Reinstall unattended and compare the committed ownership and bytes.
    assert game.install(**options, confirm=False)["changed"]
    assert game.status()["inspection"] == installed["inspection"]
    assert game.remove(confirm=False)["changed"]
    assert not dll.exists() and compiler.read_bytes() == b"original"
    print(name, "passed", flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 3 or not __debug__:
        sys.exit("python -B examples/check_manager.py STAGEHAND SIGNED_DIRECTORY")
    binary, signed = (Path(v).resolve(strict=True) for v in sys.argv[1:])
    for game_name in ("wuwa", "zzz"):
        with tempfile.TemporaryDirectory() as folder:
            scratch = Path(folder).resolve()
            with patch.dict(os.environ, Manager(binary, scratch).env):
                test(scratch, game_name, binary, signed)
