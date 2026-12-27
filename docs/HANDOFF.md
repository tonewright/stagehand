# WuWa ownership transfer on Windows

The [Stagehand library](../src/wuwa/handoff.rs) uses Overtone's
`overtone-handoff` v1 program and Backline's Rust API. The
[execution adapter](../src/wuwa/execution.rs) is a Windows library
interface. The JSON CLI cannot issue an approval, run a helper or
write a deployment. Exercise changes only on disposable folders.

The reference contracts are Overtone's `docs/HANDED-OVER.md` and
`docs/WRITER-IDENTITY.md` at `3f02cb492`. Backline
`2783c42` includes the external trial API and the custody and recovery implementation from
`bb902ad`. Prelude is pinned at `d9ef142`. These local Git revisions
must be available to Cargo before building offline.

## What the caller must supply

- One trusted helper and a shared per-user Backline store. Use
  `Deployment::open_user()`. Overtone locates
  custody through the user's local application data even with an isolated
  `OVERTONE_HOME`. In tests the child receives disposable local, roaming,
  home and temporary directories. The Backline store is the `backline`
  child of that same local directory. The [test harness](../tests/fixtures/home.rs)
  isolates each process tree before opening either store. Windows children
  inherit the same disposable `LOCALAPPDATA`, including during interrupted
  claim recovery. Native Linux fixtures isolate both XDG state and data.
  Never copy a receipt between stores.
- One registered WuWa GameLocal binding selected from guarded discovery.
  Supply a fresh `Owner::PendingTransfer` selection for the transfer, with
  Overtone the sole user. Stagehand compares the registration, physical
  directory, library, binding list and Overtone's identity and key. The
  fixture compares Backline's `review_registration` physical identity to
  guarded discovery, requires no prior bindings, rejects an incorrect
  revision and uses `register_reviewed` under exclusive control. Present
  this as a separate approval for an unbound folder. A registration alone
  cannot prove deployment ownership.
- Hold the coordinating inventory lock and exclude other writers
  throughout, including recovery. Include every installed writer and
  nonstandard product directory. Stagehand checks the helper and writer
  files against [reviewed builds](QUALIFICATION.md) before contacting
  the helper. The diagnostic snapshot alone cannot establish completeness.
- Use trusted per-user storage with a stable local application data
  directory outside the game and library. Keep the executable directories
  protected against replacement. Reopen the same binding on restart.

## Execution and persistent approvals

1. While holding the product inventory lock, build an `execution::Inventory`
   with absolute paths for the helper, additional directories and required
   files. The caller cannot supply pins. Use `Inventory::inspect` to show
   every verdict or `Inventory::verify` to require eligibility. Neither
   launches the helper, opens a game or creates an approval store.
2. Call `Executor::open` with that inventory and a fresh selection.
   The adapter checks activity and eligibility, takes each enrolled
   publication lock in order, Overtone's shared bin updater lock and the
   Stagehand session lock, then rescans and pins files and receipts.
   It opens the shared Backline user store. This step creates state and
   **must never be used for a read-only preflight**.
3. Use a pending transfer selection for `release`, `claim` and
   `return_saved`. Stage a verified Proxy before release. The adapter
   preserves an unproven compiler on restoration. A successful release
   stays in the ledger through any separately approved reclaim. For
   `native` supply a fresh Backline selection after custody is taken.
   Stage required signed payloads before requesting layout changes.
4. Present the full serialized `Proposal` and its revision. On explicit
   consent call `approve(proposal, approved_revision)`. The approval
   includes a fresh nonce, selection, inventory digest, full qualification
   report and complete review. Changes in writer evidence invalidate it.
   A new proposal needs fresh consent even when its steps match. Use
   `latest()` after restart. Only an unstarted approval can be cancelled.
5. Call `apply` once with that exact revision. Pass the staged Proxy for
   release and claim only. Stagehand rechecks the plan before persisting
   `started`, then asks the owner to revalidate and execute. A failed
   call can leave either an approved or a started record. Inspect it.
6. For a started record, `resolve(id, false)` checks the result without
   replay. Only `resolve(id, true)` may complete an interrupted Overtone
   operation or undo a matching pending Backline change. Review the
   recovery first. A mismatch or unreadable record stops the workflow.
   Never discard it to force another attempt.

The [ledger](../src/wuwa/execution/storage.rs) keeps the latest approval
per binding and the confirmed release under
`%LOCALAPPDATA%\Stagehand\wuwa`. It syncs a temporary file, replaces the
record in the same directory and verifies readback. The checksum binds
the record to its path and detects corruption. The caller must protect
the directory against malicious edits or replay of an old copy. The
ledger is neither a complete audit history nor a backup of game files.
Overtone owns its saved files and Backline owns its rollback data.

