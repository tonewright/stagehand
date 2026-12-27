# Product transactions

## One lock and one signed selection

Use [products::Bin](../src/products.rs) for the private updater bin. Existing
`mcp::Bin` handles use the same lock, record and cache. Format 1 tracks MCP
placement and the shared catalog floor. Format 2 adds the coordinated set.
`inspect` reports the last recorded builds, floor and need for recovery.
A pending record requires recovery before any new set can be prepared.

1. Accept the signed catalog before selection. Supply all trusted store
   observations. An index can advance the floor even when selection fails.
   Pass the shared Backline store whenever it exists, even for an installer-only
   request. Stagehand reads `accepted_catalog()` before selection, reconciles
   every supplied sequence and digest, and independently verifies newer
   Backline bytes before caching them. This can initialize an empty bin.
   A damaged store, equal-sequence conflict or expired highest catalog stops
   acquisition. An external floor without matching bytes requires a new import.
2. Call [resolve_set](../src/products/acquisition.rs) with the requested
   products in priority order, current contracts and installed versions.
   A managed MCP version comes from the bin. If it stays in place, its
   current signed row must match the installed bytes and constrains the set.
   Use `Runtime::fresh(game)` only for new installs. For updates supply the
   layout on the owner's receipt. Omit the runtime target for a development
   runtime staying in place.
3. Resolution can advance Backline's catalog. Stagehand gives Backline the
   exact signed bytes and signature in private scratch, compares the version,
   layout, names, URLs, lengths and digests, and leaves the extracted compiler
   pin with Backline. The acquisition revision covers the bin, journal, inputs
   and complete selection including Backline's dependencies. Cache hits may
   change across attempts. Stagehand reads Backline's accepted index again
   even on refusal. On success it compares the exact index bytes and sequence
   and binds missing-file and staging calls with `Source::at_catalog`.
   The two stores retain separate locks. Refresh both before authorizing
   placement. No game files change here.
4. Release the handle for downloads and review. Use the missing installer
   product IDs and Backline's missing files. Reopen, refresh the request under
   inventory coordination and pass the approved acquisition revision to
   `stage_set`. Provide installer bytes by product, a private runtime import
   and the host's platform verifier. Only fully checked packages enter the
   installer cache. Entries survive cancellation or missing files. A retry
   verifies them again. Cache contents never grant permission to execute.
5. The host must still review placement. For a standalone MCP change,
   `plan` and `apply_cached_mcp` use the actual contracts in place, a separate
   placement approval and platform verification. For a runtime-only change,
   `review_runtime` refreshes the signed selection, confirms the game,
   current version and layout against the receipt and returns a normal game
   review. An absent release leads to Install. An existing release leads to
   Ensure. Review blockers and persist the approved [native checkpoint](ONE-WAY-IN.md)
   before applying. This path refuses to split a set containing installers.
   For a coordinated change use the product transaction below.

