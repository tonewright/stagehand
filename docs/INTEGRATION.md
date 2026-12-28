# Integrate a mod manager or runner

For WuWa and ZZZ game-local installs start with the
[high-level workflow](MANAGER-API.md). It uses the same manager identity,
registration, private checkpoints and store as the individual operations below.
Use its returned `target` for runner cooperation. The low-level route is still
available for managed external activation or separate registration and path reviews.

Run a trusted local `stagehand integration` binary as the player. A mod
manager can deploy Overtone, point the runtime at an existing library and
stop there. It owns mod downloads, format support, profiles and consent.
Stagehand never imports mods, writes library contents or starts a process.

Use one private user state directory and one cooperating manager per game
directory. This mode registers **fresh selections only**. Existing product
bindings, additional prefixes and unknown or damaged records block changes.
Do not start a legacy writer or try a different store after a refusal.

## Protocol

Use `stagehand --version` for diagnostics. It prints the Cargo package
version and exits without reading stdin. Negotiate features through
`capabilities` even when two builds report the same package version.

Send one UTF-8 JSON object (up to 64 KiB) on stdin, close it and read one
reply on stdout. Run a fresh helper for each request. Require exit zero,
`version: 1` and `result`. Errors exit nonzero and carry `error`, `message`
and sometimes `next_step`. Use the error code for decisions. Any missing
or malformed reply leaves the outcome uncertain.

```json
{"version":1,"manager":"org.example.manager","request":{"command":"capabilities"}}
```

Use a stable manager ID of 1–128 ASCII letters, digits, dots, underscores or
hyphens. A runner acting for the manager must share that ID, the binding
and the same user environment. IDs coordinate trusted participants. They
do not authenticate an application. Never forward requests from untrusted
mods, accept a helper path from a mod, elevate or expose a network listener.

