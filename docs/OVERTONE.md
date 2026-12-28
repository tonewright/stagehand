# How Overtone uses the three libraries

Overtone supplies the user interface or CLI, chooses the game, owns runtime
settings and builds the runtime. Its normal install and update commands should
call Stagehand. They should never write game files behind Backline's back.

| Question | Responsibility |
| --- | --- |
| Where is the game, how can it start and is it still running? | Prelude consumes a caller-supplied game description and route. Other applications can use it without Overtone. |
| Which Overtone files belong beside this client? | Backline validates the target, plans the files, saves originals and commits, repairs, recovers or removes the deployment. |
| Which products and releases should change together? | Stagehand selects compatible signed products, coordinates setup and retirement, and asks Backline to handle the game part. |
| Which installation and action does the player want? | Overtone or Timbre presents the choices, collects consent and supplies platform prompts and downloads. |

## How much Stagehand knows about games

The shared transaction code takes a game identity and a verified binding.
It asks Backline whether the target supports Standalone. One product bin can serve multiple games. Each directory has
a separate receipt and recovery checkpoint.

The discovery adapter uses Backline's `discovery_hints()` to filter launcher
records, Steam folders and named children. The host supplies paths from
Prelude's HoYoPlay reader for the advertised ID. Prelude checks the recorded
root exactly and searches at most one level below manual folders. Both
paths use the same lease callback. Stagehand groups the resulting `GameFiles`
by physical client directory and rechecks the bindings before releasing the leases.

A Steam folder hint can reuse a matching manifest result, but only the
manifest supplies a route. Each route keeps its library, app ID and prefix
identity. A Prelude `LaunchTarget` selects the files and environment for one
launch. Backline owns the deployment target, registration and receipts.

## One normal path

1. **Find.** Use Stagehand discovery with Prelude. Keep the chosen physical
   installation, its library and its route distinct. Multiple launch routes
   can share a deployment.
2. **Install.** Select compatible products. For a fresh signed game-local install
   use `Operation::install(release)`. Stagehand chooses ONE-WAY-IN. Backline
   validates support and the signed payload. Show the plan and recheck the
   approved revision before applying it through the owner. Never guess a
   layout from a filename.
3. **Update.** Verify the Standalone receipt before Ensure. Stop on unsupported
   prior state. Never change layout or start a legacy writer.
4. **Play.** Reuse the current deployment when it is ready. Backline holds
   the installation during launch and observation. Prelude can start the
   selected route or track a client started by an external launcher. With
   manual Kuro launch the player presses Play once. The wrapper exiting
   proves nothing about the client. An unresolved start stays held.
5. **Remove.** Detach the retiring product first. Preserve the deployment
   while any binding or user still needs it. The final removal goes through
   the directory owner and preserves borrowed files and restores originals.
   Stagehand removes product files last. Keep libraries and archives.

## Calls for the product host

For signed product changes, call `products::Bin::resolve_set`, supply missing
bytes to `stage_set`, then review and apply the product set. Reconcile any
pending product change before touching a game. Resolve again for the runtime
alone against each receipt and pass that fresh revision to `review_runtime`.
The original acquisition revision expires when the product set changes.
Use `Runtime { game }` and `Operation::install(release)`. Omit layout
from both requests. Verify `Review::supports_standalone`, the observed
release and the returned layout against the same fresh inventory.
Regenerate approvals after the API change. Request a separate `game::plan` for repair.
Use `removal::review` across the full inventory before retirement. Recheck all observations after user interaction.

