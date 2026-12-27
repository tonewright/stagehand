# WuWa ONE-WAY-IN

Choose the transaction path from the registered deployment owner. Use
[`stagehand::native`](../src/native.rs) for Backline-owned game-local
deployments. The original `wuwa::native` path re-exports this module.
A native checkpoint requires Backline's complete before and after inventories.
The Overtone v1 ownership transfer and Kuro policy remain specific to WuWa.
The [delegated pilot](../src/wuwa.rs) covers a cooperating external owner
separately. Never try the other writer on failure. All testing here uses
disposable targets. The game review CLI remains read-only.

For an existing Overtone deployment, start with the [reviewed ownership
transfer](HANDOFF.md). An exact signed Proxy can be adopted in place.
A private build or an Overtone delegation requires a restoration review.

| Action | Required input | Expected result |
| --- | --- | --- |
| Migrate | Exact five-file WuWa proxy layout, verified release with both variants | Three files. The full standalone runtime takes the D3D12 slot. The compiler and schema stay unchanged. The owner retains the exact proxy image for rollback. |
| Rollback | Verified Standalone and the saved Proxy image from migration | Restore the saved Proxy release and all five original digests. Native rollback can span a Standalone update. |
| Remove | Either intact owned layout and a verified restoration baseline | Only the original compiler or borrowed support files remain. Removal needs no new runtime download. |

The standalone runtime is a different signed artifact from the D3D12 stub.
Both deployments stay game-local. See [the file history](WUWA-FILES.md) for
the Kuro comparison, HDR10 risk and graphics-tool limitations.

## Native Backline deployment

Backline `2783c42` includes the native changes from `1a88cee` and custody
checks from `bb902ad`. Prelude
is pinned at `d9ef142`. Both Git pins can be populated locally before an
offline build. Upgrade every writer before creating a format 2 receipt.
For a fresh Stagehand game-local install, `Operation::install(release)` and
the JSON `install` request with no layout select Standalone. Stagehand
sends an explicit layout to Backline and includes it in the reviewed revision.
Unsupported choices fail. Explicit Proxy remains available where supported.
For existing receipts use `Ensure` to preserve the layout. Never reorder
Backline's layout list to change the product default. Backline uses its
first entry to interpret older receipts that predate a recorded layout.
The ownership transfer still uses a signed Proxy baseline before migration.

1. Use `discover_guarded` and compare the candidate's directory identity and
   binding IDs with the review. Register only a clean fixture or reopen an
   existing Backline binding. Use WuWa and GameLocal in both layouts.
   The caller must hold its authoritative product reference lock and
   provide a fresh selection with one binding and only Overtone using it.
   Verify any launcher-declared tools separately. The CLI's claims about
   users and ownership cannot authorize a change.
2. Select a compatible release using the product's verified catalog and
   accepted floors. Call `native::stage` on a private signed import. Backline
   checks its own catalog floor, contract pins, compiler and artifacts.
   Migration stages both layouts at the installed version. Rollback stages
   the current Standalone and Proxy at `status.rollback_release`. No
   acquisition is required for removal. Use [shared acquisition](PRODUCTS.md)
   to reconcile both stores before approving the product set. Standalone
   calls to `native::stage` only see the Backline store.
3. Use `game::plan` with `Install`, `MigrateLayout`, `RollbackLayout`, `Ensure`,
   `Repair` or `Retire { product: "overtone" }`. Review the guarded target,
   prefix, library, steps, both inventories and original compiler. A complete
   format 1 Backline Proxy receipt can migrate. Ordinary `Migrate` concerns
   legacy file adoption and cannot authorize this switch. Fresh Standalone
   has no rollback history. Only missing managed files qualify for repair.
   A missing required borrowed file blocks repair and Ensure. Final removal
   can proceed if the receipt identifies the file as borrowed and both
   inventories show it absent. If the file reappears, review removal again.
4. After approval, persist the serialized `native::checkpoint(&review)`
   result durably in trusted product state. Keep one outstanding change per
   directory. Stagehand rechecks the full review and checkpoint before
   `native::apply` calls Backline once. Backline rechecks the deployment
   revision under its lock, owns all backups, writes and recovery, and
   retains the saved Proxy through Standalone updates.
5. On a lost reply use `native::reconcile` with the saved checkpoint.
   `Committed` requires the approved Backline revision, next generation,
   expected layout, release, rollback version, file hashes and ownership.
   `Unchanged` means the prior receipt and inspection still match, including
   after cancellation or a no-op. For `RecoveryRequired`, use
   `native::recover` while idle to undo and verify the prior state.
   The pending binding, directory identity and deployment revision must
   all match. Keep other writers excluded through recovery. Stop on uncertainty or drift.
   Never retry automatically, delete a journal or manufacture a receipt.

### Reproduction