Run `cargo test --locked --lib products::tests` for the inert package,
cancellation, trust and recovery cases. The opt-in
`cargo test --locked --test native_wuwa signed_fresh_standalone -- --ignored`
uses the [detached signed fixture](ONE-WAY-IN.md#reproduction) to check a
three-product selection, missing installers, runtime staging, cache reuse,
deployment and preservation through removal. On Windows,
`cargo test --locked --test parity signed_zzz -- --ignored` starts with
a missing release, imports Backline's accepted catalog into an empty bin,
checks conflicting floors and damaged evidence and installs and removes
the signed Standalone fixture through Backline. The separate
`cargo test --locked --test parity signed_native -- --ignored` exercises
Stagehand's checkpoint, shared-user refusal, repair, aggregate removal review,
original restoration and borrowed settings for WuWa and ZZZ in one bin. No setup executable runs.

## Coordinated product changes

[The transaction API](../src/products/transaction.rs) uses the same updater
lock as acquisition. The first coordinated change upgrades the private bin
record to format 2. A format 1 reader refuses it. An old standalone MCP call
cannot change one member of a managed set. Never open an existing product
directory as a new bin or infer adoption from an executable name.
When upgrading an MCP server tracked by a format 1 bin, Stagehand verifies
and caches any uncached active bytes before replacement. The previous
server can then be restored offline if the signed catalog still permits it.

1. Supply a trusted `Platform` with an inventory lease covering the operation.
   Its inspection identifies the installation, revision of external consumers,
   current Timbre release, library stamps and remaining references. Refuse
   busy or unknown activity and unresolved setup. Include any relevant
   change in host evidence in the revision, excluding the version field
   reported separately. An absent installation still has a stable destination.
2. After `stage_set`, call `plan_set` with `SetAction::Activate` and the
   acquisition revision. Review the exact before and after products and
   target. Refresh observations and pass the placement revision to `apply_set`.
   Every selected version must agree on shared contracts. A library stamp
   newer than a reader blocks the change. The new products own any library
   migration. A runtime selection records the signed release manifest. Backline
   supplies the verified cache and per-game artifact mapping.
   A game still requires its own approved deployment. The same product
   release can serve different compatible game layouts.
3. Stagehand rechecks the signed bytes, platform trust, inventory and floor,
   writes the pending set, replaces the server and invokes the Timbre adapter
   last. The adapter receives the verified installer path and identity. It
   must control setup exit and independently identify the installed app.
   Starting a process proves nothing. Neither a filename nor a setup digest
   qualifies an installed deployment writer.
4. After an interruption inspect the pending revision, match it with the
   saved approval and use `recover_set`. Recovery never launches setup.
   A settled old app allows undo of the verified MCP swap. A settled new
   app and exact server allow commit. A busy installer, an unknown version,
   changed destination or foreign file keeps recovery pending. All consumers
   must honor the shared lock and pending state. There is no system-wide
   atomic rename across an external setup and a server.
5. `Rollback` requires the previous complete set, identical membership,
   cached packages, fresh signed eligibility and compatible library stamps.
   `Remove` is the final product phase only, after the host has finished game
   and integration cleanup and verified that no consumers remain. It retains
   backups and Backline's cache. An upgrade never invokes removal.

Run `cargo test --locked --lib products::transaction_tests` for install,
upgrade, offline rollback, preservation, refusal and lost replies during
upgrade, rollback and removal. The
adapter in these tests installs only an inert version marker. No system
installer is started.

## Standalone MCP placement

The first product with a placement transaction is the standalone Windows x86-64 MCP server. The current release format already identifies one machine installer for it, and Timbre places that file directly into bin. This avoids treating a Timbre setup executable as the installed app or guessing the runtime payload. Only use the library with inert fixtures in an isolated trusted directory. No CLI command writes products.

1. Create a fresh private bin with `mcp::Bin::create`. Reopen a Stagehand fixture with `Bin::open`. Both hold the updater lock until drop. The handle serializes writers and refuses reentry. Release it during downloads and user interaction.
2. Call `accept` with exact signed bytes, detached hex signature and trusted external floors. This saves an authenticated catalog and advances the local floor before selection. Keep the floor on refusal. On offline restart the catalog must still verify and be current. An empty bin with no cache cannot install offline.
3. For `plan`, supply all contracts of products staying in place, remaining consumers and trusted external observations. The caller must own that inventory. Plans bind the operation, canonical destination, physical directory, journal generation, release hashes, floor, contracts and consumers. The destination is fixed. Refresh the inputs and pass the approved revision to `apply`. A changed review needs new approval.
4. The caller supplies downloads and a trusted platform signature verifier. Stagehand checks length and SHA-256, stages beside the destination, calls the verifier, hashes again and recomputes the signed selection before recording the pending change. Moving the bin or damaging the cached catalog invalidates approval. The unit test verifier uses an ephemeral key and inert data. The normal library and CLI trust only the pinned public keys. Real Authenticode validation and platform prompts are not bundled.
5. The version 1 record is written before moving the old file aside. A failed operation may need `recover`. Reopen under lock. If the expected new bytes landed, finish the record. Otherwise restore the verified original when missing. Preserve conflicting occupants and evidence on uncertainty. A newer or malformed record blocks opening. Retrying recovery after completion is harmless.
6. Rollback uses the saved previous build only if still signed, available for this machine, contract compatible and not withdrawn in the current index. Removal refuses remaining consumers or changed bytes. It retires the active executable into a retained backup. Old backups, authenticated catalogs and the record stay for recovery. No recursive cleanup is performed.

Ordinary update selection uses the installed numeric versions as lower bounds while searching compatible combinations. If only an older MCP remains eligible, the ordinary update stops. An explicit rollback still checks the exact saved bytes against the current signed catalog. A development product declared by the host stays in place and constrains selection through its contracts. This policy concerns the products being updated, independent of how many other worktrees exist. It does not qualify a writer or authorize a withdrawn build for Play.

The tests also exercise contention between two Stagehand processes, copied and hard-linked records, and interrupted removal when another file has appeared at the destination. Recovery retains the journal and both files in that case.

The record tracks only transactions in this new bin. Discovery and adoption of pre-existing product installations remain separate work. This prototype assumes cooperative writers and a trusted parent and state directory. It does not defend against hostile concurrent path swaps, test power loss or claim durable directory flushes. Locks against existing product implementations, held executable replacement, real ACL denial, full disks, cleanup of orphaned staging files and cache eviction remain unverified.

## Integration sequence

- Agree on one product priority for incompatible newest combinations and automatic-update policy inputs. Compare frozen setup, CLI and Timbre requests. Require signed per-machine command majors and mandatory operations before host-dependent setup. Add generated public payload pins, sizes and archive member metadata from their owner.
- Share the catalog verifier below both consumers where practical. Runtime eligibility is checked after compatible selection. An incomplete newest candidate stops acquisition. A read-only Backline eligibility check would allow selection among complete candidates within the same catalog.
- Bundle the platform verifier and helper. Version request, reply and recovery formats together. Test newer-record refusal before replacing the installed helper. Integrate the platform adapter with a verified installation identity, process preflight, progress and an authoritative settled setup result. Validate older app removal and blocked or cancelled setup before retiring the legacy path.
- Prove directory ownership and Play handoff as described in [game parity](PARITY.md). Never activate a second game writer. Keep the current installer and uninstaller until all callers can switch together.
- `removal::review` checks all supplied game bindings, preserves shared users in the proposed actions and requires explicit Blender and client checks for full removal. The host must enumerate every installation, including unrelated directories that cannot be inferred from a single binding. A successful preflight grants no authority to remove files. Recheck all observations and recompute remaining actions after each binding change. Still needed are bundled Blender and client adapters, inventory discovery, ordered restoration and explicit remaining-file reports. Preserve nested libraries, archives, link targets, shared dependencies and recovery state. Silent mode must report failures. No upgrade invokes full uninstall. Exercise setup hook exit behavior with the application absent before switching it.
