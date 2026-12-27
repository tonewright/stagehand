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
It knows the product's fresh install default and asks Backline which layouts
and custody locks apply. One product bin can serve multiple games. Each
directory still has a separate owner, receipt and recovery checkpoint.

The discovery adapter uses Backline's `discovery_hints()` to filter launcher
records, Steam folders and named children. The host supplies paths from
Prelude's HoYoPlay reader for the advertised ID. Stagehand controls source
order and rechecks the chosen installation.
Keep the existing WuWa ownership protocol and Kuro graphics trial in the WuWa
adapter. Neither should change the installer for another game. Prelude takes
descriptions supplied by its caller. Backline's trusted game descriptions
define allowed deployment destinations and capabilities.

## One normal path

1. **Find.** Use Stagehand discovery with Prelude. Keep the chosen physical
   installation, its library and its route distinct. Multiple launch routes
   can share a deployment.
2. **Install.** Select compatible products. For a fresh game-local install
   use `Operation::install(release)`. Stagehand chooses ONE-WAY-IN. Backline
   validates support and the signed payload. Show the plan and recheck the
   approved revision before applying it through the owner. Never guess a
   layout from a filename.
3. **Update.** Preserve the layout on the receipt. An older Proxy deployment
   can move to Standalone through a reviewed migration that saves its Proxy
   rollback. A fresh Standalone install has no historical Proxy to restore.
   A change of directory owner requires the [one-time handoff](HANDOFF.md)
   before the new owner may write. A routine update never performs that handoff.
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
Keep the requested game, observed release and layout from the
same fresh inventory. A separate `game::plan` request is required for a
layout migration, rollback or repair. Use `removal::review` across the full
inventory before retirement. Recheck all observations after user interaction.

Use [native](../src/native.rs) to save the approved checkpoint, apply through
Backline and reconcile an interrupted response. This requires an exclusive
Overtone binding with a complete preview. Backline `2783c42` supplies both
inventories for ready explicit WuWa and ZZZ deployments. Existing layout-less
operations without a complete preview stay blocked. Check `uses_overtone_custody()`
before planning under a read guard. Only the WuWa adapter handles the ownership
exchange. There is no Proxy migration or layout rollback for ZZZ.

## ZZZ writer exclusion

**Switch ZZZ directly in one supported build.** Remove legacy ZZZ placement
in the same change that routes every deployment through Stagehand and one
Backline `Deployment::open_user()` store. Cover startup, setup, Play
preparation, update, repair, removal, CLI, helpers, background jobs and
recovery. Keep WuWa custody and transfer separate. ZZZ needs no new custody
protocol or scan for old binaries. Concurrent old versions writing the same
directory are unsupported. Pause on known competing work or drift.

1. For a fresh binding use `Runtime::fresh` and `Operation::install`.
   Require signed Standalone and an empty runtime slot. Report the blocked
   step for an unowned `d3d12.dll`, including `external_activation` for a
   hash match and `foreign_occupant` for other bytes. Leave the file alone.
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

| Caller at that revision | Legacy path to retire for ZZZ |
| --- | --- |
| `overtone-launch/src/lib.rs`, `src/main.rs`, `tools/overtone/runtime.ts` | `State::launch` redeploys via `State::deploy` and `deploy::install`. CLI removal calls `deploy::remove`. Build and Play tools invoke the CLI. |
| `overtone-elevated/src/lib.rs` | The helper reaches `deploy::place_verified`. A refusal must stop before dispatching a helper. |
| `timbre-adapters/src/overtone/runtime.rs`, `timbre-uninstall/src/lib.rs` | The desktop and uninstall paths still reach direct install or removal. Include them when checking shared callers. |

## Manual Kuro Play for an existing binding

Use the `stagehand::backline` re-export. Choose the route from the receipt
before asking for consent. A migrated binding with a saved Proxy rollback
requires the [migration trial](HANDOFF.md). Stop if the rollback cannot be
verified. Never fall back to another route. For one Backline-owned Windows
WuWa GameLocal binding with a single product owner, explicit signed Standalone
and no saved Proxy history, use the following flow without a transfer session.

1. Check `target.supports_external_current()` for availability. Hold the
   authoritative reference lease and verify registration, writer exclusion,
   launcher path, identity and hash, installation, user, route, tools,
   pending updates and current options.
   Review `Operation::Repair` through Stagehand. Require a valid
   `native::checkpoint` and an unchanged deployment. An `Ensure` preview
   has a different purpose and cannot supply this revision. Never apply
   a repair as part of Play.
2. Drop Backline read guards. Call `Installation::review_external_current`
   with all graphics options and exactly one verified tier. Match its
   `preflight` to the fresh route, release and generation to the receipt,
   and `deployment_revision` to the Backline repair preview's revision.
   Bind the entire result and host evidence to one-use consent. For
   `ImplicitUnconfirmed`, get explicit consent to an unknown renderer.
   Even a DX12 request cannot establish the active renderer.
3. Recheck consent and observations, release read guards and call
   `prepare_external_current`. Refresh host evidence while reserved without
   nesting another Backline review. Cancel a known unused reservation on
   a host change. Pass fresh options to `begin_external_current` once.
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
approval. The ZZZ deployment decision above applies independently.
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
| Overtone deploy and repair entry points | Reviewed registration, game changes through Backline and explicit owner transfer | Runtime settings and game configuration, library migration and writer protections |

Windows `timbre-release/src/install/windows.rs` currently starts a setup
process. A successful spawn cannot clear a pending product transaction.
Keep the current update and uninstall hooks until the platform adapter can
report settled state after restart. Never start the old writer after a
shared operation fails. Remove an old path only after checking its last
caller, including background updates, CLI, setup and recovery. Trace
Overtone's Play redeploy, runtime tools, guarded placement, sounding and
handoff. Trace Timbre's Play and settings commands, startup and hourly
checks, payload fetches, AI app server refresh and uninstall. Keep the
separate [MCP writer checks](PRODUCTS.md#mcp-writer-exclusion).

## Remaining integration work

- **Prelude** needs no product API. Keep runtime layouts, release trust,
  launcher-specific product policy and game IDs out of its generic process logic.
- **Backline** owns trusted game descriptions and shared Overtone deployment
  logic. It now exposes the verified catalog even after refusal. Keep paths,
  layouts and custody rules in trusted descriptions. Preserve existing
  receipt interpretation when adding support for another game.
- **Stagehand** has the library and fixture paths for discovery, review,
  [product transactions](PRODUCTS.md), removal preflight and the WuWa handoff.
  Its JSON game commands are read-only. Connect the approved library path to
  both product hosts and verify setup completion. Treat full writer qualification
  as a transfer concern. Keep the existing protections for ownership changes.
- **Overtone** still chooses Proxy for ordinary WuWa deployment. Its host
  must use the shared path for setup, deploy, update, repair, Play and removal
  together. While it owns a directory, it remains the only writer there.
  Do not silently switch to a different owner or invoke a legacy deploy after
  a Backline refusal. ZZZ already uses the standalone runtime.

The layout choice and directory ownership are independent. Changing a product
default neither rewrites a receipt nor authorizes a live migration.
