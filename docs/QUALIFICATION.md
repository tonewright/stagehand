# WuWa executable qualification on Windows

The [execution adapter](HANDOFF.md) accepts two local builds for disposable
testing. The installed inventory has **not** cleared this check. No installed
executable was run to obtain a verdict. The helper is still unreleased.

## Read-only diagnostic

Build the Stagehand CLI with `cargo build --locked`. In PowerShell 7 from
the repository root, with the local helper available, run

```powershell
$snapshot = ./tools/Inspect-WuwaWriters.ps1
$snapshot.qualification.helper
$snapshot.qualification.candidates | Format-Table role, verdict, path
$snapshot.qualification.eligible
```

Use `-Directory` for additional product folders, including development
outputs used for deployment, and `-Required` for individual files that
must exist. Both accept arrays. Use `-Helper` to inspect another helper.
The [script](../tools/Inspect-WuwaWriters.ps1) checks product uninstall
locations, named processes and PATH. It invokes only Stagehand. Keep
reports private because they contain absolute paths.

The Windows JSON request takes one inventory. Replace the placeholder
with an absolute path.

```json
{"version":1,"command":"qualify","inventory":{"helper":"<absolute path to overtone-handoff.exe>","directories":[],"required":[]}}
```

Read `result.eligible` even on exit 0. An error or false verdict stops
the transfer. The CLI has no approval or dispatch command.

The [library](../src/wuwa/execution/qualification.rs) always inspects
`Overtone/bin`, `Timbre`, `Programs/Overtone` and `Programs/Timbre` under
local application data. It also checks supplied directories and existing
parents of required files. Scans are nonrecursive. All executables in the
shared bin and product-named executables in other directories are candidates.
Missing required files, unreadable files and unknown builds block approval.
Explicit directories must exist. A name identifies a possible role. Only
the corresponding reviewed bytes can qualify for that role.

This conservative scan includes companions. An unrecognized MCP executable
does not establish that it deploys files or predates custody checks. The
local snapshot found an unrecognized shared-bin companion and additional
unmatched Overtone and Timbre executables in development folders. A product
owner must identify which builds can write, supply independently verifiable
build evidence and account for other locations, renamed writers and running
versions. Never use a diagnostic hash alone to extend the accepted list.

## Approval boundary

The trusted product caller must supply a complete, locked inventory and a
fresh selection to `Executor::open`. A PowerShell snapshot can go stale.
The adapter holds read handles denying replacement, takes the same
`Overtone/bin/.lock` as Overtone's shared updater, then takes Stagehand's
session lock and rescans. The updater lock does not cover separate product
directories. Protect all parent directories and coordinate other installers
for the whole session, including recovery.

The proposal includes the qualification report. Its revision covers the
selection, review and a versioned digest of the inventory, report and
approval directory. Stagehand rechecks the evidence during planning,
approval, apply and recovery. A newly discovered writer or a changed
inventory after restart invalidates the approval. Older records without
the report remain readable. They cannot authorize execution or recovery
under the new rules. Preserve any interrupted record for separate review.

## Local build evidence

An unmodified Git archive of Overtone
`22a3abe75dcc1cb79d57202651851e3500ce0b7e` includes the writer guards
from `7729a00fc67b49033b06fa13d604fa54b2c93273`. The build used isolated
Cargo caches, checked registry packages against the lockfile and ran offline
on Windows x64 MSVC with `nightly-2026-10-05`. The lockfile SHA-256 was
`b431ed21d18a27a234bfa178d15d526326ef479fdd9858e27ce7881e42690588`.

From the disposable source export, with its frozen dependencies available,
the build commands were

```powershell
cargo build --frozen --release -p overtone-handoff -j 6
cargo build --frozen --release -p overtone-launch --bin overtone -j 6
```

Keep the original release artifacts in Stagehand's ignored
`target/qualification/pinned` before testing. Cargo can relink the programs
for tests. Rebuilds can differ and require their own review.

| Executable | SHA-256 |
| --- | --- |
| `overtone-handoff.exe` | `bcd5bd0e293e4136d481c93e5241c79acdc18fbbccaa69ce370664cce2298f84` |
| `overtone.exe` | `72692cd32b542aac135898c6c536736cfd14b1c19d86edb636af968b7fca1085` |

These local pins give no permission to install or distribute either
executable. Signed runtime selection, catalog floors and Backline's package
checks remain independent. No Timbre, elevated helper, sound tool or
companion build has been qualified here.

## Tests and coordination

The [Windows fixtures](HANDOFF.md#fixture-evidence) exercise the helper,
approval restart, changed inventory, wrong roles, missing files, refused
caller-supplied hashes and contention with the updater. A copy of the
qualified CLI receives only a synthetic profile and disposable homes.
Its WuWa removal command refuses the Backline-owned layout and the files
remain intact. The game and runtime DLLs are never started.

Overtone's frozen release tests for `overtone-custody`, `overtone-handoff`
and `overtone-launch` passed 166 ordinary tests. With Backline `a60c13b`
and signed `26.1224.0` (catalog sequence 68), the additional signed
handoff test passed. The optional private-build test failed at Overtone's
`overtone-handoff/tests/with_backline.rs:164` when it expected delegation
after `take_back(as_it_is)`. Current Backline protects the returned folder
with `owned_elsewhere`. Stagehand tests this refusal and tests an existing
delegation separately. Overtone should assert the refusal and exercise
delegation and reclaim on a fresh fixture. No upstream files were changed.
