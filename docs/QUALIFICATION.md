# WuWa executable qualification on Windows

Stagehand implements Overtone's `docs/WRITER-IDENTITY.md` at `c0bb5fdc6`.
The [adapter](HANDOFF.md) checks two kinds of evidence. A release needs
a signed file claim and Windows platform trust. A developer publication
needs a current receipt from a separately enrolled builder. The old
fixture hashes grant no authority. The installed inventory is still
unqualified.

## Read-only diagnostic

Build the CLI with `cargo build --locked`. Run from PowerShell 7.

```powershell
$snapshot = ./tools/Inspect-WuwaWriters.ps1
$snapshot.qualification.helper
$snapshot.qualification.candidates | Format-Table role, verdict, path
$snapshot.qualification.eligible
```

The [script](../tools/Inspect-WuwaWriters.ps1) checks the shared-bin helper
by default. Use `-Helper` for another publication, `-Directory` for additional
product directories and `-Required` for exact paths that must be present.
It supplements the list with product uninstall locations, named processes
and PATH. Keep reports private because they contain absolute paths.

Pass one or more Cargo target roots to `-DevelopmentTarget` to include
development outputs. The script adds existing debug, fast, measure,
release and release-next folders, both native and under the Windows x64
target triple, and product copies published under `ready`. The library
also checks examples. Include each relevant worktree and custom output
location. Run the final diagnostic after the fixture processes exit so
their temporary helper paths do not enter the running process inventory.
Ordinary Cargo outputs cannot inherit the evidence of a published build.
Check the source ancestry separately before asking Overtone's builder
to publish. A branch name or commit alone cannot identify existing bytes.

The Windows CLI accepts one request such as

```json
{"version":1,"command":"qualify","inventory":{"helper":"<absolute helper path>","directories":[],"required":[]}}
```

An error or `result.eligible = false` stops the transfer. No request can
supply keys, policies, exemptions or expected hashes. The diagnostic
never runs candidates, creates locks, opens an owner store or approves a
change. The Windows platform check can invoke the system signature verifier.

## Authority and inventory

A trusted product coordinator supplies a protected
`%LOCALAPPDATA%/Stagehand/writers.json` through an independent enrollment
process. Do not import a builder's own policy on demand. A missing file
provides no trust. This example shows the schema with placeholders. Omit
`release` for a development-only inventory or use an empty `developers`
array for a release-only inventory.

```json
{
  "revision": 1,
  "developers": [{
    "home": "<canonical private builder home>",
    "checkout": "<canonical checkout>",
    "builder": "<builder SHA-256>",
    "spki": "<base64 Ed25519 DER SPKI>",
    "profiles": ["dev", "fast"],
    "bins": {"overtone-handoff": [], "overtone": []},
    "rustc": "<exact trimmed rustc -vV output>",
    "allow_dirty": false
  }],
  "release": {
    "kept": "<absolute path to authenticated kept.toml>",
    "floors": [{"sequence": 1, "digest": "<accepted index SHA-256>"}],
    "contracts": {}
  }
}
```

Use a positive policy revision. Rotate it when enrollment changes. Protect
the policy, catalog floors, builder homes, executables and their parents
against substitution and rollback. Use a distinct key and home per checkout.
Retire pooled worktrees on reuse. Stagehand does not provision ACLs, hold
private keys or authorize source changes. The developer must trust the
build account, reviewed tree, builder, toolchain and dependencies. A builder
compromise requires revocation and review of outstanding operations.

The [scanner](../src/wuwa/execution/qualification.rs) includes each enrolled
publication profile and current receipt, the helper's parent, parents of
required paths, supplied folders, their Cargo examples, the roaming Overtone
payload, local Overtone bin and default per-user product directories. An
orphan receipt, unreadable file, unknown executable, old updater image or
missing required path blocks the session. Both MCP servers are companions
when verified. They do not contribute to direct writer hashes. The CLI,
elevated helper, sound tool and spike example are Overtone writers.
Timbre's removal and simulation code runs in Timbre. Loose executables
named after those libraries have no recognized claim.

