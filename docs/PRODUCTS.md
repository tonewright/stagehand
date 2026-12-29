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
   Use `Runtime::fresh(game)`. For updates supply the
   recorded version under `installed`. Layout is verified from the signed
   selection and receipt. Omit the runtime target for a development runtime
   staying in place. Build an update of everything installed with
   `Request::whole`. It moves every product in place and pins nothing, as a
   pinned contract hides the release that moves it. `Request::preview` answers
   what an update would bring from the catalog alone, even during Play. To
   deploy the runtime a set already holds, ask for `Runtime::exact`.
   `Runtime::fresh` chooses the newest release that agrees.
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
   installed Timbre image, library stamps and remaining references. Refuse
   busy or unknown activity and unresolved setup. Include any relevant
   change in host evidence in the revision, excluding the image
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
3. Stagehand checks the package bytes against the signed catalog and repeats
   the host, inventory and floor checks. It records the pending set,
   replaces the server and invokes the Timbre adapter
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
   cached packages, fresh signed eligibility, compatible library stamps and
   platform proof of downgrade support. It reads the runtime cache only where
   the previous set holds another runtime. A set older than the library's
   stamps is refused, so an update that moves a library contract is final.
   `Remove` is the final product phase only, after the host has finished game
   and integration cleanup and verified that no consumers remain. It retains
   backups and Backline's cache. An upgrade never invokes removal.

## Windows package verification

Overtone authenticates Windows packages through the signed release catalog.
The packages themselves can be unsigned. `Platform::trusted` checks the
actual bytes against a unique eligible catalog entry for the requested
product and role, including length and SHA-256. A temporary filename is
never proof of identity. `Error::Untrusted` reports a failed host check
without assuming a particular signing method.

The format-1 catalog lists one Windows installer and a separate
`[[release.file]]` for the installed executable in the same Timbre release.
Each file has its own name, URL, byte length and SHA-256. The hashes must differ.

| File | `machine` | `installed_for` | `custody` |
| --- | --- | --- | --- |
| NSIS setup selected from the signed release | `windows-x86_64` | absent | absent |
| `timbre.exe` after extraction | absent | `windows-x86_64` | `v1/timbre` |

Both installer selectors count `machine` rows. Giving both files that key
would make both readers reject the installer. The app row supplies evidence
only. Never download it as a substitute for setup. Stagehand checks its
explicit platform, role, release, commit, contracts and exact bytes against
the current catalog. The host must independently verify the installed
image and exclude other writers. A setup-only index
such as sequence 68 allows acquisition but cannot authorize a Timbre writer,
adoption, installation or rollback.

Preserve `installed_for` when rewriting the catalog. Stagehand rejects
an image claim stripped by an older serializer even after re-signing.

The optional [two-reader fixture](../tests/fixtures/installer-parity.ps1)
uses the original Overtone reader from a disposable export, its Rust
toolchain and an offline cache with both dependency sets. Pass the
detached sequence-68 import. It signs inert rows with a fixture key and
checks the original import with both production key sets. It never writes
to the source export or runs any supplied executable.

```powershell
pwsh -NoProfile -File tests/fixtures/installer-parity.ps1 -Overtone $export -Import $signed
```

## MCP writer exclusion

Holding `bin/.lock` serializes a cooperating operation only until the process
exits. It cannot stop an older writer from replacing a server while the
journal is pending after a crash. Overtone checkouts use their own server
directly. Before any managed Timbre or MCP transaction and
on recovery, `Platform::check_mcp_writers` must establish that every
independent placement and refresh path is excluded or honors pending
Stagehand state across restart. Include that evidence in the inventory
revision. The default refuses. Keep uncoordinated legacy bins outside the
standalone placement API. No Stagehand check can force an old binary to
honor the journal.

## Windows host parity

The [setup handoff](../src/products/setup.rs) models per-user Windows
setup. It never starts a process. The host supplies
`Platform::qualify_timbre` for the precise operation, package
and selected destination. It must independently prove the expected installed
executable's path, version, length, SHA-256 and writer eligibility. A missing
proof blocks the operation. Stagehand reads the executable itself and
compares its bytes at review, apply and settlement. Previously recorded
Timbre sets lacking an installed identity cannot be opened as verified sets.
Preserve any old journals for separate recovery.

- **Existing app.** Inspect the actual installation. Call `stage_adoption`
  with its matching eligible package, even when a newer row is available.
  Review and apply `SetAction::AdoptTimbre`. This enrolls the existing
  app without setup, game writes or a server change. It cannot adopt an
  arbitrary MCP binary or infer a legacy bin's ownership.
- **Fresh setup.** The current external NSIS setup precedes onboarding.
  Enroll its independently verified result. An adapter supporting a reviewed
  `Fresh` task must provide equivalent controls. No update flags are supplied.
- **Update.** Verify that the running app is an updatable release and the
  destination is its own verified installation. Stagehand uses the unique
  signed machine row to copy the cached package into a private
  `installing-<pid>-<nanos>` directory under its original basename. The
  adapter receives that working directory and the raw command tail
  `/P /UPDATE /R /HERE /D=<installed executable parent>`. Keep the final
  argument unquoted even with spaces. The worker reopens the signed catalog,
  checks the approved stamp and holds the verified file through dispatch.
  NSIS can restart Timbre before the worker releases the product lock.
  Startup waits for that handoff and checks for pending work again.
  A lost reply requires settlement against the saved review. Never retry
  setup on the strength of a missing reply.
- **Rollback.** Require the saved installed identity and an explicit
  platform downgrade implementation. The ordinary update arguments are
  withheld. Recheck the cached setup and expected installed image against
  the current signed catalog.