Require `integration: 1` in the result. Inspect the game's `standalone` and
`requirements`, supported placements and activation and presentation versions.
`example` is a test target. Do not offer it in a game picker. The no-argument
helper keeps its [read-only commands](../README.md#inspect-and-plan).
Old Backline RPC messages are unsupported.

`official_download: 1` supports `"source":"official"` during high-level
workflow preview. Only this input authorizes HTTPS acquisition.
Apply, local imports and the lower-level protocol below stay offline.

## Deploy without launching

The examples below show only the inner `request`. All paths are absolute
host paths. The caller downloads the signed release and displays the actual
selection and affected files to the player before each approval.

1. Find the game with `{"command":"discover","game":"wuwa","sources":{"manual":["/games/wuwa"]}}`.
   Use [explicit sources](../README.md#inspect-and-plan). Discovery checks
   registrations under a guard. A reply is a snapshot. Check the physical
   directory, all bindings and any route separately.
2. Plan registration. On Windows use `{"kind":"windows"}`. Under Proton
   name the existing prefix and guest account. Choose `game_local` for
   Standalone or `managed_external` only with a compatible activation adapter.

```json
{
  "command": "plan",
  "change": {
    "action": "register",
    "selection": {
      "game": "wuwa", "root": "/games/wuwa", "library": "/mods/wuwa",
      "placement": "game_local",
      "environment": {"kind":"proton","prefix":"/prefixes/wuwa/pfx","guest_user":"steamuser"}
    }
  }
}
```

3. Require `ready: true` and show `preview`. After consent send
   `{"command":"apply","change":CHANGE,"revision":REVISION}` with the same
   change object and the outer revision from the plan. Save the returned
   `target` privately. Every change below uses the same two calls. Never
   send the inner Backline revision as the Stagehand approval.
4. Review `{"action":"paths","target":"ID"}` separately to set Install and
   Library. Confirm the runtime-visible paths and affected bindings. The
   helper preserves other settings. Deployment never changes these preferences.
5. Send `{"command":"resolve","game":"wuwa","release":"VERSION","directory":"/import"}`.
   The directory contains the original signed index and detached signature.
   Verify the release, catalog sequence and digest, terms and `missing` files.
   Obtain the named artifacts in that directory. Send the same fields with
   `command: "stage"` and the resolve `revision`. Require an empty `missing`.
   Resolving can advance the shared Backline catalog even on refusal. Stage
   rechecks the approved catalog. Use the [product API](PRODUCTS.md) for a
   coordinated multi-product update.
6. Plan and approve `{"action":"deploy","target":"ID","intent":{"action":"install","release":"VERSION"}}`.
   Check the returned Standalone layout, blockers, borrowed support, before
   and after inventories, affected files and compiler restoration. Refuse
   any conflict. Use `ensure` with a version for updates or the first managed
   external selection. Use `repair` for missing owned files, `disable` only
   for managed external, and `remove` for final restoration. These last
   three take no release. Layout inputs, delegation and migration are rejected.
7. Send `{"command":"inspect","target":"ID"}` after a change. Check status,
   generation, release, ownership and any recovery state. After removal
   separately review `{"action":"unregister","target":"ID"}`. Keep libraries,
   preferences and shared caches. Bundle collection remains a Rust operation.

## Proton-Anime and other runners

The [Proton-Anime runner](https://github.com/MrLGamer/proton-anime/blob/anime-master/README.md)
can be selected through Steam or a launcher using UMU. An adapter inside
the launch path supplies the effective command and existing prefix. Do
not invoke another Proton instance. The manager can also finish deployment
before Steam starts and leave launch coordination to a cooperating adapter.

Run Stagehand on the host with the same state paths, volume mappings and
visibility of all relevant client and wrapper processes. Verify the actual
Steam route or UMU prefix, guest account, game and library mappings, command,
tools and effective options. Stop if a sandbox hides them. For WuWa require
explicit DX12 and the installed texture tier, for ZZZ require `-force-d3d12`.
Implicit Windows manual Play belongs to the [product host](OVERTONE.md#manual-kuro-play-for-an-existing-binding).

| Command | Required fields besides `command` | Caller responsibility |
| --- | --- | --- |
| `preview` | `target`, `profile` | Require ready, check the selection and resolve conflicts. For managed external verify the complete activation contract, file hashes and guest path. |
| `prepare` | `target`, `release`, `profile`, `presentation` | Reserve the current release only. Compare the entire returned activation with the preview. Keep the token private. |
| `cancel` | `target`, `token` | Cancel a known unused hold on refusal or change. |
| `begin` | `target`, `token`, `profile`, `presentation` | Recompute both inputs. Require a fresh `dispatch_once: true`. Save `session` privately before continuing the existing launch once. |
| `observe` | `target`, `session` | Keep polling through delayed starts and unknown activity until confirmed idle. A wrapper exit or timeout cannot clear the hold. |
| `reconcile_cancelled` | `target`, `hold_revision`, `owner_stopped` | Only after explicit confirmation that all outstanding launches have stopped. Use the owning target's exact status revision and `true`. Backline checks activity again. |

A ready preview reports the installed `release` and `generation`. A game-local
preview reports `ready: false` for `not_installed` or `deployment_conflict`
when the receipt is empty, recorded files drift or inspection finds a conflict.
It never stages or repairs files. Pass the reviewed release to `prepare` and
stop if its report generation differs. Cancel a known unused hold on mismatch.
Backline revalidates the signed runtime when reserving and continuing.

Supply `profile` as `{"arguments":["-dx12","-krqlv=hd"],"tools":[]}` with the
actual tokens and every enabled tool. Each tool has a unique `id`, optional
`api` and `claims` for exclusive resources. For `presentation` use `v: 1` and
`sha256` containing the lowercase SHA-256 of a deterministic versioned
description of the runner, session, effective command and environment,
registration, profile and full activation. Never include a token. The
[example](../examples/integration.py) uses a disposable client and an inert
manifest. A real adapter must independently verify runner identity, visibility,
settings and activation support. A matching digest binds the adapter's claim.

## Recovery

Never retry a lost dispatch. Continue observing a saved session. Without
one, inspect the hold and use the explicit abandoned-launch procedure above.
No command authorizes fallback to a different placement, start or writer.

The integration registry is private user state under `stagehand-integrations`
beside Backline, under LocalAppData on Windows or XDG state on Linux. Keep
both together. A local file lock serializes cooperating managers. No request
can supply a store, an owner, a product inventory or a checkpoint. Do not
share the selected directory with another writer, including a product host.
If installation or a separate registration was interrupted, check
[workflow status](MANAGER-API.md#after-an-interruption) with the original
manager, game, root and environment. Review the `recover` task for a pending
registration. After a lost reply to a completed registration, use guarded
discovery and inspect the ID. Never adopt an unverified registration.

For uncertain deployment replies, reopen with `inspect`. A saved Standalone
`checkpoint` is the outer approval revision. Send `recover` with `target`
and that `revision` after review. Stagehand checks exact readback, acknowledges
unchanged or committed work, or rolls back only the matching interrupted
journal. For an inert Example journal use `pending.revision`. Without a
checkpoint inspect the last committed status and files. Never infer success
from a missing reply. Preserve stale and unsupported state for investigation.

## Fixtures

The Python scripts are reference implementations of the CLI protocol.
Use Python 3.10+ for these examples. The CLI itself has no Python dependency.
Run from the checkout after `cargo build --locked`. Use `python` and append
`.exe` on Windows. Run the examples sequentially.

```sh
cargo test --locked --test integration_cli
python3 examples/integration.py target/debug/stagehand deploy
python3 examples/integration.py target/debug/stagehand runner
python3 examples/integration.py target/debug/stagehand managed
```

With the [detached signed fixture](ONE-WAY-IN.md#reproduction), run
`python3 -B examples/check_release.py target/debug/stagehand target/copy-review/signed 26.1224.0`.
The script stops only its disposable worker, checks recovery, repairs a
missing file and verifies restoration for both games. No DLL is loaded.
These fixtures do not verify live games, real Proton-Anime adoption, Steam
options, sandbox visibility, graphics initialization or mod compatibility.
