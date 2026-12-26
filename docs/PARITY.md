# Discovery and ownership baseline

Compared against Overtone 9aa5c0061, Prelude e6a5991 and Backline a89dfbc.
The reference is the two install tables and the assertions in overtone-launch's game, settings,
deploy and chain/compiler tests. Stagehand tests exercise the pinned public dependencies directly.
The legacy executable and its private dependency graph were not built or run here.

| Fixture | Legacy expectation | Stagehand check |
| --- | --- | --- |
| WuWa | Wuthering Waves.exe and Client/Binaries/Win64/Client-Win64-Shipping.exe | Both required. The client directory identifies duplicates. |
| ZZZ | ZenlessZoneZero.exe in the root | One executable. No dxgi.dll or version.dll in the fixture. |
| Multiple roots | Recorded valid choice first, then publisher, Epic, Steam and named folders | Keep all sources per directory. Explicit manual choices follow the record. Report a stale record. Never choose. |
| Parent | Manual picker accepts exactly one child | Prelude rejects ambiguity even for launcher paths where legacy near() could take the first child or search ancestors. |
| Busy or unreadable | Legacy discovery may retain a held executable | Failed or active process survey stops discovery. A locked record and malformed JSON are problems, distinct from no match. |
| Legacy WuWa | Compiler, schema, d3d12, dxgi and optional start stub. ReShade moves to dxgi.reshade.dll and returns on removal. OptiScaler can remain at winmm.dll. | Backline inspects the inert post-install layout, flags the chain and owns none. No legacy restoration attempted. |
| Legacy ZZZ | Compiler, schema and d3d12 runtime. Preserve a replacement game compiler on removal. | Inspect with Backline. Changing compiler bytes stales the review for either layout. |
| Backline example | No legacy equivalent | Stage demo-1 and demo-2, apply both through Backline, then remove only its text file after the last product reference. |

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
