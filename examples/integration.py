# SPDX-FileCopyrightText: 2026 stringwright
# SPDX-License-Identifier: GPL-3.0-or-later

"""Deploy an inert runtime, optionally continuing an existing runner once."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time


class Manager:
    def __init__(self, binary, base):
        self.binary = str(binary)
        home = base / "home"
        roaming = home / "Roaming"
        roaming.mkdir(parents=True)
        self.env = dict(os.environ, **{key: str(home) for key in (
            "LOCALAPPDATA", "HOME", "USERPROFILE", "XDG_STATE_HOME", "XDG_DATA_HOME",
            "OVERTONE_HOME", "TEMP", "TMP", "TMPDIR")}, APPDATA=str(roaming), XDG_CONFIG_HOME=str(roaming))

    def message(self, command, **fields):
        return json.dumps(dict(version=1, manager="example-manager",
                               request=dict(command=command, **fields))).encode()

    def call(self, command, **fields):
        proc = subprocess.run([self.binary, "integration"], input=self.message(command, **fields),
                              env=self.env, stdout=subprocess.PIPE, timeout=180)
        reply = json.loads(proc.stdout)
        if proc.returncode or reply.get("version") != 1 or "result" not in reply:
            raise RuntimeError(reply)
        return reply["result"]

    def approve_fixture(self, **change):
        # Automatic approval is ONLY for this disposable fixture.
        plan = self.call("plan", change=change)
        if not plan["ready"]:
            raise RuntimeError(plan)
        return self.call("apply", change=change, revision=plan["revision"])

    def import_release(self, game, release, directory):
        source = dict(game=game, release=release, directory=str(directory))
        plan = self.call("resolve", **source)
        staged = self.call("stage", revision=plan["revision"], **source)
        if staged["missing"] or staged["release"] != plan["release"]:
            raise RuntimeError("Import changed")
        return staged["release"]


def environment(scratch):
    if os.name == "nt":
        return {"kind": "windows"}
    # A disposable prefix mapping. A real launcher selects an existing prefix and guest account.
    prefix = scratch / "prefix"
    for folder in ["Roaming", "Local"]:
        (prefix / "drive_c/users/player/AppData" / folder).mkdir(parents=True)
    drives = prefix / "dosdevices"
    drives.mkdir()
    (drives / "c:").symlink_to("../drive_c")
    (drives / "g:").symlink_to(scratch)
    return dict(kind="proton", prefix=str(prefix), guest_user="player")


def adapter(contract, target, client, profile):
    """Replace this with the launcher's supported adapter. Reading inert text is the demo's activation."""
    if (contract["v"], contract["target"], contract["game"], contract["placement"]) != (
        1, target, "example", "managed_external"
    ):
        raise RuntimeError("Unsupported activation")
    directory = Path(contract["directory"])
    manifest = Path(contract["manifest"]).read_bytes()
    if hashlib.sha256(manifest).hexdigest() != contract["manifest_sha256"]:
        raise RuntimeError("Manifest changed")
    release = json.loads(manifest)
    if release != contract["release"] or release["version"] != "demo-1":
        raise RuntimeError("Unexpected release")
    artifact, = release["artifacts"]
    if artifact["destination"] != "backline-example.txt":
        raise RuntimeError("Unsupported layout")
    marker = (directory / artifact["destination"]).read_bytes()
    if marker != b"demo-1" or hashlib.sha256(marker).hexdigest() != artifact["sha256"]:
        raise RuntimeError("Unknown demo runtime")
    return [str(client), *profile["arguments"]]


def presentation(command, contract, profile, selection):
    """This process is the runner. A real adapter also checks its prefix session and provider."""
    plan = dict(format="example-runner-v1", runner=os.getpid(), command=command, profile=profile,
                client_sha256=hashlib.sha256(Path(command[0]).read_bytes()).hexdigest(),
                activation=contract, selection=selection)
    encoded = json.dumps(plan, sort_keys=True, separators=(",", ":")).encode()
    return dict(v=1, sha256=hashlib.sha256(encoded).hexdigest())


def dispatch(call, target, sent, command, env):
    if sent.get("dispatch_once") is not True:
        raise RuntimeError("No start authorization")
    with subprocess.Popen(command, stdout=subprocess.DEVNULL, env=env) as process:
        try:
            for _ in range(50):
                if call("observe", target=target, session=sent["session"])["activity"] == "running":
                    break
                time.sleep(0.05)
            else:
                raise RuntimeError("Client was not observed")
        finally:
            process.terminate()
            process.wait(timeout=5)

    if call("observe", target=target, session=sent["session"])["activity"] != "idle":
        raise RuntimeError("Handoff is unresolved")


def continue_once(manager, target, selection, client, arguments):
    profile = dict(arguments=arguments, tools=[])
    preview = manager.call("preview", target=target, profile=profile)
    if not preview["ready"] or preview["registration"]["target"] != selection:
        raise RuntimeError(preview)
    binding = preview["registration"]
    activation = preview["activation"]
    command = [str(client), *arguments]
    if selection["placement"] == "managed_external":
        command = adapter(activation, target, client, profile)
    reviewed = presentation(command, activation, profile, binding)
    hold = manager.call("prepare", target=target, profile=profile, release=preview["release"],
                        presentation=reviewed)
    current = presentation(command, activation, profile, binding)
    if (current != reviewed or hold.get("activation") != activation
            or hold["report"]["generation"] != preview["generation"]):
        manager.call("cancel", target=target, token=hold["token"])
        raise RuntimeError("Runner changed")
    # Ambiguous reply means stop. Never retry or fall back to another start.
    sent = manager.call("begin", target=target, profile=profile, token=hold["token"],
                        presentation=current)
    session = Path(manager.env["HOME"]) / "session"
    with session.open("x", encoding="utf-8") as file:
        json.dump({"target": target, "session": sent["session"]}, file)
        file.flush()
        os.fsync(file.fileno())
    dispatch(manager.call, target, sent, command, manager.env)
    session.unlink()


def run(binary, scratch, mode):
    manager = Manager(binary, scratch)
    root, mods = scratch / "game", scratch / "library"
    root.mkdir()
    mods.mkdir()
    marker = mods / "user-file"
    marker.write_bytes(b"untouched")
    client = root / "Backline-Example.exe"
    if mode == "deploy":
        client.touch()
    elif os.name == "nt":
        shutil.copy2(Path(os.environ["SystemRoot"]) / "System32" / "ping.exe", client)
        arguments = ["-t", "127.0.0.1"]
    else:
        shutil.copy2("/bin/sleep", client)
        arguments = ["30"]
    placement = "managed_external" if mode == "managed" else "game_local"
    caps = manager.call("capabilities")
    if caps["integration"] != 1 or placement not in caps["placements"]:
        raise RuntimeError(caps)
    selection = dict(game="example", root=str(root), library=str(mods),
                     environment=environment(scratch), placement=placement)
    target = manager.approve_fixture(action="register", selection=selection)["target"]
    manager.import_release("example", "demo-1", scratch)
    manager.approve_fixture(action="deploy", target=target, intent=dict(action="ensure", release="demo-1"))
    if mode != "deploy":
        continue_once(manager, target, selection, client, arguments)
    manager.approve_fixture(action="deploy", target=target, intent=dict(action="remove"))
    manager.approve_fixture(action="unregister", target=target)
    if list(root.iterdir()) != [client] or marker.read_bytes() != b"untouched":
        raise RuntimeError("Unexpected files after removal")
    print(mode, "passed")


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[2] not in ("deploy", "runner", "managed"):
        sys.exit("python examples/integration.py STAGEHAND deploy|runner|managed")
    with tempfile.TemporaryDirectory() as folder:
        run(Path(sys.argv[1]).resolve(strict=True), Path(folder).resolve(), sys.argv[2])
