# WuWa ONE-WAY-IN transition pilot

The [library](../src/wuwa.rs) coordinates a same-release layout change on
Windows. The only transaction implementation is a disposable fixture.
No live installation has been migrated. The existing game review command
remains read-only.

| Action | Required input | Expected result |
| --- | --- | --- |
| Migrate | Exact five-file WuWa proxy layout, verified release with both variants | Three files. The full standalone runtime takes the D3D12 slot. The compiler and schema stay unchanged. The owner retains the exact proxy image for rollback. |
| Rollback | Exact three-file result and saved proxy identities from that migration | All five original digests match again at the same release. |
| Remove | Either intact owned layout and a verified restoration baseline | Only the original compiler or borrowed support files remain. Removal needs no new runtime download. |

The standalone runtime is a different signed artifact from the D3D12 stub.
Both deployments stay game-local. See [the file history](WUWA-FILES.md) for
the Kuro comparison, HDR10 risk and graphics-tool limitations.

## Authority and approval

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
6. Removal leaves the registration delegated. A separate owner handback
   requires Backline to verify its original baseline before reclamation.
   Never unregister a shared or unrestored destination.

## Windows reproduction

Run `cargo test --locked --test one_way` for the standalone Stagehand suite.
The tests use inert text, a test-only signed catalog, private Backline
stores and synthetic launcher records. Backline's normal activity guard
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
absent rollback data, shared consumers, a changed delegation, interrupted
publication, a lost reply and disagreement between receipt and disk.
The interruption test models a provider journal in memory. It does not
establish power-loss durability or actual DXC restoration by Overtone.

## Coordination for the next integration

These are requests against the reviewed sources. No upstream change or
agreement is implied.

| Owner | Interface exercised | Remaining work |
| --- | --- | --- |
| Overtone, checkout `12ae671bf` | `install`, `install_as`, `remove` through local fast-build libraries with inert files. Exact build provenance was not attested. | Persist a reviewed WuWa mode across ordinary deployment, repair, Play and uninstall. Supply durable inventory, original storage, ownership exclusion and recovery if retaining the delegated model. |
| Backline `5b8a93d` | Guarded registration, inspection, delegation and baseline-checked reclamation. | Prefer an explicit native WuWa layout on signed resolution, planning and receipts so Backline can own the full transaction after a supported transfer. Its current WuWa resolver selects the proxy. Do not select ZZZ as a substitute. |
| Prelude `40008b6` | Kuro parent discovery, directory identity and activity through Backline. | Keep an independently started Kuro session observable. No change to dispatch is needed for this comparison. Process visibility cannot confirm runtime initialization. |

The pilot does not supply a production owner, transfer a live registration,
modify the library or profile, start Kuro or verify gameplay. The user's
reported successful play remains evidence for the five-file layout only.