Run `cargo test --locked --test native_wuwa` for ownership and invalid
catalog checks. For the [signed tests](../tests/native_wuwa.rs) place
the detached signed `index.toml`, `index.toml.sig`, compiler, schema,
`overtone-d3d12.dll`, `overtone-d3d12-runtime.dll`, `overtone-dxgi.dll`
and `overtone-start.dll` in the ignored `target/copy-review/signed` import.
Run `cargo test --locked --test native_wuwa signed_ -- --ignored` for the
native cases. On Windows run `cargo test --locked --test parity signed_zzz -- --ignored`
for the same default and removal on the ZZZ layout. The Windows transfer cases also need the helper and snapshot
described in [HANDOFF.md](HANDOFF.md#fixture-evidence).
Use an eligible catalog for the fixture version. Never bypass expiry or
signature checks. These tests never load the modules or launch a game.

The local run used sequence 68 and runtime `26.1224.0`. Windows uses a
synthetic Kuro parent record. Linux uses an explicit root and disposable
Proton path mappings. The tests cover ordered migration, cancellation,
process exit after the first write, recovery, lost reply, no-op update,
repair, exact rollback, removal, displaced and borrowed files, and
refusal of altered approvals, shared users and foreign occupants.
They also exercise a genuine format 1 Backline installation. A successful
two-version upgrade and rollback was exercised by Backline's own inert
signer tests. Stagehand's detached input has only one compatible version.

## Delegated pilot

1. A fixture registers a clean WuWa root found through Prelude's Kuro reader.
   Backline delegates it to the fixture acting as Overtone **before** the
   fixture installs the old layout. Stagehand never grants itself ownership.
   A working legacy install does not automatically meet this condition.
2. The owner supplies a locked `Transaction` and authoritative `Inventory`.
   Only a single matching binding with Overtone as sole consumer is supported.
   The owner must report recovery, unverified backups or unsupported tool
   arrangements before permitting a change. Never derive this inventory from
   user input or the presence of files.
3. Use `wuwa::plan` with that transaction and a Backline installation.
   For a layout change, provide the current verified catalog and the exact
   five source assets for both layouts. The owner supplies the reconciled
   sequence and digest, compatible contracts and trusted compiler pin.
   The selected runtime must remain listed and eligible. Stagehand checks
   architecture, signed lengths and hashes, including rollback assets.
   The unchanged compiler is inspected separately. The package contains
   neither a replacement compiler nor an executable helper.
4. Review the action, before and after inventories, target and revision.
   `wuwa::apply` rebuilds the plan and verifies the delegation generation,
   registered paths, physical directory, view, idle state, observed slot
   hashes and references before invoking the owner once. Both the owner's
   inventory and the disk image must match afterward.
5. Publication and crash recovery belong to the owner. Its exclusive lock
   must span final validation, publication and readback. A Backline read
   guard only protects the inspection. The owner must recheck activity
   and identity at mutation time. An ambiguous result requires reconciliation
   against the saved generation and digests before a fresh review. Never
   retry with a second writer.
6. Removal leaves the registration delegated. Backline refuses reclamation
   without Overtone's durable v1 release, even at the exact original
   baseline. The in-memory pilot tests that refusal. The Windows handoff
   tests exercise successful reclamation.
   Never unregister a shared or unrestored destination.

### Windows reproduction

Run `cargo test --locked --test one_way` for the standalone Stagehand suite.
The tests use inert text, a test-only signed catalog, isolated user
homes and synthetic launcher records. Backline's normal activity guard
applies even to inert games sharing WuWa's image names.

For the optional Overtone comparison, prepare the matching dependency
response file as described in [KURO.md](KURO.md#overtone-installer-experiment).
Use Overtone's matching compiler for the first command and Stagehand's
toolchain for Cargo.

```powershell
rustc --edition 2024 tests/fixtures/overtone_wuwa.rs '@target/owner-deps.args' -o target/owner-wuwa.exe
cargo test --locked --test one_way overtone_owner_parity -- --ignored
```

The [adapter](../tests/fixtures/overtone_wuwa.rs) accepts only a history of
fixture actions. It runs Overtone's original install, explicit standalone
install and removal in memory. The test compares its resulting bytes with
Stagehand's planned digests and mirrors them in the temporary layout for
Backline inspection. It includes a borrowed inert compiler. Separate tests
model restoration of a displaced original, a borrowed schema, changed files,
absent rollback data, shared consumers, refused reclamation, interrupted
publication, a lost reply and disagreement between receipt and disk.
The interruption test models a provider journal in memory. It does not
establish power-loss durability or actual DXC restoration by Overtone.

## Coordination for the next integration

The [Windows transfer tests](HANDOFF.md) cover the following interfaces.

| Owner | Interface exercised | Remaining work |
| --- | --- | --- |
| Overtone `3f02cb492` | Reviewed v1 handoff, separate delegation case and [writer qualification](QUALIFICATION.md). | Supply trusted published writers and coordinate the installed inventory. |
| Backline `2783c42` | Native signed layouts, shared custody locks, reviewed replacement registration and revision-bound recovery. | Qualify the physical binding and shared user store before live deployment. |
| Prelude `d9ef142` | Kuro parent discovery, directory identity and activity through Backline. | Keep an independently started Kuro session observable. No change to dispatch is needed for this comparison. Process visibility cannot confirm runtime initialization. |

For a future launcher-owned start, keep WuWa preflight and use Backline's
`prepare_current` after deployment. Only an Ensure approval is suitable for
`prepare_start`. An independent Kuro launch still needs a manual check for
initialization, mods, rendering, HDR and gameplay. The user's successful
play is evidence for the five-file layout only. No live transfer or default
change has been performed.