A directory scan cannot establish completeness. The trusted host must
include all actual writers, renamed and running copies, development
profiles, payload caches, pending replacements and custom locations.
Keep unrelated tools outside publication folders. Control indirect
launchers, Cargo, forte, installers and updaters under the same inventory
coordination throughout the transfer and recovery. No evidence makes an
administrator-only folder eligible.

## Evidence and approval

- [Release verification](../crates/index/src/lib.rs) authenticates the
  original kept index under the two release keys, checks expiry and all
  supplied floors and requires the exact stamp already accepted by the
  updater. The host supplies current floors from every relevant store and
  contracts of products staying in place. Qualification cannot advance a
  floor. A single live compatible file must match product, raw filename,
  Windows x64 machine, size, hash and explicit `v1/<role>`. Legacy
  unpartitioned runtime and MCP rows still need the claim. An installer
  cannot establish the identity of its extracted application. Stagehand
  checks Windows signature trust on the pinned file and records the
  stamp, product, version, commit, contracts and file row.
- [Development verification](../src/wuwa/execution/qualification/dev.rs)
  accepts only the publisher's canonical `bin/<profile>/<bin>.exe` and
  `current/<profile>/<bin>.json` pair. Each bin maps to its exact allowed
  Cargo feature list. The builder checks source review and ancestry.
  Stagehand verifies Ed25519 over the domain and exact JSON bytes, checks
  the checkout, builder, toolchain, package, kind, target, profile, role,
  custody version, dirty policy, size and digest. It retains all signed
  fields including tree, revision, lockfile and generation, plus the
  envelope and signer digests. Even a Cargo release profile under this
  builder remains development evidence. No static list of executable
  hashes is needed.
- The [executor](../src/wuwa/execution.rs) takes the enrolled
  `inventory.lock` files in canonical order by exclusive creation before
  the shared updater and session locks. Delete-on-close releases only
  locks created by this session, including on process termination.
  Existing locks stop execution. Under lock Stagehand rescans and holds
  read handles denying replacement of images and current receipts.
  It binds the policy digest, revision, evidence, selection and full review
  to a new approval in domain `wuwa/execute/3`. Rechecks cover preview,
  consent, apply, restart and recovery. Changed bytes, an identical relink
  with a new generation or a policy change require new consent. Preserve
  interrupted records. Older approvals cannot authorize dispatch.

## Disposable lifecycle

The default suite uses ephemeral fixture keys and inert files. For the
[optional Windows suite](HANDOFF.md#fixture-evidence), use a separate
disposable Windows build authority. The local run used Overtone
`c0bb5fdc66e33c27d678f87fda5dcd13ae05af30`, nightly 2026-10-05 MSVC,
Node 22.18 and frozen dependencies. From a disposable clone in ignored
`target/wp/src`, follow Overtone's writer instructions with sibling
`target/wp/auth` in a private lab. Review the tree, publish
`overtone-handoff` and `overtone` at profile `dev`, and prepare the
independently reviewed fixture policy at `target/wp/trust.json`.
Include the signed runtime import and detached files described in
[HANDOFF](HANDOFF.md). Retire the disposable private key after publishing.
The harness places the policy only in isolated test homes. The live
profile must never be enrolled with a test key.

The reference builder's two receipts verified. The cross-project tests
against Backline `a60c13b` passed signed adoption, private restoration and
the separately delegated case. The adapter also checks two publications
from a second ephemeral builder, including changed bytes and identical
bytes with a new generation. The real CLI refuses removal on a synthetic
Backline-owned folder. No game or runtime DLL is launched.

Signed catalog 68 supplies runtime `26.1224.0` without any writer claims.
The positive release tests use signed synthetic rows and a simulated
platform verdict. A real released writer with both signatures, a protected
live inventory coordinator, user approval UI and Kuro gameplay remain
unverified.
