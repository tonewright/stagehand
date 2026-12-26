# WuWa through the Kuro launcher

## Working baseline

The [ONE-WAY-IN fixture](ONE-WAY-IN.md) now exercises the three-file
standalone transition, exact rollback and removal under a delegated owner.
It retains game-local placement and leaves Kuro in charge of launching.

See [why WuWa ships these files](WUWA-FILES.md) for the original failure,
the later standalone experiments, accepted tradeoffs and open regressions.
This investigation makes no change to the selected layout.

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

**There is a smaller local layout to evaluate first.** Overtone already has
a standalone D3D12 runtime. Its normal WuWa deployment still selects the
proxy. Keep the current installation unchanged until the standalone mode
has release-specific approval and the owner can preserve the selection.

## What Overtone has already demonstrated

Overtone's `docs/ONE-WAY-IN.md` step 3b and finding 931 record a Kuro
launch of WuWa on 2026-11-28 with build `9c5026aa5`. The standalone
runtime drew mods and the overlay without Overtone's DXGI and startup
modules. Finding 932 describes the comparison run. This predates the
later readiness policy in `docs/STOPPED-HERE.md`. It doesn't qualify the
current release or prove the game directory contained only one file.
Step 5 still calls for parity before changing WuWa's default. Finding 935
also records a different overlay order with ReShade.

Stagehand reverified the detached sequence 68 catalog in the disposable
fixture. The 26.1224.0 Windows x64 row lists distinct standalone and stub
artifacts. The selected file sizes explain the tradeoff.

| Local modules | Signed bytes, excluding shared compiler and schema |
| --- | ---: |
| Current DXGI, D3D12 stub and startup module | 70,394,368 |
| Standalone D3D12 runtime | 70,324,736 |

That saves **68 KiB** and two filenames. The large runtime stays local.
The catalog check used metadata only. No downloaded module ran in this test.
Backline `src/release.rs` currently selects the standalone artifact only for
ZZZ. Always preserve WuWa's game identity and signed release rules.

## Overtone installer experiment

The [optional adapter](../tests/fixtures/overtone_wuwa.rs) calls the original
installer with its WuWa table, in-memory IO, inert payloads and an empty
test library containing an archive sentinel. It tests every subset of six
inputs for both modes. Each row starts from a clean layout.

| WuWa mode | Accepted input sets | Minimum accepted deployment | With all inputs |
| --- | ---: | --- | ---: |
| Default `install` | 8 of 64 | Compiler, DXGI module and D3D12 stub | 5 files |
| Explicit standalone `install_as` | 16 of 64 | Compiler and standalone runtime | 3 files |

These are installer readiness results. Rendering, signature validation and
the release owner's permission to change placement are separate checks.

- `overtone-launch/src/payload.rs` requires the compiler beside the backend
  for shader processing. Supplying it from a cache still produced a local
  copy. Every input without the compiler failed the readiness check.
  The runtime can defer loading it until a shader needs it.
- The game doesn't read the settings schema. The settings screen's
  `schema_to_come` accepted a cached descriptor with no local descriptor.
  Redeploying from that cache copied the descriptor into the game.
  The installed-settings reader still expects the game-local descriptor.
  Two local files would require an agreed schema lookup policy for all
  readers. Do not remove a shipped descriptor from an existing install.
- A complete proxy deployment changed to three files in standalone mode.
  Ordinary WuWa redeployment returned every file in the fixture's client
  directory to the five-file baseline, including the original module bytes.
  The archive sentinel survived each operation. This exercised redeployment,
  not recovery from interruption.

The optional adapter stays out of Cargo's automatic test discovery. A normal
Stagehand build has no Overtone dependency. To repeat the experiment, use
a response file containing the matching Overtone build's dependency search
paths and three `--extern` entries for `overtone_launch`, `overtone_game`
and `overtone_io` rlibs. With the compiler that produced those libraries,
run from the Stagehand root on Windows.

```powershell
rustc --edition 2024 --test tests/fixtures/overtone_wuwa.rs '@target/owner-deps.args' -o target/wuwa-matrix.exe
& ./target/wuwa-matrix.exe --nocapture
```

The local run used existing fast-build libraries and nightly-2026-10-05.
Their exact source revision was not independently attested. The source
review below used the checked-out repositories.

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

**Overtone** should assess the three-file standalone case against the
accepted ONE-WAY-IN tradeoffs and later issues, especially HDR10 bug 299.
Confirm the effective runtime and companion versions, plus the outstanding
graphics-tool cases. Decide
whether all settings readers can use the exact signed release's schema
outside the game. A genuinely small local loader would require a separate
runtime design and an unmodded start if the external set is invalid.

**Prelude** can keep the current discovery and external observation APIs.
Confirm the parent-record and ambiguous-folder cases against its fixtures.
Preserve the distinction between an unknown gap and a finished session.
Do not treat a Kuro record as proof of startup arguments or activation.

**Backline** would first need an explicit, reviewed WuWa standalone selection
in the game-local release and receipt. Preserve this across updates, repair,
rollback and removal. For a future split deployment, use a separately
advertised placement covering the local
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
