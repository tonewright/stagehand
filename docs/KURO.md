# WuWa through the Kuro launcher

## Decision

Keep the five-file deployment as the comparison case. The player reported
mods working through Kuro after installing Overtone 26.1224.0. That report
doesn't establish the exact loaded module paths or behavior after Kuro repair.

The target experience is that a player can close Stagehand, open Kuro and
press Play. Kuro starts the game. No second launcher, per-start command from
Stagehand, settings edit or running companion should be required.

**A one-file deployment is unsupported today.** The current startup file
depends on two local graphics modules. An external bundle also needs a
cooperating launch owner. Neither moving files nor combining two existing
placement modes meets the target. Keep the existing deployment owner and
avoid registering a second one.

## Source review

| Repository | Evidence | Consequence |
| --- | --- | --- |
| Overtone `f897a6065` | `docs/FIRST-DXGI.md` decisions 3–4, `overtone-launch/src/native.rs`, `overtone-layout/src/file.rs` | WuWa's current startup component expects the DXGI and D3D12 modules beside the client. Without them the documented fallback is an unmodded start. The compiler and settings schema are also classified as game-local. A successful game start alone cannot establish compatibility. |
| Prelude `40008b6` | `src/records.rs`, `src/launch.rs`, `src/handoff.rs` | A Kuro record identifies a folder, sometimes its parent. An external launch is observable. Prelude refuses to dispatch it. A process observation cannot identify the selected release or prove mod initialization. |
| Backline `5b8a93d` | `src/catalog.rs`, `src/graphics.rs`, `src/bundle.rs`, `src/activation.rs`, `docs/ACTIVATION.md` | Managed external activation requires a cooperating launcher and reserves all proxy names. The verified bundle path is valid for a hold. Persisting a preview path for later Kuro starts would lose that guarantee. |

This is a Stagehand proposal based on read-only sources. The other projects
have not accepted a new interface. The work is specific to WuWa on Windows.
ZZZ has a separate deployment policy.

## Disposable evidence

Run `cargo test --locked --test parity --test lifecycle kuro_` on Windows.
The tests use inert text and private scratch folders. They neither start a
game nor load a module.

1. [Kuro discovery](../tests/parity.rs) resolves a synthetic parent record.
   The same physical directory is reported with zero through five markers.
   Adding another possible installation makes discovery ambiguous. The
   record stays unchanged. An external dispatch request is unsupported.
   Synthetic observations progress from starter to gap to client to exit.
   The gap is unknown and only the client establishes client visibility.
2. [Backline placement](../tests/lifecycle.rs) uses Example releases A and B
   to exercise the shared filesystem checks. After selecting A and reviewing
   B, the fixture adds `version.dll`, then `d3d12.dll`, then `dxgi.dll`.
   Even the first marker blocks a previously prepared activation. The unused
   hold can be cancelled. Each layout produces `graphics_occupant`, invalidates
   both reviewed revisions and prevents new activation. The old generation,
   bundle, markers and library survive. Once the fixture owner withdraws the
   markers, a fresh review and upgrade succeed.
3. The WuWa launch profile independently rejects each of those three
   resources when declared by another graphics tool. This is a policy
   check. The Example fixture makes no claim about native loading.

## Coordination requests and next experiment

**Overtone** owns the first feasibility decision. Identify the smallest
supported set of local files that preserves normal Kuro startup. Specify
which components can move, including the compiler and schema, and which
readers depend on their location. Provide a disposable compatibility test
that confirms the selected runtime version and companion versions. Retain
an unmodded start if the external set is missing or invalid. If one file is
infeasible, report the measured minimum before proposing packaging changes.

**Prelude** can keep the current discovery and external observation APIs.
Confirm the parent-record and ambiguous-folder cases against its fixtures.
Preserve the distinction between an unknown gap and a finished session.
Do not treat a Kuro record as proof of startup arguments or activation.

**Backline** would need a separately advertised placement covering the local
component and external release under one receipt and directory lock. Keep
the current external checks strict. Specify how to retain a selected release
while Kuro can start independently, including a start concurrent with update,
rollback or collection. Refuse foreign occupants and retain displaced originals.
No cached reservation, permanent launch token or unverified path should
stand in for a durable selection.

**Stagehand** should offer this placement only after the release and owner
both advertise support. Require the existing signed catalog, freshness floor,
game, machine, artifact digests and pinned compiler. Bind the exact local set,
external manifest and directory identity to the review. Recheck the owner,
bindings and revision before any change.

The next joint fixture should use an explicitly cooperating inert reader
after the installer exits. It must see one complete release across an
interrupted upgrade and rollback. Also cover missing companions, stale
selection, a replaced local file after launcher repair, conflicting tools,
and last-user removal. Confirm original restoration and preservation of
library and archive data. Keep live qualification separate.
