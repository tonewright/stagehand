# WuWa ownership transfer on Windows

The [Stagehand library](../src/wuwa/handoff.rs) uses Overtone's
`overtone-handoff` v1 program and Backline's Rust API. The only program
adapter is a [disposable fixture](../tests/fixtures/transfer.rs). This
exercise never opens an installed product, launches a game, edits another
project or switches the default layout. Keep live transfers disabled.

The reference contract is Overtone's `docs/HANDED-OVER.md` at
`22a3abe75`, including writer changes from `7729a00fc`. Backline
`a60c13b` includes the custody and recovery implementation from
`bb902ad`. Prelude remains at `40008b6`. These local Git revisions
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
  fixture creates a registration under exclusive control. A registration
  alone cannot prove deployment ownership.
- Hold the coordinating inventory lock and exclude all other writers
  throughout, including recovery. Provide the observed digest and an
  independently trusted custody-compatible digest for each installed
  product. Legacy, unknown, malformed or mismatched builds stop before
  contacting the helper. The fixture models this inventory. Real product
  discovery and signed writer qualifications are still outstanding.
- Keep each serialized review and its separately approved revision in
  durable, trusted product storage. Reopen the same binding on restart.
  The fixture exercises serialization and process restarts. It does not
  implement a production approval database.

## Order of operations

1. Use `Transfer::inspect` and show the inventory, compiler origin, config,
   tools and status. Stop on activity, unreadable ownership, uncertain
   identity or an unknown response. Use `Proxy::stage` on a private import
   after product release selection. Backline checks the signed catalog,
   version, compatibility, compiler and artifacts. Stagehand derives the
   adoption map from the verified Proxy destinations.
2. Show `Transfer::release` in full. An exact match proposes `adopt`.
   Only a rejection consisting exclusively of `not_the_release` blocks can
   produce a new `restore` proposal. A delegation to Overtone goes directly
   to restoration. Present the initial blocks, steps, notes, config change
   and `recoverable`. When the compiler's origin is unproven, explain that
   it may belong to another application. Replan with `dxcompiler.dll` in
   `leave` to preserve it. A borrowed schema can also be left in place.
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
   current deployment. The test cancels every reservation. An independent
   Kuro launch still needs a manual check for initialization, mod rendering,
   HDR and gameplay. Seeing a client process proves none of those.
7. To return ownership, remove through Backline first. Keep the registration
   for this workflow. After confirming `released`, review and approve
   `take_back(Back::Saved)` to restore the saved files. `Back::AsItIs` is a
   separate choice that accepts the existing files. Never silently substitute
   it for a failed restoration. Check for `returned` and writable ownership.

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
put a trusted local build of `overtone-handoff.exe` under Stagehand's
ignored `target`. Overtone documents `cargo build --release -p overtone-handoff`
for its own build session. This run compiled its unchanged v1 program
locally against available fast-build libraries. Their exact provenance
was not independently attested. No helper, private DLL or signing material
is committed.

The local helper's SHA-256 was
`65103feacb9f2638965ce364662dc1e34861479522cc74b79e33706d1675cd73`,
matching the test binary in Backline's handoff. This identifies the
fixture executable only. The signed input was catalog sequence 68.

```powershell
cargo test --locked --test native_wuwa transfer::ownership_roundtrip -- --ignored
cargo test --locked --test native_wuwa transfer::detached_copy -- --ignored
```

The first test covers exact adoption, a synthetic private build with
equal-size changes and a delegated build. It exercises stale approvals,
a lost reply, denial of deletion during Overtone removal, cancellation,
a forced child exit mid-Backline installation, recovery and return.
The second requires the existing isolated five-file WuWa input described
in [COPY-TEST.md](COPY-TEST.md). It copies just those files into a new
scratch root. Three activation DLLs differed from signed `26.1224.0`.
The fixture explicitly kept the compiler with unproven origin.

All four cases verify the signed five-file Proxy, the three-file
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

## Before the manual Kuro test

1. Qualify the helper build and every installed Overtone or Timbre writer
   against trusted custody-compatible build digests. The fixture writer
   inventory is simulated.
2. Provide a trusted product adapter and durable approval storage. The
   Stagehand CLI has no live writer. Confirm the selected Kuro folder,
   shared stores, ownership, idle state, backup availability, graphics
   tools and eligibility of the signed package. Keep administrator-only
   folders and shared bindings out of this pilot.
3. Obtain explicit approval before any installation change. First confirm
   Proxy through Kuro, including the loaded runtime, mods, rendering, HDR
   and gameplay. Close the game and confirm idle before separately approving
   Standalone. Repeat the same checks. On failure, review rollback to
   Proxy. Returning ownership to Overtone is a separate operation.
