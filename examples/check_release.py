# SPDX-FileCopyrightText: 2026 stringwright
# SPDX-License-Identifier: GPL-3.0-or-later

"""Exercise a detached signed import on synthetic game trees. Never load a DLL."""

from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

from integration import Manager, environment


def check(base, exe, source, version):
    manager = Manager(exe, base)
    call = manager.call
    approve = manager.approve_fixture
    env = environment(base)
    library = base / "mods"
    library.mkdir()
    marker = library / "untouched"
    marker.write_bytes(b"mod")
    for game in ["wuwa", "zzz"]:
        manager.import_release(game, version, source)
        root = base / game
        root.mkdir()
        dest = root
        args = ["-force-d3d12"]
        if game == "wuwa":
            (root / "Wuthering Waves.exe").touch()
            dest = root / "Client/Binaries/Win64"
            dest.mkdir(parents=True)
            (dest / "Client-Win64-Shipping.exe").touch()
            (root / "Client/Content/HD").mkdir(parents=True)
            args = ["-dx12", "-krqlv=hd"]
        else:
            (root / "ZenlessZoneZero.exe").touch()
        selection = dict(game=game, root=str(root), library=str(library), environment=env)
        target = approve(action="register", selection=selection)["target"]
        paths = dict(action="paths", target=target)
        approve(**paths)
        assert not call("plan", change=paths)["preview"]["settings"]["changed"]
        profile = dict(arguments=args, tools=[])

        def preview():
            return call("preview", target=target, profile=profile)

        assert preview() == {"ready": False, "reason": "not_installed"}

        def deploy(action, **fields):
            return dict(action="deploy", target=target, intent=dict(action=action, **fields))

        original = b"original compiler"
        compiler = dest / "dxcompiler.dll"
        compiler.write_bytes(original)
        install = deploy("install", release=version)
        plan = call("plan", change=install)
        assert plan["ready"], plan
        revision = plan["revision"]
        runtime = next(a for a in call("resolve", game=game, release=version, directory=str(source))["release"]["artifacts"]
                       if a["destination"] == "d3d12.dll")
        slot = dest / "d3d12.dll"
        shutil.copyfile(source / runtime["name"], slot)
        before = slot.read_bytes()
        assert not call("plan", change=install)["ready"]
        try:
            call("apply", change=install, revision=revision)
        except RuntimeError as err:
            assert err.args[0]["error"] == "stale_plan", err
        else:
            raise AssertionError("accepted a stale plan")
        assert slot.read_bytes() == before
        slot.unlink()
        del before
        revision = call("plan", change=install)["revision"]
        # Stop only this disposable worker at a provisional game write.
        with subprocess.Popen([exe, "integration"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              env=manager.env, cwd=base) as worker:
            worker.stdin.write(manager.message("apply", change=install, revision=revision))
            worker.stdin.close()
            deadline = time.monotonic() + 180
            while worker.poll() is None and time.monotonic() < deadline:
                if any(dest.glob(".backline-*.tmp")):
                    break
                time.sleep(0.001)
            worker.kill()
            worker.wait(timeout=10)
        state = call("inspect", target=target)
        assert state["status"]["recovery_required"] and state["checkpoint"] == revision, state
        try:
            call("recover", target=target, revision="ff" * 32)
        except RuntimeError as err:
            assert err.args[0]["error"] == "stale_plan", err
        else:
            raise AssertionError("accepted stale recovery")
        assert call("recover", target=target, revision=revision)["rolled_back"]
        assert compiler.read_bytes() == original and not list(dest.glob(".backline-*.tmp"))
        approve(**install)
        approve(**deploy("ensure", release=version))
        slot.unlink()
        missing = preview()
        assert not missing["ready"] and missing["reason"] == "deployment_conflict"
        assert not slot.exists()
        approve(**deploy("repair"))
        installed = compiler.read_bytes()
        compiler.write_bytes(b"game patch")
        assert not preview()["ready"]
        assert not call("plan", change=deploy("ensure", release=version))["ready"]
        assert compiler.read_bytes() == b"game patch"
        compiler.write_bytes(installed)
        current = preview()
        assert current["ready"] and current["release"] == version
        assert current["generation"] == call("inspect", target=target)["status"]["generation"]
        hold = call("prepare", target=target, release=version, profile=profile,
                    presentation=dict(v=1, sha256="ab" * 32))
        call("cancel", target=target, token=hold["token"])
        approve(**deploy("remove"))
        assert not preview()["ready"]
        assert compiler.read_bytes() == original and marker.read_bytes() == b"mod"
        approve(action="unregister", target=target)
        print(game, version, "passed")


if __name__ == "__main__":
    if len(sys.argv) != 4 or not __debug__:
        sys.exit("python examples/check_release.py STAGEHAND RELEASE_DIRECTORY VERSION (assertions required)")
    with tempfile.TemporaryDirectory() as scratch:
        check(Path(scratch).resolve(), str(Path(sys.argv[1]).resolve()), Path(sys.argv[2]).resolve(), sys.argv[3])