## Order of operations

1. Use `Transfer::inspect` and show the inventory, compiler origin, config,
   tools and status. Stop on activity, unreadable ownership, uncertain
   identity or an unknown response. For Standalone first, use
   `Proxy::stage_for_standalone(store, release, import, binding_id, &route)`
   after product release selection. This caches both signed variants,
   checks common support hashes and validates the graphics and texture
   choices. For Proxy alone use `Proxy::stage`. Backline checks the signed catalog,
   version, compatibility, compiler and artifacts. Stagehand derives the
   adoption map from the verified Proxy destinations.
2. Show `Transfer::release` in full. An exact match proposes `adopt`.
   Only a rejection consisting exclusively of `not_the_release` blocks can
   produce a new `restore` proposal. A delegation to Overtone goes directly
   to restoration. Present the initial blocks, steps, notes, config change
   and `recoverable`. When the compiler's origin is unproven, explain that
   it may belong to another application. Replan with `dxcompiler.dll` in
   `leave` to preserve it. A borrowed schema can also be left in place.
   The Standalone review includes the desired file hashes, version and
   the full external preflight and launcher evidence. Supply only graphics
   and tier tokens. Unknowns are rejected. Release and claim recheck both
   cached variants and Backline's
   profile and tier preflight. Reconstruct the same package on restart.
   Missing bytes or mismatched paths stop the change. Approve any profile
   correction separately. Recovery and saved return do not need a package.
3. Persist the approved `Review`. Call `Transfer::apply` with that review
   and revision. Stagehand repeats the policy checks before a new change.
   Overtone owns the saved files, locks and its journal. Only Overtone can
   complete an interrupted release or return.
4. Require the exact `released` revision and compare Overtone's observed
   files with the approved result. Review and persist `Transfer::claim`
   separately. After delegation the first claim is only `Reclaim`. Verify
   the original baseline and request a second review before installation.
   Adoption uses Backline's `Migrate` with no add-ons. Restoration uses a
   fresh explicit Proxy `Install`. Neither silently selects Standalone.
5. Use `apply_claim` once. Require `taken` plus the committed Backline
   revision, next generation, release, layout, hashes and ownership bits.
   Reclaim alone leaves the folder `released`. After confirmed transfer,
   use the [native lifecycle](ONE-WAY-IN.md) with Backline as owner.
   A migrated format 1 Proxy can enter Standalone by a separate layout
   review. A layout rollback keeps Backline in charge.
6. For a launcher-owned start, `Transfer::prepare_current` verifies the
   owner, checks WuWa arguments and profile with Backline and reserves the
   current deployment. An independent
   Kuro launch still needs a manual check for initialization, mod rendering,
   HDR and gameplay. Seeing a client process proves none of those.
7. To return ownership, remove through Backline first. Keep the registration
   for this workflow. After confirming `released`, review and approve
   `take_back(Back::Saved)` to restore the saved files. `Back::AsItIs` is a
   separate choice that accepts the existing files. Never silently substitute
   it for a failed restoration. Check for `returned` and writable ownership.

## Manual Standalone start

The Windows host can refresh its list of sources with
`Executor::open_observed`. The collector returns the current inventory
and fails closed on errors. Keep the product coordination lock. Refresh
worktrees, installations and running paths even when no product updated.
The PowerShell collector supports `-SourcesOnly -Helper` with the already
selected helper and the same checkout arguments. This mode skips
qualification while Stagehand holds the builder locks. Stagehand compares
the inputs and rechecks the full evidence itself. A refreshed snapshot
alone cannot prevent an old program from running.

For the paired transfer, attach `with_kuro(collect_route)` after
`open_observed`, including on restart. The trusted host supplies a fresh
`KuroRoute` with the verified official launcher path, user, route, tier
source, tool and update revisions, and only the selected graphics and
texture options. Stop collection on an update, unresolved selection,
unknown override or conflicting tool. Do not send secrets or arbitrary
launch arguments. The host remains responsible for establishing provenance
and excluding concurrent changes. The library hashes and identifies the
launcher, never executes it and never forwards tokens to Kuro.

Backline's `preflight_external` covers the binding, profile, tier and
content. Stagehand compares the complete review during release, claim
and migration, including approval and apply. Old options-only records
remain readable for recovery. They cannot authorize a new trial.
Rollback, removal and recovery do not need a usable launcher.

After the approved Standalone migration, call
`review_standalone_test(committed_revision)`. Show the full serialized
Play review. It includes a fresh nonce, the committed deployment, the
launcher and preflight, and the Backline revision for a ready Proxy
rollback. An older deployment without a paired route also needs this
fresh approval. Explain that the renderer is still unconfirmed. Obtain
separate consent for this review's `revision()`. This grants no rollback
permission. A restart requires a fresh Play review.

