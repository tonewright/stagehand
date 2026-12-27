# Why earlier WuWa releases shipped five files

The [current deployment](ONE-WAY-IN.md) uses Standalone only.

Evidence review for the [Kuro investigation](KURO.md). No change to deployment
policy. References below are relative to the Overtone repository. The signed
26.1224.0 catalog row names commit `e111eaf80`. I checked that tree and
the later checkout at `5f98154e4`, plus Backline `5b8a93d`. The two
Overtone revisions agree on WuWa's module selection.

## What broke before the startup file existed

| Date in 2026 | Evidence | What it establishes |
| --- | --- | --- |
| Nov 14–16 | Bugs 131 and 142, finding 825 | WuWa's graphics factory could come from Windows while Overtone handled device creation. A player saw crashes at first presentation or no mods. The first fix for 142 declined to draw in that situation. Bug 131 had a similar crash signature, so the signature alone cannot establish the cause. |
| Nov 16 | Findings 816 and 829 | In a separate case both graphics modules were present yet neither handled the game's calls. A Kuro launch restored drawing for that player, for unknown reasons. Finding 829 corrected 813 on who loads one of the alternative startup files. |
| Nov 17 | `docs/FIRST-DXGI.md`, commit `db1d2d83a`, finding 833 | WuWa itself requests `version.dll` early. Overtone used that opportunity to bring its graphics pair in together, without requiring the installer to start the game. Both Kuro and the game wrapper drew mods. Another deployment had replaced the Kuro run's DXGI build, so this was stronger evidence for startup order than for release consistency. |
| Nov 17–20 | Findings 834 and 846 | OptiScaler already occupied the startup filename in successful runs. A separate player's Windows Animations extension could still change graphics initialization earlier. Five runs with the extension failed to draw and the run without it drew 16 mods. The startup file improves reliability but cannot guarantee the result. |

This explains why the installer permits a missing or occupied startup slot
while still supplying its own file on a clean WuWa install. The fallback
has a different startup order. Installer success alone cannot establish
which graphics path drew a frame.

## File responsibilities and dependencies

| Deployed file | Role in the current WuWa build | Consequence of omission |
| --- | --- | --- |
| `version.dll` | Overtone's optional startup component. No mod rendering lives here. | Loses early initialization of the graphics pair. Preserve another owner's file at that name. Retire Overtone's own copy first during removal, before restoring anything it could load. |
| `dxgi.dll` | Contains the current runtime, the mod handlers and the overlay. It sees swap-chain creation and presentation directly. | The remaining stub cannot supply that runtime. |
| `d3d12.dll` | In the normal build this is the small device-creation stub. The standalone build puts a different, full runtime at this name. | The two artifacts are not interchangeable. Removing DXGI while retaining the current stub does not reproduce the standalone experiment. |
| `dxcompiler.dll` | Pinned shader dependency beside the backend. Used on demand for decoder fallback and validation of uncached edits. | A warm cache can mask the missing dependency. Both installer modes require it. Preserve an original game compiler and any newer game patch. |
| `overtone.settings.json` | Describes the installed build's settings for tools. Player choices live separately. | Gameplay can work while the installed-settings view loses its descriptor. The preview reader can use a cached schema. The installed reader still looks beside the client. |

Source checks in `runtime/overtone` include `games/wuwa/install.toml`,
`docs/BACKENDS.md`, `docs/READING.md`, `src/host/game/reading.cpp` and
`src/app/overtone-launch/src/{native,deploy,payload,runtime,chain/compiler}.rs`.
Finding 342 explains deferred DXC use. **Bug** 342 records the separate
original-compiler restoration problem. See also `docs/GAME-RUNTIME.md` and
`apps/timbre/src-tauri/crates/timbre-adapters/src/overtone/runtime.rs`
for the two settings readers. Backline's `src/release.rs` and `src/plan.rs`
distinguish optional artifacts, foreign occupants and owned files.

## What changed after FIRST-DXGI

1. **Windows DXGI became usable.** Finding 896 established the key queue
   behavior on one Windows build. `docs/DIRECT-UNDER-WINDOWS.md` amended the
   early fallback. `docs/ONE-WAY-IN.md` proposed inferring frame boundaries
   from submitted graphics work when Overtone cannot see presentation directly.
   Its first decision retires the startup component **with** the old proxy
   once the replacement is qualified. `docs/STOPPED-HERE.md` later superseded
   the old prerequisite probe. The runtime can decline to draw following a
   recorded failure or unreadable recovery state. Preserve that state.
2. **The Kuro comparison was real but bounded.** On Nov 28 both runs of
   `9c5026aa5` drew the same compatible mods. Finding 931 covered standalone
   play, overlay, frame generation toggles, fullscreen and task switching.
   Both runs rejected 80 mods with an older export version (commit
   `1ededb70a`). Finding 932's roughly 10,700 frames were measured on the
   **proxy control**, where counters checked what the alternate method
   would miss. The subsequent 14 replays exercised shared rendering code,
   not the two startup paths (commit `5c10f4403`).
3. **Some tradeoffs were explicitly accepted.** Commits `4ec919ee8` and
   `4dac9e68e` record acceptance of ReShade effects tinting the overlay
   (finding 935), reduced presentation detail and native-chain access,
   lack of hosted ReShade, and unverified multi-window and DPI behavior.
   OptiScaler on the standalone path was set aside. Finding 834 tested
   OptiScaler with the proxy. The two results cover different arrangements.
4. **Later evidence matters.** Dec 4 bug 297 corrected HDR overlay output
   on the proxy. Bug 299 remains open for standalone HDR10. In the release
   tree, `runtime/fundamental/src/d3d12/api/seen_chain.h` reports unknown
   color space, while `wrap/swapchain.cpp` records it on the proxy path.
   `runtime/fundamental/src/seam/back_buffer_encoding.h` needs that information
   to recognize 10-bit PQ. This is a source-based risk, unconfirmed in play.
   The November acceptance predates this report.
5. **The default never switched in the reviewed code.** Dec 8 commit
   `b3efddc15` deliberately retained the WuWa pair and startup component.
   ZZZ's separate rule reflects findings 900 and 902. Bug 510 reports stale
   standalone artifacts in releases through 26.1222.0. Use the exact signed
   artifact for comparisons. The presence of a standalone asset in a release
   does not authorize that placement for WuWa.

## What a later comparison needs to distinguish

- Hold the game build, Kuro route, texture tier, DX12 mode, compatible mod set
  and release constant. Findings 514, 534, 602 and 1056 explain why a start
  failure, wrong renderer or stale tier can look like missing modules.
- Compare complete layouts. Record the actual runtime identity, visible mods,
  overlay, HDR10 versus SDR, resize, frame generation and exit. Separate
  historical frame-count bugs from layout changes (bugs 127, 234 and 338,
  `docs/FRAMES-SUBMITTED.md`, `docs/COMPOSED-AT-PRESENT.md`).
- Treat ReShade and OptiScaler as independent configurations. Account for
  their own files and settings (bugs 38, 129, 134, 137 and 565). A Kuro result
  alone cannot settle other launchers' overlay behavior (bug 452).
- Check cold shader work and both settings views. Check updates, repair,
  rollback, interrupted removal and original restoration under one owner.
  The [inert comparison](KURO.md#overtone-installer-experiment) already shows
  ordinary WuWa redeployment replaces the standalone choice.

The three-file comparison reduces filenames and keeps the runtime local.
Moving the bulk of the runtime outside the game remains a separate design
question. No live comparison or permission to remove files follows from
this review.
