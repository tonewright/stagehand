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

For ordinary signed runtime changes, call `products::Bin::resolve_set`,
supply missing bytes to `stage_set`, then use `review_runtime` to show
the deployment. Keep the requested game, observed release and layout from the
same fresh inventory. A separate `game::plan` request is required for a
layout migration, rollback or repair. Use `removal::review` across the full
inventory before retirement. Recheck all observations after user interaction.

Use [native](../src/native.rs) to save the approved checkpoint, apply through
Backline and reconcile an interrupted response. This requires an exclusive
Overtone binding with a complete preview. With Backline `41bd7bc`, WuWa
supplies that preview. ZZZ supports signed acquisition, review and direct
Backline fixture deployment, but its Standalone-only plans lack the two
file inventories. Stagehand refuses a checkpoint without them. The requested
Backline change is to expose the same inventories for ready Standalone-only
plans, keeping layout migration disabled for those games.

## Remaining integration work

- **Prelude** needs no product API. Keep runtime layouts, release trust,
  launcher-specific product policy and game IDs out of its generic process logic.
- **Backline** owns trusted game descriptions and shared Overtone deployment
  logic. It now exposes the verified catalog even after refusal. Keep paths,
  layouts and custody rules in trusted descriptions. Preserve existing
  receipt interpretation when adding support for another game.
- **Stagehand** has the library and fixture paths for discovery, review,
  signed set acquisition, MCP placement, removal preflight and the WuWa handoff. Its JSON game commands
  are read-only. Complete the [product transactions](PRODUCTS.md) and connect
  the approved library path to a product host. Treat full writer qualification
  as a transfer concern. Keep the existing protections for ownership changes.
- **Overtone** still chooses Proxy for ordinary WuWa deployment. Its host
  must use the shared path for setup, deploy, update, repair, Play and removal
  together. While it owns a directory, it remains the only writer there.
  Do not silently switch to a different owner or invoke a legacy deploy after
  a Backline refusal. ZZZ already uses the standalone runtime.

The layout choice and directory ownership are independent. Changing a product
default neither rewrites a receipt nor authorizes a live migration.