Call `begin_standalone_test(review, approved_revision)` once. The executor
reconstructs the review, checks custody and the installed image, and
uses `prepare_external_trial`. It refreshes the inventory and the launcher
again before `begin_external_trial` checks the current options and rollback
under lock. Failure during the host refresh cancels the unused reservation.
On a dispatch error inspect the hold. Never fall back to generic dispatch.
Direct starts still use strict `preflight` and `prepare_current`.

Keep the returned dispatch session private and poll the same installation's
`observe_with_snapshot` while the user presses Play in Kuro. Await the
client and then confirmed idle. A missing client leaves an unresolved
hold. On a lost reply inspect the hold instead of dispatching again.
Only after the operator confirms the launcher has stopped and no start
is pending may the host call `reconcile_cancelled` with that exact hold
revision. Backline checks activity. Reinspect before any change.
The detached fixture exercises the missing-client case, stale hold,
blocked concurrent rollback, explicit reconciliation and saved return.

## Interruptions

| Observation | Action |
| --- | --- |
| Lost Overtone answer | Send the identical approved apply. Overtone can report `already`. |
| Overtone `releasing` or `returning` | Require the saved revision before `recover`. Never start Backline's claim in these phases. |
| Backline pending | Overtone can report `taken` with `backline.state = unfinished` and `owned_elsewhere`. Stop ordinary work. With exclusive custody, `recover_claim` verifies the last committed status and Overtone revision, matches the pending approval, requests guarded undo, then checks the exact prior inventory and `released`. |
| Lost Backline answer | Use `reconcile` with the approved claim. Never replay a deployment on the strength of the phase alone. |
| Cancelled or failed claim | Verify restoration and obtain fresh approval for another attempt or a return. Keep both records and every original. |

Both `recover_claim` and `native::recover` compare the original binding ID,
physical directory identity and **Backline plan revision** from
`pending_deployment()` with the saved approval. The Stagehand review digest
is a different value. Backline checks the plan revision again under lock
in `recover_revision`. A missing or mismatched approval leaves the pending
transaction untouched. Preserve older journals for separate review.

## Custody and replacement refusals

Backline takes the shared custody lock before the registry lock, including
on first registration. Stagehand drops its read guard before requesting a
WuWa plan and validates the reopened binding and status. An exact match
to signed bytes alone cannot authorize adoption or reclamation.

| Backline refusal | Stagehand response |
| --- | --- |
| `registration_uncertain` | Check the physical binding before retrying. |
| `shared_store_required` | Check the effective user store and preserve private receipts. |
| `handoff_required`, `handoff_unfinished` | Request Overtone release or recover its existing handoff. |
| `ownership_unknown`, `owned_elsewhere`, `files_changed` | Verify both owners or the changed files. No fallback writer. |
| `replacement_review_required`, `quarantined` | Inspect the old ID with `game::retirement` or the read-only CLI `retirement` command. |

Review the two physical identities, every affected binding, originals,
borrowed files, rollback state and unavailable backups. A missing folder
does not qualify for retirement. For a confirmed replacement, Backline's
`retire` quarantines the old receipt only after approval. Keep the saved
revision to reconcile a lost reply. Use a separate `review_registration`
and `register_reviewed` approval for the replacement. If the original
folder returns, require a fresh review with `can_reactivate` before
`reactivate`. Never use the replacement as a restoration destination.

## Fixture evidence

