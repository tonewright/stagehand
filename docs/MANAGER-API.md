# Install Overtone from a mod manager

One manager call can select a signed runtime, register a fresh directory, set
the runtime paths and install ONE-WAY-IN. Your manager chooses when to ask
the player. Stagehand never opens a dialog or starts the game.

Development build. Use disposable fixtures. See the [executable example](../examples/check_manager.py)
for WuWa and ZZZ, including a real interruption of the disposable helper.

## Quickstart

Build with `cargo build --locked`. Choose the [JSON CLI](#json-cli) for a
process boundary or the [Rust API](#rust-api) for an in-process integration.
Both use one workflow and the same checks. Your manager can authorize the
reviewed change directly or ask the player first.

Supply a stable manager ID, the **game root containing the starter** and an
existing mod library.

### JSON CLI

Run a trusted `stagehand integration` executable by absolute path. Check for `workflow: 1`
and `official_download: 1` in `capabilities`. Use the [version 1 envelope](INTEGRATION.md).
Send one request to preview.

```json
{
  "version": 1,
  "manager": "org.example.manager",
  "request": {
    "command": "workflow",
    "location": {
      "game": "wuwa",
      "root": "<absolute game root>",
      "environment": {"kind": "windows"}
    },
    "task": {
      "kind": "install",
      "source": "official",
      "library": "<absolute library>"
    }
  }
}
```

Stop if `result.ready` is false. If `result.changed` is false the
installation needs no write. After approval, repeat the same
request with `request.revision` set to `result.revision`. Only these two
requests are needed. For status, send `command` set to `status` with just
the same `location`. No `confirm` field is accepted over the wire.

For an offline preview use an absolute directory for `task.source`.
For ZZZ set `location.game` to `zzz`. On Linux use
`{"kind":"proton","prefix":"<absolute prefix>","guest_user":"<account>"}`
for `location.environment`. If a reply is lost, [check status](#after-an-interruption)
before any further change.

### Rust API

Rust callers can use the same implementation directly. No helper is needed.

```rust
use stagehand::backline::{Environment, Game};
use stagehand::manager::{Input, Location, Manager, Task};

let manager = Manager::new("org.example.manager", Location {
    game: Game::Wuwa, root: game_root, environment: Environment::Windows,
})?;
let task = Task::Install { source: Input::Official, version: None, library: Some(mods) };
let result = manager.run(task, |plan| show_review(&plan.preview))?;
```

For unattended Rust use `|_| true`. For separate steps use `manager.plan(task)?`
and `plan.apply()?`. Declining returns `Error::Cancelled` in Rust.
For a local `PathBuf`, use `source: signed_files.into()`. To use an existing
host transport, `manager.plan_with(task, fetch)` asks for a reader per
URL. Return the raw body, including the intact compiler archive. All
verification stays in the same workflow.

## Python reference example

[stagehand.py](../examples/stagehand.py) wraps those JSON requests in a few
methods. Run the [example](../examples/check_manager.py) from source with
Python 3.10+ or copy the module beside your own script. It uses only the
standard library. The protocol is the compatibility contract. The example
is unversioned and is not distributed as an SDK.

Install and update fetch the official signed runtime. To work offline, pass
`source=signed_files` with a directory of signed release files.

```python
from stagehand import Stagehand

stage = Stagehand(binary=exe, manager="org.example.manager")
game = stage.game("wuwa", root=game_root)
result = game.install(library=mods, confirm=False)
target_id = result["target"]
```

For ZZZ, use `stage.game("zzz", root=game_root)`. On Proton, pass both
the existing prefix and the exact guest account. The prefix must map the
starter, client and library.

```python
game = stage.game("zzz", root=game_root, prefix=prefix, guest_user="player")
```

If the manager has several candidates, call
`stage.discover("wuwa", manual=[folder], steam=[steam_root])` and let the
player select one of the returned `candidates`. Use the selected `root`.
Discovery searches only supplied sources. The integration uses one shared
per-user Backline store and one manager per physical directory. Use the same
user, prefix, environment and manager ID after restarting. IDs coordinate
trusted callers. Never let a mod choose the executable, ID or confirmation policy.

### Choose a confirmation policy

| Manager experience | Call |
| --- | --- |
| Your Install button already means approval | `install` | `game.install(library=mods, confirm=False)` |
| Show one review in the manager | `install` | `game.install(library=mods, confirm=show_review)` |
| Separate Preview and Apply buttons | `plan = game.plan_install(library=mods)`, then `plan.apply()` |

A callback receives one `Plan` **after the locks have been released**.
Only a literal `True` accepts. Any other return value gives
`{"changed": false, "declined": true}`. A callback exception propagates.
A missing or invalid policy never authorizes a write. No callback runs for a
blocked or unchanged plan. A blocked convenience call raises `StagehandError`.
An unchanged call returns `changed=False`.

```python
def show_review(plan):
    return my_ui.confirm_install(files=plan.steps, paths=plan.paths)

plan = game.plan_install(library=mods)
if plan.ready and plan.changed and show_review(plan):
    result = plan.apply()
```

Apply the plan you showed. Calling `install` again creates another review.
An approved request is rebuilt and checked against its exact revision.
Unattended use has the same checks. A stale refusal never grants a replacement approval.

Planning can stage verified cache objects and advance Backline's accepted
catalog floor, including on refusal. A declined preview leaves registration,
profile paths and deployed files unchanged.

## Lifecycle

Send each task through `workflow` with its `task.kind` and the same location.
Status is a separate command. The middle column shows the equivalent calls
in the reference example.

| JSON command or task | Reference example | Effect |
| --- | --- | --- |
| `status` | `game.status()` | Read progress, binding and file evidence. No approval needed. |
| `install` | `game.install(library=mods, version=pin, confirm=policy)` | Fresh install or completion of a registered installation. An identical healthy install is unchanged. |
| `update` | `game.update(confirm=policy)` | Select a compatible release for the installed runtime. No downgrade. |
| `repair` | `game.repair(confirm=policy)` | Restore the recorded version from cache. Pass `source="official"` or a directory to replenish it. |
| `configure` | `game.configure(confirm=policy)` | Restore the registered Install and Library preferences. This cannot move a library or retarget a binding. |
| `remove` | `game.remove(confirm=policy)` | Restore originals and remove owned files. Keep the registration, borrowed files, settings and library. |
| `recover` | `game.recover(confirm=policy)` | Reconcile the saved checkpoint or restore an interrupted write after review. |

For a separate review, use `game.plan("repair")`, `game.plan("update", source=files)`
or the equivalent task name from the table. Use the lower-level
[unregister and runner operations](INTEGRATION.md) for releasing the clean
binding or continuing an existing launch. No implicit takeover or launch occurs.

### Where the files come from

The official preview fetches the latest index and signature from
`tonewright/overtone-releases` over HTTPS. Stagehand and Backline verify the
catalog before any payload requests. Only missing objects are fetched.
Backline pins the compiler's extracted bytes. Stagehand reads just the
selected ZIP member and never extracts archive paths to disk.
Downloads run outside manager locks. Call the synchronous API off the UI
thread. Apply works offline and rechecks the accepted catalog and cache.
If the catalog advanced or an object was evicted, ask for a fresh plan.
An interrupted download can be planned again after checking status.
Only verified cache objects are reused. Partial downloads start over.

For an offline import, supply the exact `index.toml`, `index.toml.sig` and the
runtime artifacts required by Backline, including the compiler. If you need
a download list, use [resolve](INTEGRATION.md#deploy-without-launching).
An omitted version selects the newest eligible runtime row for Windows x64,
also used under Proton. A pin must match an eligible row exactly. A missing,
withdrawn, older or incompatible pin fails. Backline checks the selected
payload and shared catalog floor independently. There is no silent fallback.
Use [product transactions](PRODUCTS.md) for coupled application updates.

**What to display.** In Python, `plan.steps` returns the file actions,
`plan.paths` holds the preferences under review and `plan.effect` describes
recovery. The full evidence is in `plan.preview`. A fresh preview includes `register`, `directory`,
`paths`, `files`, `occupied`, `release` and the catalog stamp. Show the
old and proposed runtime-visible paths, `reset_organize` and the proposed
create, borrow or preserve actions. A matching unowned runtime blocks installation.
A registered preview includes the binding ID in `target`, its `selection`,
`settings` when relevant and the exact game `review` with blockers and steps.
Only explicitly supplying a library can authorize path changes during install.
An omitted library needs existing matching preferences. Opaque revisions and
file digests are for comparison. Keep this data private.

## After an interruption

Treat a missing reply as an unknown outcome. Reopen the same game and
**check status before taking another action**. Installation has several
individually checked writes. It is not atomic across the profile and game.

| `status()["state"]` | What to do |
| --- | --- |
| `unregistered` | No binding or obvious runtime occupant was found. Request a fresh review. |
| `occupied` | Inspect unowned files. Nothing is adopted or deleted. |
| `unmanaged` | Another manager, an unmatched selection or missing manager evidence. Stop for review. |
| `registered` | The manager has a binding without a runtime. Check `paths_pending`. Review installation again only if still wanted. This also follows a successful removal. |
| `installed` | Check `status.release`, `status.generation`, inspection and drift before declaring success. This state reports a receipt, not launch readiness. |
| `recovery_required` | Review the pending operation and checkpoint. Other writes are refused. |
| `registration_uncertain` | Stop. The binding does not match the saved ID or a legacy checkpoint lacks the ID. Preserve both stores for operator review. |

```python
state = game.status()
if state["state"] == "recovery_required":
    plan = game.plan("recover")
    if plan.ready and my_ui.confirm_recovery(plan.preview):
        plan.apply()
```

Recovery shows one effect. `acknowledge_commit` verifies the completed write,
`clear_unchanged` confirms the old state and `restore_interrupted` undoes only
the matching Backline journal. Recovery never repeats the installation.
A changed binding, directory, generation, journal or unexpected file blocks
reconciliation. Preserve evidence on any refusal.

Use the JSON error code. In the example, catch `StagehandError` and inspect
`error.code`. Common codes include
`stale_plan`, `conflict`, `active`, `recovery_required`, `release_rejected`
and `lost_reply`. For a blocked plan `error.plan` contains the review.
Never clear a hold, retry a lost write or bypass a refusal through another writer.

### Fresh-registration boundary

Backline provides the exact deployment and settings reviews only
after registration. Before consent Stagehand limits the proposed effects
to the signed destinations and requested preferences. After registration
it checks the actual Backline review against those effects before editing
the profile or deploying. A Backline-only conflict can leave a manager-owned
registration for a later review. A completed preference edit survives a failed deployment.

Stagehand reserves a unique ID through Backline and saves it with the
approved selection before asking Backline to register. A reservation alone
grants no ownership. `clear_unbound` cancels only the saved reservation
and clears the checkpoint only if the physical slot is still vacant.
`finish_registration`
publishes manager ownership only for the exact saved ID and matching,
idle, single, never-deployed registration. Neither recovery writes game
files or changes preferences. Review the installation again to continue.
Use the original root and prefix. A path alias to a reserved directory
cannot bypass recovery or authorize a new registration.

If Backline commits and the response is lost, the saved ID still identifies
the binding. The recovery approval covers the observed outcome. An approval
to clear a vacant slot cannot publish a binding that appeared later.
Older checkpoints with no saved ID cannot prove who registered the game.
Never replay registration or adopt a binding by path.

## Reproduce

From the repository root with detached signed 26.1224.0 fixtures and a
disposable layout, run the following. On Windows use Python and append
`.exe` to the helper path.

```sh
cargo build --locked --offline
cargo test --locked --offline --lib registration_boundaries
cargo test --locked --offline --test manager -- --include-ignored --test-threads=1
python3 -B examples/check_manager.py target/debug/stagehand target/copy-review/signed
```

On Linux, use a native filesystem for the disposable checkout and temporary
directory. The tests create separate Proton-shaped prefixes and guest
mappings. The Rust mirror serves detached signed bytes and a fixture ZIP
through the transport callback. Python stops only its disposable worker.
No game, Wine, Proton executable or DLL runs. The tests cover one signed
version. See the [isolated UMU-Proton check](PROTON.md) for a separate
run against a newly initialized prefix.

Windows and Linux HTTPS checks used public index sequence 68 on fresh
disposable layouts for both games. Version `26.1224.0` installed, updated unchanged,
repaired and retired. Backline refused the earlier `26.1223.0` pin before
registration. The compiler archive used Windows path separators. The
reader accepts either separator and rejects ambiguous matches.
Gameplay and an upgrade between distinct compatible signed versions
remain unverified.