Use [native](../src/native.rs) to save the approved checkpoint, apply through
Backline and reconcile an interrupted response. This requires an exclusive
Overtone binding with a complete preview. Keep both inventories and follow the
[review and recovery rules](ONE-WAY-IN.md#review-and-apply).

## Shared native bindings

The launcher and Timbre use [`native::Bindings`](../src/native/provider.rs)
in the same OS user account. Changing worktrees or `OVERTONE_HOME` leaves
the binding ID unchanged. Backline remains the only game file writer.

```rust
// First registration, with the selected GameLocal target.
let review = Bindings::open_user()?.review_registration(&target)?;
// Obtain host approval and refresh the consumer inventory.
let binding = Bindings::open_user()?.register(target, &review.revision)?;
let id = binding.id().to_owned();

// In either host, including after a restart.
let binding = Bindings::open_user()?.open_binding(&id)?;
let plan = game::plan(&Deployment::open_user()?, binding.selection(), operation)?;
```

Registration requires an unclaimed physical directory and empty runtime
slots. It grants no deployment approval. Each `Bindings` value holds the
short shared registration lock. Drop it before UI, network access, host
callbacks or Play. Under the host's product reference lock, refresh
`bindings()?` to enumerate verified native registrations in ID order.
The host must still account for every consumer of the Overtone provider
and recheck approvals before writes. An idle verified registration alone
does not establish the health of its files. Review the intended operation.

If any entry fails verification, stop instead of treating the inventory
as empty. Discovery, raw Backline registrations, earlier host records and
third-party managers (even one named `overtone`) cannot grant native access.
The registry coordinates cooperating callers in one user account.

### Status during Play

For passive inspection, Overtone reads the registration and status for
one exact native target together. Stagehand verifies the private provider
record, sole binding, physical directory and guest mapping.

```rust
let snapshot = Snapshot::capture();
let (registered, status) =
    Bindings::open_user()?.registration_status(&target, &snapshot)?;
```

Match the registration ID to `status.id`, the target and physical
directory to the selected installation, and the committed layout and
origin to the selected runtime. A caller that only needs the receipt
and activity can use `Bindings::open_user()?.status(&target)?`.

Both reads work during a hold or another game's pending deployment.
A pending journal on the requested target requires recovery. Treat an
error as unverified. Never infer vacancy or register a replacement.

Keep the registration, generation and runtime origin from the idle review.
After reserving Play and before consuming the token, compare the complete
target, ID, `directory_identity`, view and ordered binding IDs with
`registered`. Compare the reviewed generation and exact runtime origin
with `status.generation` and `status.origin()`. Stop on any mismatch.
Cancel only a reservation known to be unused.

Activity can reflect another binding for the same game. Status does not
inspect the installed bytes, observe a session, release a hold or grant
a lease. Even if the client is missing and status fails, use the saved
binding ID and session for `observe_with_snapshot`. An `Unknown` result
leaves the hold in place. Never repeat dispatch to resolve uncertainty.
Use `open_binding` and an idle review before any deployment or new Play.

### Recover with the current inventory

Under the host reference lock, use the saved binding ID and checkpoint.

```rust
let (bindings, outcome) =
    Bindings::open_user()?.bindings_for_recovery(&id, &checkpoint)?;
```

The result includes the selected binding and every current native peer in
ID order. Only the exact checkpoint can account for an interrupted write.
All peers must pass ordinary idle verification. Stop on an unresolved
registration, another pending deployment, a held peer or invalid evidence.
The call performs no recovery writes.

Before applying a deployment, Overtone saves the binding ID, checkpoint
and a digest of the approved bindings and users, consumer inventory,
product state, catalog stamp and contract context. Recompute the digest
from the fresh set before clearing a lost reply or offering recovery.
Repeat the check after recovery consent. A changed library can invalidate
approval even when every binding ID matches. Preserve the pending record
on any mismatch. Older deployment records containing only peer IDs lack
this proof and stay blocked. Registration recovery uses its own approval
below.

For an interrupted **registration**, the selected binding may not exist
yet. Review with `review_registration_recovery(&target)`. After consent,
reacquire the host reference lock and use the same registry for these steps.

```rust
let registry = Bindings::open_user()?;
let peers = registry.registration_peers(&review)?;
// Compare the complete current peer set, target, physical identity and
// consumer inventory with the saved approval. Stop on any difference.
let binding = registry.recover_registration(&target, &review.revision)?;
drop(registry); // Final readback opens the registry again.
```

Keep the registry open across the comparison and recovery. The returned
peer list alone cannot prevent another caller from changing the set.
Release the registry before reopening it for final verification, while
still holding the host reference lock.

The peer list excludes only the exact interrupted registration. This also
handles a crash after the provider record was written but before its pending
marker was cleared. A second pending registration blocks this inventory.
If publication already finished, use ordinary `bindings()` and reconcile
the host's outstanding approval. Never replay registration.

| Interruption | Resume from saved evidence |
| --- | --- |
| Registration | Inspect `pending_registrations()`, review with `review_registration_recovery(&target)` and pass its fresh revision to `recover_registration`. An untouched reservation returns `None`. A saved exact, unused ID can finish publication. A completed registration is visible via `bindings()`. |
| Lost registration reply | Stagehand saves Backline's reserved ID before commit. Recovery verifies that exact binding or clears the unused reservation after a fresh vacancy check. A different ID or a legacy checkpoint missing its ID with a binding present means `RegistrationUncertain`. Preserve the evidence. Never adopt by path or replay registration. |
| Deployment or lost apply reply | Reopen with `open_for_recovery(&id, &checkpoint)` and handle the reconciled outcome. For pending work review recovery on the original binding. Never replay apply. |
| Play | Resume observation with the saved Backline binding ID and session. A held game excludes ordinary idle review. |

## Development evidence

**Trusted native hosts only.** The local Windows launcher and Timbre
default to signed releases. They share one selection per game in the
same user account, even across worktrees and settings homes. Stagehand's
public CLI and third-party manager API stay signed-only.
`Installed::Development` constrains product compatibility and grants no
runtime authority.

Overtone owns the selection and enrollment. Its local tool records the
checkout instance, private directory identity, builder and public key
outside the producer's output. Retire the enrollment explicitly before
pool reuse. A reused path needs a new enrollment.

Choosing a build or selecting signed updates the preference only. Use
Deploy in either app to review and commit the change. Play refuses a
selection that differs from the receipt. Repair requires the exact
installed build. Both use the same provider binding and Backline store.

### Check a build

1. Under the product reference lock and producer inventory lock, look up
   the independently selected checkout instance, game and profile. Require
   one active enrollment and its builder and public key. Read the protected
   current ID and only its immutable object. Never obtain trust from a
   request, output directory or manifest.
2. Use Backline's `DevelopmentBuild::verify` with the exact manifest bytes
   and raw detached signature. Preserve the producer's compact JSON field
   order. Comparing a parsed value or signing a reserialized copy loses this
   guarantee. Overtone supports `fast`, `measure` and `release`. A local
   `release` profile still represents a development build.
3. Match the ID, game, profile, source and generation to the approved
   inputs. The source digest covers the exact bytes of `provenance.json`.
   Pass those bytes directly to Backline and verify both payloads by role.
   The producer and host must check that the snapshot covers the reviewed
   checkout, local edits, dependencies, toolchain and build arguments.
   Record additional material inputs in the provenance document. Keep
   the v1 manifest unchanged. A source digest cannot establish trust in
   an external compiler or cache.
4. Supply a runtime-only `products::Request` with priority `[Product::Runtime]`,
   `runtime: Some(Runtime { game })`, current consumer pins and trusted
   floors. Leave `installed` empty. The product bin checks compatibility
   without importing a catalog or changing either store.

```rust
use stagehand::backline::{DevelopmentBuild, DevelopmentRole};

let build = DevelopmentBuild::verify(&trust, manifest, signature)?;
build.verify_provenance(provenance)?;
build.verify_output(DevelopmentRole::Runtime, runtime)?;
build.verify_output(DevelopmentRole::Schema, schema)?;
bin.check_development(&request, &store, &build, &authority)?;
```

[Bin::check_development](../src/products/development.rs) calls
`build.recheck` against a host implementation of `DevelopmentAuthority`.
Its lookup reads the current enrollment and pointer afresh under the
existing locks. Reject missing or ambiguous evidence. Never echo the
requested ID, acquire another lock or call Backline in the callback.
The inventory lock must interoperate with the producer's exclusive creation
of `inventory.lock`. Stop on an existing lock. Retire the enrollment before
reusing a pooled checkout, even at the same path.

### Select, repair and play

1. Attach the fresh host reader with `build.authorize(reader.clone())?`.
   Use the returned build for one operation. Drop it, its scoped
   `Deployment` and every scoped `Installation` before releasing either
   lock. Repeat the evidence checks under fresh locks after consent or
   restart and separately for Play review, reservation and consumption.
   Only the producer publishes a new current ID. A successful evidence
   check alone grants no permission.
2. Stage through `store.source(game).stage_development(&authorized, object)`
   using the enrolled object directory. The pinned compiler must already
   be cached or supplied from a verified source. Never copy a producer file
   into the game. Check that the returned ID matches the approval.
3. Reopen the provider binding, release the registry lock and call
   `Bin::review_runtime_change` with `RuntimeChange::SelectDevelopment(&authorized)`.
   An explicit switch is required even if two builds have identical bytes.
   For repair use `RepairDevelopment` with the exact installed ID.
   Save `native::checkpoint` and host approval privately. Recheck all
   inputs and call `Bin::apply_runtime_change` once. The bin binds the
   request, product state and build to the deployment review.
4. For Play require a ready, unchanged repair review of the approved ID.
   Reopen the installation on `store.with_development(&authorized)`.
   Use `prepare_development(authorized.id())` and `begin_launch` for direct
   Play. For Windows WuWa manual Play use `review_development_play`, match
   its deployment revision to Repair, then `prepare_development_play` and
   `begin_external_play` with fresh options. Keep the same route, graphics,
   tier and consent checks as signed Play. Refresh authority before reserve
   and consumption. Never retry a lost dispatch or fall back to another route.
   Persist the binding and session before continuing. Observation and
   reconciliation use the ordinary store.

### Recovery and signed return

Under the host reference lock, use [the full recovery inventory](#recover-with-the-current-inventory)
on the ordinary user store. No checkout or producer is needed.
While a journal is pending, Backline's `Installation::inspect` can show
partial files. Status still describes the prior committed runtime. New
guarded reviews must wait. For `Outcome::RecoveryRequired`, review the
interruption and call `native::recover` with the original checkpoint.
It rechecks the journal, undoes only the matching revision and verifies
the prior state under a fresh guard. Never replay the original apply.

Once settled, review removal or signed return separately. For signed return,
resolve and stage an eligible signed runtime using `resolve_set` and
`stage_set` on the same store. Refresh the acquisition after any signed
product activation. Reopen the original provider binding and drop the
short registry lock. Pass `RuntimeChange::ReturnToSigned { acquisition:
&plan.revision }` to `Bin::review_runtime_change`. Obtain fresh approval,
save `native::checkpoint` with the host evidence and revalidate through
`Bin::apply_runtime_change`. Ordinary Ensure cannot silently switch origins.

When reconciling a lost reply, Stagehand compares
both runtime origins against the pending journal. Only legacy signed work
may lack the pair and still requires the exact status, target, physical
directory and revision. If either side is a development build, preserve
the journal and stop on missing or mismatched origins.

Use the reviewed plan's `changed` flag. An identity change can write no
files and still commit. Verify generation advanced exactly once, the last
revision matches, and the guarded origin, files and ownership match the
checkpoint. Recovery, final removal and saved session observation do not
need the producer.

### Portable test

Run `cargo test --locked --offline --test parity read_only_producer_exchange`.
The [consumer fixture](../tests/fixtures/development.rs) uses
`stagehand::backline::DEVELOPMENT_VECTORS` from the test dependency alone.
The outer JSON transports exact producer manifest strings, raw signatures
encoded as hex, provenance and output bytes. It seeds a separate simulated
enrollment for each game and checks two generations, changed pins,
revocation and refusal before writes. No signing key, sibling checkout,
signed import or game launch is needed.

With the [detached signed fixture](ONE-WAY-IN.md#reproduction), run
`cargo test --locked --offline --test parity authorized_build_play_and_signed_return -- --ignored`.
This exercises both games using inert outputs and simulated enrollment.
It binds Play without starting a client, interrupts a signed return and
recovers through the ordinary store after revocation.

### Coordinated dependency update

The Stagehand 0.1.0 candidate pins Backline v0.2.0
(`810096cbb9878c1979416a9f7e4bfd178ac04c03`) and keeps Prelude v0.1.0
(`418ceeac7d545e23ff9c85df0093d6e5827342af`). Rebuild the launcher,
Timbre and every other writer using the shared store together. Rerun both
native consumer fixtures before enabling format 3 development receipts.
The host results below cover the earlier revision.

Use the existing per-user store. Preserve signed floors, saved registration
IDs and pending checkpoints. A game-local development receipt has an origin
and no signed version. Check `status.origin()` before deciding a slot is
vacant. Only trusted native hosts can select development or explicitly
return to signed. Refresh live authority for development work. Recovery
of a matching journal and reviewed signed return can proceed without the
producer.

### Joint Windows fixture baseline

Overtone reported passing host and linked application tests on these
local revisions. Both callers use the same Stagehand and Backline versions.

| Repository | Tested commit |
| --- | --- |
| Overtone | `997b91d72492e333b90de4db58f7e09bd6a21222` |
| Stagehand | `40ecb5acb6837c5d023345bc75617ea1fffa50d9` |
| Backline | `3bbb14402ca561dc62e5385c967e127164662345` |
| Prelude | `418ceeac7d545e23ff9c85df0093d6e5827342af` |

Stagehand independently replayed the linked signed and development
adapter tests for both games. A separate disposable test skipped the
initial signed deployment and checked a vacant registration and empty
runtime slot before selecting development. Both games installed directly
from the selected build. The desktop adapter reopened the bindings in
another settings home, returned to signed and removed the runtimes.

All four read-only exchanges passed, one per caller and game. The eight
lifecycle cases used both the portable generations and retained `fast`
worktree outputs. They exercised selection, repair, revocation during a
Play reservation and session recovery. Only the two positive controls
reached legacy paths.

With a signed ZZZ Play reservation, the application fixture could
inspect both games. Both refused Play preparation, Sync, Repair and
Remove. The hold revision stayed unchanged. The native caller fixtures
also checked these refusals on each game after returning to signed
without the producer.

Both callers rejected a stale view, binding list or generation during a
manual Play hold. Hiding the fixture client after dispatch prevented
registration verification. Observation with the saved binding and
session returned `Unknown` and preserved the exact hold revision.

After a lost ZZZ apply reply, changing the library stamp blocked
reconciliation and preserved the pending record. WuWa status remained
readable while new Play requests were blocked. Restoring the original
stamp state allowed reconciliation without repeating the deployment.

Each lifecycle restarted the host twice with the producer home and
enrollment unavailable. All 16 child processes passed.

- **Signed return.** Selecting a signed release left the development
  ID, generation and DLL unchanged. The host refused Inspect, Play
  preparation, Sync and Repair until it reviewed and applied the return
  to `26.1224.0`.
- **Last removal.** With no selection file, the launcher CLI or Timbre
  adapter removed the runtime through the ordinary store. The host
  reconciled a lost reply and the library survived.

To reproduce the host trial, follow “Development evidence and lifecycle”
in Overtone's `runtime/overtone/src/app/overtone-launch/shared/README.md`.
Use the detached import, the original checkout instances and disposable
copies of reviewed public evidence. Create independent fixture enrollments.
Never use an active producer home or private key.

```powershell
pwsh -NoProfile -File $trial -Stagehand $checkout -Import $signed -TrapLegacy -ProducerFixtures $fixture
pwsh -NoProfile -File $trial -Stagehand $checkout -Import $signed -BuildApps -ProducerFixtures $fixture
```

The second command requires Overtone's cached frontend and build inputs.
It exercises the linked launcher and desktop adapters in separate test
processes. The development cases use disposable owner-only enrollment.
WuWa uses simulated Kuro evidence. ZZZ saves the dispatch and stops before
starting the client. Neither command starts an application or game.
Production trust, automatic retirement on pool reuse, independent Kuro
update detection and gameplay remain unverified.

## Direct switch for both games

Remove legacy WuWa and ZZZ placement in the same supported build that
routes every deployment through Stagehand and one Backline
`Deployment::open_user()` store. Cover startup, setup, Play preparation,
update, repair, removal, CLI, helpers, background jobs and recovery.
Remove game writer qualification, handoff, delegation and layout migration
from these callers. No old binary scan is required. Concurrent old versions
writing the same directory are unsupported. Pause on competing work, drift
or unresolved [prior state](ONE-WAY-IN.md#unsupported-state).

1. For fresh signed installs use `Runtime::fresh` and `Operation::install`.
   An [enrolled build](#development-evidence) requires a separate explicit
   selection. Both require Standalone and an empty runtime slot.
   Report the blocked step for an unowned `d3d12.dll`, including `external_activation` for a
   hash match and `foreign_occupant` for other bytes. Report incompatible DXGI and startup files too. Leave the files alone.
   Never adopt, delete or run legacy cleanup. A later clean slot needs a
   fresh review.
2. Keep the receipt layout on Ensure. Check references, physical identity,
   inventory, idle state and pending work again after consent. Save the
   checkpoint before applying. On refusal stop. On a lost reply reconcile
   the saved checkpoint through the same owner. Recover a pending journal
   only after review. Never invoke legacy placement as a fallback.
3. Preserve borrowed files and restore originals on last removal. Keep
   legacy placement disabled after removal.

The [signed fixture](../tests/fixtures/shared.rs) covers unowned runtimes,
interruption and independent writes invalidating removal. Backline guards
coordinate cooperating writers. The supported host must test every entry
point with legacy placement trapped, including refusals and lost replies.
Overtone `4a0f3b79b` still has legacy callers. Its isolated host's custody
refusal after registration does not demonstrate their retirement. Check
these paths in the supported build before declaring the switch complete.

| Caller at that revision | Legacy path to retire for both games |
| --- | --- |
| `overtone-launch/src/lib.rs`, `src/main.rs`, `tools/overtone/runtime.ts` | `State::launch` redeploys via `State::deploy` and `deploy::install`. CLI removal calls `deploy::remove`. Build and Play tools invoke the CLI. |
| `overtone-elevated/src/lib.rs` | The helper reaches `deploy::place_verified`. A refusal must stop before dispatching a helper. |
| `timbre-adapters/src/overtone/runtime.rs`, `timbre-uninstall/src/lib.rs` | The desktop and uninstall paths still reach direct install or removal. Include them when checking shared callers. |

## Manual Kuro Play for an existing binding

The steps below cover signed Standalone on a single Backline-owned
Windows WuWa GameLocal binding with one product owner. For an enrolled
build use the [development Play calls](#select-repair-and-play) with
the same route and consent checks. Never fall back to another route.

1. Check `target.supports_external_play()` for availability. Hold the
   authoritative reference lease and verify registration, absence of competing work,
   launcher path, identity and hash, installation, user, route, tools,
   pending updates and current options.
   The host owns Kuro update evidence. An unchanged launcher configuration
   cannot establish that downloads are idle. Block known pending updates.
   If the state is unknown, refuse any flow requiring independent proof.
   A host allowing a manual check must label the uncertainty, obtain
   explicit confirmation for this attempt and recheck the route after
   consent and while reserved.
   Review `Operation::Repair` through Stagehand. Require a valid
   `native::checkpoint` and an unchanged deployment. An `Ensure` preview
   has a different purpose and cannot supply this revision. Never apply
   a repair as part of Play.
2. Drop Backline read guards. Call `Installation::review_external_play`
   with all graphics options and exactly one verified tier. Match its
   `preflight` to the fresh route, release and generation to the receipt,
   and `deployment_revision` to the Backline repair preview's revision.
   Bind the entire result and host evidence to one-use consent. For
   `ImplicitUnconfirmed`, get explicit consent to an unknown renderer.
   Even a DX12 request cannot establish the active renderer.
3. Recheck consent and observations, release read guards and call
   `prepare_external_play`. Refresh host evidence while reserved without
   nesting another Backline review. Cancel a known unused reservation on
   a host change. Pass fresh options to `begin_external_play` once.
4. Save the binding ID and `dispatch.session` privately. Start polling
   `observe_with_snapshot` before inviting one manual Play. On restart,
   reopen that binding and resume the same session. Running may only be
   the wrapper. Normal clearance requires client evidence followed by a
   clean idle scan. An empty first poll, wrapper exit or timeout leaves
   the hold unresolved. On a poll error or lost reply enter recovery.
   Never dispatch again. Reconcile only the exact reviewed hold revision
   after confirming idle and stopping all outstanding starts.

The [Windows signed fixture](../tests/native_wuwa.rs) exercises changed
options, token reuse, resuming observation in another process, and refusal
of a wrong session or reconciliation revision with no client. Run
`cargo test --locked --test native_wuwa signed_manual_play -- --ignored`
with the [detached import](ONE-WAY-IN.md#reproduction). It starts no game
or launcher.

## Joint Overtone and Timbre cutover

The broader joint product switch remains deferred pending parity and
approval. The direct game deployment decision above applies independently.
The isolated runtime trial covers neither Timbre setup nor full uninstall.

First exercise the [product transaction](PRODUCTS.md) with a host that can
prove the selected destination, idle state, executable trust and installed
result after setup. Run the same inventory and signed index through both
callers. Compare selections, declined updates, failed staging and recovery
after a lost answer. Keep signed release builds and development builds
distinct. An installer digest does not identify an installed writer.

The following candidates for a future joint switch use the Overtone
`c0ac74aca` tree.

| Existing code | Move to Stagehand when both callers pass | Keep with the host |
| --- | --- | --- |
| `overtone-release` index, kept catalog and placement | Shared runtime selection, floor reconciliation, updater lock, cache, swap and recovery | Release authoring, publishing, changes and writer evidence still used by other clients |
| `timbre-release` brought, staging and server | Package verification, coordinated placement, rollback and lost-reply reconciliation | Download transport, progress display, consent, news and platform-specific setup |
| Overtone deploy and repair entry points | Reviewed registration, game changes through Backline | Runtime settings and game configuration, library migration and writer protections |

Windows `timbre-release/src/install/windows.rs` currently starts a setup
process. A successful spawn cannot clear a pending product transaction.
Keep the current update and uninstall hooks until the platform adapter can
report settled state after restart. Never start the old writer after a
shared operation fails. Remove an old path only after checking its last
caller, including background updates, CLI, setup and recovery. Trace
Overtone's Play redeploy, runtime tools, guarded placement, and sounding. Trace Timbre's Play and settings commands, startup and hourly
checks, payload fetches, AI app server refresh and uninstall. Keep the
separate [MCP writer checks](PRODUCTS.md#mcp-writer-exclusion).

## Remaining integration work

- **Prelude** needs no product API. Keep runtime layouts, release trust,
  launcher-specific product policy and game IDs out of its generic process logic.
- **Backline** owns trusted game descriptions and shared Overtone deployment
  logic. It now exposes the verified catalog even after refusal. Keep paths,
  layouts and placement rules in trusted descriptions.
- **Stagehand** provides game discovery, approvals, reconciliation and
  [product transactions](PRODUCTS.md). The no-argument helper remains read-only.
  [Integration mode](INTEGRATION.md) manages fresh, exclusive registrations.
  It cannot take over a product host's binding.
- **Overtone** must switch all game callers together, prove refusal and
  recovery without fallback and verify the selected runtime in gameplay.
  The isolated host trial alone cannot establish shipping readiness.
