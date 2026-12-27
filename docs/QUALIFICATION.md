# WuWa executable qualification on Windows

Stagehand implements Overtone's `docs/WRITER-IDENTITY.md` at `3f02cb492`.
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

For a development machine, use one trusted checkout per repository.

```powershell
$snapshot = ./tools/Inspect-WuwaWriters.ps1 -Checkout $repo
$snapshot.qualification.candidates | Group-Object output,role,verdict
$snapshot.processes
$snapshot.changed
```

The [script](../tools/Inspect-WuwaWriters.ps1) reads Git's linked worktrees,
including pooled checkouts, on each invocation. It includes their normal
Cargo targets and the inspecting shell's CARGO_TARGET_DIR. Add nonstandard
or detached roots with `-DevelopmentTarget`, extra product folders with
`-Directory` and specific mandatory executables with `-Required`. Check
other sessions' overrides and private builder caches separately. The
script checks product uninstall entries, named processes and PATH. If
the shared helper is missing, a single verified development helper can
be selected automatically. Choose among multiple helpers with `-Helper`.
Keep these reports private.

The CLI accepts optional absolute root and image sets `development` and
`running`. The latter comes from the trusted host. Running instances
share one path observation. A qualified companion can remain active.
Active writers and pending swaps stop transfer. A running image needs
independent verification against the actual loaded generation by the
host. A process path alone cannot establish that.

The library distinguishes developer output from an installed product.
It walks the supplied targets at each check, including new profiles,
ready copies, examples, build directories and deps. A missing target
can be a checkout awaiting its first build. A missing mandatory product
directory still fails. Root identities, physical image identities, paths,
origins, activity and proofs enter the review. Cache and profile names
are diagnostic only. Ordinary object and library rebuilds do not change
this review. Unexplained executable outputs remain blockers, including
copies and hard links to known bytes. A full diagnostic can be expensive
on active worktrees. Files disappearing mid-scan, source changes or
any incomplete observation require a fresh review.

The script samples worktrees and processes again after verification.
It cannot see all callers, prevent a racing build, or exclude a retired
checkout's surviving writers. Run outside the fixture processes. Refresh
external sources under coordination on every use. See the [pilot
procedure](KURO-PILOT.md) for what still blocks actual use.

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

For the first Windows development enrollment the trusted host can use
`execution::FirstEnrollment::review(&inventory, independent_policy)`.
Prepare the protected Stagehand directory first. Supply the above JSON
from an independent trusted source with revision 1, exactly one clean
builder and no dirty builds. The review requires a verified published
helper and records physical identities for the home and checkout. It
shows the proposed policy and the projected inventory. Other unknown
writers can still block deployment after enrollment.

Show the full review and obtain consent for its `revision()`. Recollect
the inventory under host coordination and call
`install(&current_inventory, &approved_revision)`. This rechecks the
publication under its lock, pins the files, creates `writers.json` only
if absent and verifies readback. A changed publication, replaced checkout,
busy builder or existing policy stops enrollment. Inspect the destination
after a lost answer. There is no overwrite, merge or CLI enrollment.
Existing policies remain readable. Changing or revoking trust is a separate
host operation. Always verify the resulting inventory before deployment.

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
  unpartitioned runtime and MCP rows still need the claim. For Timbre,
  require the [separate signed installed image](PRODUCTS.md#signed-timbre-setup-and-installed-app)
  with `installed_for` and the unique matching Windows setup. An installer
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

The default suite uses ephemeral fixture keys and inert files. After a
Windows build, run `pwsh -NoProfile -File tests/fixtures/worktrees.ps1`
for disposable Git discovery, simulated activity and a pending swap.
For the [optional Windows suite](HANDOFF.md#fixture-evidence), use a separate
disposable Windows build authority. The local run used Overtone
`3f02cb492f7ed9882159fadfb7c41881c2920083`, nightly 2026-10-05 MSVC,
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
bytes with a new generation. The real CLI can read status and refuses deployment and
removal on a synthetic
Backline-owned folder. No game or runtime DLL is launched.

Signed catalog 68 supplies runtime `26.1224.0` without any writer claims.
The positive release tests use signed synthetic rows and a simulated
platform verdict. A real released writer with both signatures, a protected
live inventory coordinator, user approval UI and Kuro gameplay remain
unverified.
