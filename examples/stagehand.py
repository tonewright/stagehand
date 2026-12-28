"""Reference implementation of the Stagehand v1 workflow for Python 3.10+.

Adapt this example to your manager. The JSON protocol is documented in
docs/MANAGER-API.md and docs/INTEGRATION.md.

Use an absolute, trusted Stagehand executable. Install and update default to
the official signed feed. Supply a directory for completely offline use.
"""
from __future__ import annotations

import json
import os
import subprocess
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Literal


class StagehandError(RuntimeError):
    """A refusal or uncertain result. On a lost reply check game.status()."""

    def __init__(self, code: str, message: str, *, plan: Plan | None = None):
        super().__init__(message)
        self.code = code
        self.plan = plan


def _path(path: str | os.PathLike) -> str:
    return str(Path(path).absolute())


@dataclass(frozen=True)
class Stagehand:
    binary: str | os.PathLike
    manager: str

    def __post_init__(self):
        if not Path(self.binary).is_absolute():
            raise ValueError("Supply the absolute path of a trusted Stagehand executable")

    def game(self, name: str, *, root, prefix=None, guest_user=None) -> Game:
        """Select an exact game root. Proton needs both prefix and guest_user."""
        if (prefix is None) != (guest_user is None) or (prefix is None and os.name != "nt"):
            raise ValueError("Supply both prefix and guest_user for Proton")
        env = ({"kind": "windows"} if prefix is None else
               {"kind": "proton", "prefix": _path(prefix), "guest_user": guest_user})
        return Game(self, {"game": name, "root": _path(root), "environment": env})

    def discover(self, name: str, **sources) -> dict:
        """Survey only supplied sources. Pick one candidate's root explicitly."""
        return self._call(command="discover", game=name, sources=sources)

    def _call(self, **request) -> dict:
        message = json.dumps(dict(version=1, manager=self.manager, request=request),
                             default=os.fspath, ensure_ascii=False).encode()
        proc = subprocess.run([self.binary, "integration"], input=message, stdout=subprocess.PIPE)
        try:
            reply = json.loads(proc.stdout)
            if reply["version"] == 1:
                if proc.returncode == 0 and isinstance(reply.get("result"), dict):
                    return reply["result"]
                if "error" in reply:
                    raise StagehandError(reply["error"], reply["message"])
        except (ValueError, KeyError, TypeError):
            pass
        raise StagehandError("lost_reply", "Unknown result. Check status before continuing.")


@dataclass(frozen=True)
class Plan:
    """A review with an exact one-operation approval. Apply never reselects."""
    ready: bool
    changed: bool
    preview: dict
    revision: str
    _apply: Callable[[], dict] = field(repr=False, compare=False)

    @property
    def steps(self) -> list[dict]:
        """File actions. Each item has at least name and action."""
        review = self.preview.get("review") or {}
        deployment = review.get("deployment") or {}
        return self.preview.get("files", deployment.get("steps", []))

    @property
    def paths(self) -> dict | None:
        """Old and proposed profile paths when a path edit was requested."""
        return self.preview.get("paths")

    @property
    def effect(self) -> str | None:
        """The proposed recovery outcome, if any."""
        return self.preview.get("effect")

    def apply(self) -> dict:
        if not self.ready:
            raise StagehandError("conflict", "Review the blocked plan", plan=self)
        return self._apply()


Confirmation = Callable[[Plan], bool] | Literal[False]


@dataclass(frozen=True)
class Game:
    _stage: Stagehand
    _location: dict

    def status(self) -> dict:
        return self._stage._call(command="status", location=self._location)

    def plan(self, action: str, **options) -> Plan:
        """Review install, update, repair, configure, remove or recover."""
        task = {**options, "kind": action}
        if action in ("install", "update"):
            task.setdefault("source", "official")
        for name in ("source", "library"):
            if name == "source" and task.get(name) == "official":
                continue
            if task.get(name) is not None:
                task[name] = _path(task[name])
        request = dict(command="workflow", location=self._location, task=task)
        review = self._stage._call(**request)
        revision = review["revision"]
        return Plan(**review, _apply=lambda: self._stage._call(**request, revision=revision))

    def _run(self, action: str, confirm: Confirmation, **options) -> dict:
        if confirm is not False and not callable(confirm):
            raise TypeError("Pass confirm=False for unattended use or supply a callback")
        plan = self.plan(action, **options)
        if not plan.ready:
            raise StagehandError("conflict", "Review the blocked plan", plan=plan)
        if not plan.changed:
            return {"changed": False, "target": plan.preview.get("target")}
        if confirm is not False and confirm(plan) is not True:
            return {"changed": False, "declined": True}
        return plan.apply()

    def plan_install(self, *, source="official", library=None, version=None) -> Plan:
        return self.plan("install", source=source, library=library, version=version)

    def install(self, *, source="official", library=None, version=None, confirm: Confirmation) -> dict:
        return self._run("install", confirm, source=source, library=library, version=version)

    def update(self, *, source="official", version=None, confirm: Confirmation) -> dict:
        return self._run("update", confirm, source=source, version=version)

    def repair(self, *, source=None, confirm: Confirmation) -> dict:
        return self._run("repair", confirm, source=source)

    def configure(self, *, confirm: Confirmation) -> dict:
        """Restore the registered Install and Library preferences."""
        return self._run("configure", confirm)

    def remove(self, *, confirm: Confirmation) -> dict:
        """Remove the runtime. Keep the binding, preferences and mod library."""
        return self._run("remove", confirm)

    def recover(self, *, confirm: Confirmation) -> dict:
        """Resolve the saved checkpoint without replaying the interrupted action."""
        return self._run("recover", confirm)