- **Final app removal.** Require no remaining references and independently
  established full cleanup in the inventory. The adapter receives only
  `AppTask::RemoveApp`. It must refuse if it cannot remove just the app.
  Never recursively invoke the legacy everything hook against a managed bin.
  Overtone leaves the journal pending while NSIS removes the app. A temporary
  helper then verifies registration and executable absence before settlement.
  Recovery and removal can use saved evidence offline.

For comparison with the existing NSIS hook, [`Cleanup::from_timbre`](../src/removal.rs)
reads the inner cleanup exit and its fresh UTF-16LE CRLF report. A zero exit
with leftover lines is partial. An empty games-only report does not authorize
full retirement. Game or Blender activity (3 or 4) requires a new preflight.
Usage errors (2), a failed report after possible cleanup (5), malformed or
missing output and other failures all block automatic completion. Treat
leftover lines as display text. A host must verify the inventory again even
when the report is empty.

Run `cargo test --locked --lib products::transaction_tests` for the inert
Windows policy fixtures on either OS. The fixtures use a test key,
synthetic packages and byte markers.

Overtone `e6a6e9882` separately rehearsed real NSIS transactions on Windows
with Stagehand 0.1.0, unsigned packages, a test catalog key and an isolated
profile. The rehearsal covered adoption, MCP placement, stale catalog
refusal at dispatch, update, rollback, automatic WebView2 restart,
interrupted settlement and removal. Consent, downloads and client inventory
were fixtures. Interactive prompts, public downloads and live clients
remain unverified.

## Standalone MCP placement

The standalone transaction selects the `windows-x86_64` MCP row and places
`overtone-mcp.exe` directly in the private bin. There is no native Linux or
macOS server transaction. No CLI command writes products.

1. Create a fresh private bin with `mcp::Bin::create`. Reopen a Stagehand fixture with `Bin::open`. Both hold the updater lock until drop. The handle serializes writers and refuses reentry. Release it during downloads and user interaction.
2. Call `accept` with exact signed bytes, detached hex signature and trusted external floors. This saves an authenticated catalog and advances the local floor before selection. Keep the floor on refusal. On offline restart the catalog must still verify and be current. An empty bin with no cache cannot install offline.
3. For `plan`, supply all contracts of products staying in place, remaining consumers and trusted external observations. The caller must own that inventory. Plans bind the operation, canonical destination, physical directory, journal generation, release hashes, floor, contracts and consumers. The destination is fixed. Refresh the inputs and pass the approved revision to `apply`. A changed review needs new approval.
4. The caller supplies downloads and a package verifier. Stagehand checks
   length and SHA-256, stages beside the destination, calls the verifier,
   hashes again and recomputes the signed selection before recording the
   pending change. Moving the bin or damaging the cached catalog invalidates
   approval. The unit tests use an ephemeral key and inert data. Production
   catalog verification uses pinned public keys.
5. The version 1 record is written before moving the old file aside. A failed operation may need `recover`. Reopen under lock. If the expected new bytes landed, finish the record. Otherwise restore the verified original when missing. Preserve conflicting occupants and evidence on uncertainty. A newer or malformed record blocks opening. Retrying recovery after completion is harmless.
6. Rollback uses the saved previous build only if still signed, available for this machine, contract compatible and not withdrawn in the current index. Removal refuses remaining consumers or changed bytes. It retires the active executable into a retained backup. Old backups, authenticated catalogs and the record stay for recovery. No recursive cleanup is performed.

Ordinary update selection uses the installed numeric versions as lower bounds while searching compatible combinations. If only an older MCP remains eligible, the ordinary update stops. An explicit rollback still checks the exact saved bytes against the current signed catalog. A development product declared by the host stays in place and constrains selection through its contracts. This policy concerns the products being updated, independent of how many other worktrees exist. It does not qualify a writer or authorize a withdrawn build for Play.

The tests also exercise contention between two Stagehand processes, copied and hard-linked records, and interrupted removal when another file has appeared at the destination. Recovery retains the journal and both files in that case.

The record tracks only transactions in this new bin. Discovery and adoption of pre-existing MCP installations remain separate work. This prototype assumes cooperative writers and a trusted parent and state directory. It does not defend against hostile concurrent path swaps, test power loss or claim durable directory flushes. Locks against existing product implementations, held executable replacement, real ACL denial, full disks, cleanup of orphaned staging files and cache eviction remain unverified.

## Integration sequence

- Agree on one product priority for incompatible newest combinations and automatic-update policy inputs. Compare frozen setup, CLI and Timbre requests. Require signed per-machine command majors and mandatory operations before host-dependent setup. Add generated public payload pins, sizes and archive member metadata from their owner.
- Share the catalog verifier below both consumers where practical. Runtime eligibility is checked after compatible selection. An incomplete newest candidate stops acquisition. A read-only Backline eligibility check would allow selection among complete candidates within the same catalog.
- Version worker requests, replies and recovery records together. Test newer-record refusal before replacing an installed helper. Check that blocked or cancelled setup leaves a verifiable result.
- Prove directory ownership and Play handoff as described in [game parity](PARITY.md). Never activate a second game writer. Keep the current installer and uninstaller until all callers can switch together.
- `removal::review` checks supplied game bindings and preserves shared users.
  The host must enumerate all installations and verify Blender and client
  cleanup before final removal. Recheck the remaining actions after each
  binding change. Preserve nested libraries, archives, link targets, shared
  dependencies and recovery state. Report leftovers and failures even in
  silent mode. Never run full uninstall during an upgrade.