Run `cargo test --locked --workspace` for the default suite. For the
optional tests use the [signed import](ONE-WAY-IN.md#reproduction) and
prepare the [developer publications and enrollment](QUALIFICATION.md#disposable-lifecycle)
in Stagehand's ignored `target/wp`. No helper, private DLL
or signing material is committed. The signed input was catalog sequence 68.

```powershell
cargo test --locked --test native_wuwa transfer::ownership_roundtrip -- --ignored
cargo test --locked --test native_wuwa transfer::detached_copy -- --ignored
cargo test --locked --test native_wuwa transfer::adopt_signed_proxy_without_displaced_compiler -- --ignored
cargo test --locked --test native_wuwa transfer::adapter::proxy_alone_cannot_start_a_standalone_handoff -- --ignored
```

The first test covers exact adoption, a synthetic private build with
equal-size changes, an existing delegation and a refused delegation after
ownership has returned to Overtone. It exercises stale approvals,
a lost reply, denial of deletion during Overtone removal, cancellation,
a forced child exit mid-Backline installation, recovery and return.
The second requires the existing isolated five-file WuWa input described
in [COPY-TEST.md](COPY-TEST.md). It copies just those files into a new
scratch root. Three activation DLLs differed from signed `26.1224.0`.
The fixture explicitly kept the compiler with unproven origin.

For a fresh private snapshot, the same `transfer::detached_copy` test
accepts `STAGEHAND_WUWA_COPY_ID`. It must be a lowercase SHA-256 digest.
Stage six ordinary detached files under the ignored directory
`target/wp/copy-<id>`. Calculate the ID by concatenating the lowercase
hex SHA-256 strings of `dxcompiler.dll`, `overtone.settings.json`,
`d3d12.dll`, `dxgi.dll`, `version.dll` and `UserEngine.ini` in that order,
then hashing the resulting 384 ASCII bytes with SHA-256. No path to an
installation is accepted. Keep the profile, game executables and library
synthetic. The test expects a private five-file Proxy with an unproven
compiler and a different signed release available for installation.

The test checks the ID in each disposable game before handoff and after
return. It compares every adoption refusal with the actual differences
from the signed import, including a changed schema. The approval pass
also interrupts release and claim on the copied layout and checks recovery.
Never use a fixture approval, receipt or developer enrollment in a live
profile. A snapshot only covers the captured bytes.

The four direct protocol cases verify the signed five-file Proxy, the three-file
Standalone runtime, both launch reservations and cancellations, a
same-version update, repair of a missing runtime, exact Proxy rollback,
removal and return to the original inventory. The profile, user config lines,
library and archive sentinels survive. No module is loaded. A second
compatible signed version was unavailable for this end-to-end transfer.

The native interruption test saves two genuine approvals for the same
binding and generation. A removal approval cannot undo an interrupted
migration. The claim test also proves that an outer Stagehand revision
cannot substitute for the inner deployment revision. Both tests verify
that a refused recovery leaves the transaction for the correct owner.

The [execution fixture](../tests/fixtures/adapter.rs) adds a private
build and a detached copy to the first two commands above. The published
development CLI refuses removal while Backline owns the fixture.
The adapter exercises restart,
cancel, stale inventory, corrupt state, interrupted release, forced exit
during claim, ownership return and separate approvals for layout changes.

The third command builds an exact signed Proxy from the import, with no
displaced compiler, a synthetic Overtone config entry and a separate user
setting. It verifies an adopt plan that leaves every file in place, a
separately approved Backline migration and unchanged Proxy bytes. It
then switches to Standalone, rolls back, removes the runtime and checks
that the compiler and schema remain. Returning the saved deployment
restores the full inventory and preserves the config and profile.

The fourth command stages a complete signed Proxy with the Standalone
runtime deliberately omitted. The pilot refuses to proceed. It also checks
that a Proxy-only package retains its original serialized form. In the
detached adapter case, substituting Proxy alone or changing the profile
after consent leaves the approval unstarted. A different graphics option
at dispatch cannot consume the reviewed start.

Close both WuWa images before running these tests. The activity guard
applies across installations. Once Overtone reports `returned` and
writable, Backline refuses even `unregister` with `owned_elsewhere`.
The fixture checks that refusal and disposes of the isolated user
directory at the end. Never unregister a returned installation as
automatic cleanup.

The landed-builder rehearsal sets `STAGEHAND_LANDED_FIXTURE=1` to select
`target/pilot` instead of `target/wp` for the whole fixture, including
the private authority, policy, cross-test lock and detached copy.
The directory choice is fixed and no request can supply a path. With
Overtone `3f02cb492` the detached inputs differed from catalog 68 in
all three activation DLLs and the settings schema. Both the low-level
round trip and the execution adapter checked the six original digests
after the return. The qualified CLI could read status while its explicit
deployment and removal requests failed the custody check.

## Before the manual Kuro test

See [the pilot procedure](KURO-PILOT.md) for the developer inventory,
one-time enrollment, manual observations and failure handling.

1. Establish provenance for every installed writer and companion, including
   the intended helper. Check the [qualification report](QUALIFICATION.md)
   under a complete product inventory lock.
2. Present the adapter's proposal through a trusted user approval surface.
   Confirm the selected Kuro folder,
   shared stores, ownership, idle state, backup availability, graphics
   tools and eligibility of the signed package. Keep administrator-only
   folders and shared bindings out of this pilot.
3. Obtain explicit approval before any installation change. Signed Proxy
   provides the rollback point. Standalone can be the first configuration
   played. Verify runtime loading, mods, rendering, HDR and gameplay.
   After a failed test, resolve the launch and confirm idle before reviewing
   rollback to Proxy. Returning ownership to Overtone is a separate operation.
