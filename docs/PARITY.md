# Game fixtures and ownership

Compared Overtone at checkout 9aa5c0061 (WuWa table 15 and ZZZ table 11), Backline a89dfbc and its Prelude e6a5991. The Windows comparison used a temporary driver linked against existing local Overtone fast build libraries, with synthetic payloads and private scratch folders. Those build artifacts were not independently rebuilt or attested. No legacy code or binaries are required by the Stagehand test suite.

## Observations

- Called legacy Install::at, located and listed with one and two sibling installs. A valid recorded root came first, duplicate sources collapsed, a stale parent failed the exact check, a single child resolved and two children required a choice. Stagehand also records every matching source and reports access errors. Legacy automatic near can take the first child or search ancestors. Stagehand deliberately refuses ambiguous parents and does not walk up. It blocks discovery on unknown or running activity instead of assuming a held executable exists.
- WuWa starts Wuthering Waves.exe and deploys beside Client/Binaries/Win64/Client-Win64-Shipping.exe. Legacy install wrote dxcompiler.dll, overtone.settings.json, d3d12.dll, dxgi.dll and version.dll. ReShade moved to dxgi.reshade.dll and returned to dxgi.dll on removal. OptiScaler moved from d3d12.dll to winmm.dll and stayed there.
- ZZZ starts ZenlessZoneZero.exe in the root. Legacy install wrote dxcompiler.dll, overtone.settings.json and the runtime as d3d12.dll. No dxgi.dll or version.dll.
- Both saved the earlier compiler under overtone-chain/kept/game. Replacing the deployed compiler with a simulated game patch before legacy removal left the patch in place and removed the saved older compiler. A synthetic compiler cannot prove restoration against the actual pinned DXC digest.
- The independent fixtures in tests/parity.rs recreate these occupants. Backline inspection sees the files as unowned, reports the WuWa chain and refuses an exclusively held compiler. Stagehand rechecks the ID, catalog paths, library identity, environment, users, inspection and Backline plan revision. A patch invalidates review. Only Backline's Example target exercises actual Backline staging, stale apply, deployment and removal. No signed game runtime was available. No game installation, activation, real launcher scan or in-game behavior has been tested.

## Coordination before adoption

- Only Windows game-local selection is reviewed. Backline exposes a view and requirements, not
  the original target. Check those, canonical executables, library identity, placement and environment
  under a read guard. Request a typed target query for direct comparison and Proton support.
- Caller-supplied ownership and product references are advisory. A new registration, DLL or caller label
  cannot establish ownership. No Stagehand game writer exists. Add a durable reference registry and
  transfer journal only with a common directory lock in every writer, including developer deploy, setup,
  helper and CLI. Leave legacy and protected directories with their owner. Never elevate or fall back.
- Share the reviewed game catalog, including publisher IDs and launcher hints. Check named search
  coverage and benchmark discovery before changing the picker. Use the same user store in production.
  Keep settings with Overtone and agree on console configuration ownership.
- Require Backline to expose accepted sequence and index digest even after selection refusal.
  Reconcile the signed index and compare runtime artifacts before using resolve, missing and stage.
  Keep Backline responsible for backups, rollback, recovery and final restoration.
- Test actual signed deployment, compiler restoration, linked aliases, concurrent writers, multiple
  Proton bindings, ACL denial and recovery after interruption before any transfer. The Windows locked
  record test simulates a sharing violation. Live play, launch reservation and observation remain unverified.
- Removal needs preflight for all games and Blender, both scopes, bundled client and Blender adapters,
  leftovers and exit codes. Detach a retiring product first, unregister only unused bindings, restore
  through the owner on authorized final removal and remove product files last. Keep nested libraries,
  archives, links' destinations, recovery state and shared dependencies. Updates never run uninstall.
