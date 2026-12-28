# ONE-WAY-IN

Both WuWa and ZZZ use Standalone. Signed releases are the default.
Trusted native hosts can explicitly select an [enrolled development
build](OVERTONE.md#development-evidence) through the same deployment owner.
Backline installs
`overtone-d3d12-runtime.dll` as `d3d12.dll`, handles the pinned compiler
and checks the settings schema according to the game description. It
installs no DXGI or startup DLL. The [host](OVERTONE.md#direct-switch-for-both-games)
must route all game writes through Stagehand and one Backline user store.

## Review and apply

These steps use the signed release path.

1. Open `Deployment::open_user()`. Check product transactions and outstanding
   starts. Use guarded discovery and verify the target, actual directory
   identity, prefix, route and all references. Review registration separately.
   Stop on known competing work, uncertain ownership or an unresolved transfer.
   Backline no longer checks Overtone's private store.
2. Select signed bytes with [products](PRODUCTS.md). Use `Runtime::fresh`
   for a new binding. For updates supply the game and recorded release,
   then verify the receipt and returned Standalone layout. Requests with
   a layout field are rejected. Use `Bin::review_runtime` to connect acquisition to the game
   preview. The lower-level `native::stage` accepts a signed local import.
3. Review `Operation::install(release)` on a clean runtime slot, `Ensure`
   on an existing receipt, `Repair` for missing owned files or `Retire`
   for a departing product. Stop on any blocker. An unowned runtime
   conflicts even when its bytes are identical. Preserve it and report
   the blocked step. Do not move tools or change ownership.
4. For game-local operations Stagehand calls `Installation::review` so
   inspection and plan share one observation. Require the complete before
   and after inventories. Collect consent for
   the exact review and persist `native::checkpoint` privately. Refresh
   the locked reference inventory and idle observations. Release Backline
   read guards before mutation. `native::apply` rechecks the selection,
   revision, files and approval before calling Backline once.
5. On a lost reply use `native::reconcile` with that checkpoint. A committed
   change requires the exact next generation, revision, receipt and observed
   files. Unchanged requires the prior status and inspection. Only a matching
   pending journal permits separately reviewed `native::recover`. Its target,
   physical directory identity and revision must match the saved checkpoint.
   Verify restoration on the original binding. Never retry automatically
   or invoke a different writer.
6. Detach users and bindings before final removal. Track ownership from
   the approved placements and retained owned files. Disabled tools can
   appear in both inventories without becoming owned. Leave borrowed files
   alone, even when missing. If a borrowed file returns after review, stop
   and review removal again, even if its hash matches the signed release.
   Restore saved originals.
   Keep the library, archives and recovery evidence.

## Unsupported state

Stop on an old Proxy deployment, saved layout rollback, delegated owner,
relocated tools, transferred receipt, unresolved handoff or incompatible
journal. Preserve files, original backups, store, approvals and pending work.
Do not edit records, create another store or run a legacy cleanup helper.
The host must surface any prior work it knows about before registration.

Backline rejects layout-less WuWa deployments and interprets old
layout-less ZZZ receipts as Standalone. A supported v1 ZZZ receipt keeps
its format through repair. Stagehand requires a complete `DeploymentPreview`
for every native write. A missing preview stops execution.
Recreate approvals from a new review. The checkpoint now records expected
owned files explicitly. Do not convert an old approval or discard pending
work. Product package rollback
and recovery of an interrupted write remain separate from game layout changes.

## Removing several managed games

The host owns the complete reference inventory. Keep registered folders
separate from active product references. Recheck the aggregate removal
revision after consent and use `report.reviewed(binding_id)` to take the
exact review for that binding. Persist its native checkpoint before apply.

After each commit or lost reply, refresh the inventory under the host
lock. If it still lists the completed binding, derive the remaining request
with `request.after_retirement(&store, binding_id, &checkpoint)`. This
requires the matching product, exclusive binding, committed revision,
generation and restored files. An empty registration alone proves nothing.
Keep the checkpoint until the host durably records the completed step.

Review the remaining request with a fresh revision. Repeat the inventory
and checkpoint checks before the next write. Stop on uncertainty or drift.
Neither method unregisters a folder, changes the host's records, authorizes
another removal or cleans up libraries. Shared bindings still follow the
detach flow. The signed `signed_retire_` fixtures cover both orders with
two active deployments, a process restart and drift in the second game.

## Reproduction

Use an eligible detached `index.toml`, `index.toml.sig`, `dxcompiler.dll`,
`overtone.settings.json` and `overtone-d3d12-runtime.dll` for the fixture
version `26.1224.0` under ignored `target/copy-review/signed`. Run from
the Stagehand root with the pinned sources cached.

```sh
cargo test --locked --workspace
cargo test --locked --test parity signed_ -- --ignored --test-threads=1
cargo test --locked --test native_wuwa signed_ -- --ignored --test-threads=1
```

The [shared fixture](../tests/fixtures/shared.rs) uses separate inert games
in one user store. It checks matching and foreign occupants, stale consent,
process interruption, recovery, repair, shared users, removal and restoration.
The [WuWa fixture](../tests/native_wuwa.rs) also checks unsupported records,
replacement review and Windows manual Play observation without launching.
The [copy test](COPY-TEST.md) requires additional private snapshots. No fixture
loads a runtime. One compatible signed version is available, so a real
two-version game update remains unverified.
