# Game fixtures and ownership

Compared Overtone at checkout 9aa5c0061 (WuWa table 15 and ZZZ table 11), Backline a89dfbc and its Prelude e6a5991. The Windows comparison used a temporary driver linked against existing local Overtone fast build libraries, with synthetic payloads and private scratch folders. Those build artifacts were not independently rebuilt or attested. No legacy code or binaries are required by the Stagehand test suite.

## Observations

- Called legacy Install::at, located and listed with one and two sibling installs. A valid recorded root came first, duplicate sources collapsed, a stale parent failed the exact check, a single child resolved and two children required a choice. Stagehand also records every matching source and reports access errors. Legacy automatic near can take the first child or search ancestors. Stagehand deliberately refuses ambiguous parents and does not walk up. It blocks discovery on unknown or running activity instead of assuming a held executable exists.
- WuWa starts Wuthering Waves.exe and deploys beside Client/Binaries/Win64/Client-Win64-Shipping.exe. Legacy install wrote dxcompiler.dll, overtone.settings.json, d3d12.dll, dxgi.dll and version.dll. ReShade moved to dxgi.reshade.dll and returned to dxgi.dll on removal. OptiScaler moved from d3d12.dll to winmm.dll and stayed there.
- ZZZ starts ZenlessZoneZero.exe in the root. Legacy install wrote dxcompiler.dll, overtone.settings.json and the runtime as d3d12.dll. No dxgi.dll or version.dll.
- Both saved the earlier compiler under overtone-chain/kept/game. Replacing the deployed compiler with a simulated game patch before legacy removal left the patch in place and removed the saved older compiler. A synthetic compiler cannot prove restoration against the actual pinned DXC digest.
- The independent fixtures in tests/parity.rs recreate these occupants. Backline inspection sees the files as unowned, reports the WuWa chain and refuses an exclusively held compiler. Stagehand rechecks the ID, catalog paths, library identity, environment, users, inspection and Backline plan revision. A patch invalidates review. Only Backline's Example target exercises actual Backline staging, stale apply, deployment and removal. No signed game runtime was available. No game installation, activation, real launcher scan or in-game behavior has been tested.

## Coordination before adoption

- Registered previews now check native paths or Prelude prefix mappings for both placements.
  Backline exposes a view and requirements. Stagehand checks those, canonical executables,
  guest account folders, library and prefix identities under a read guard. A typed target query
  is still needed for authoritative comparison before production writes.
- Caller-supplied ownership and product references are advisory. A new registration, DLL or caller label
  cannot establish ownership. The private Example pilot below tests cooperative ownership.
  Production transfer requires a journal and a common directory lock in every writer, including developer deploy, setup,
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

## Disposable owner pilot

`pilot::Pilot` takes a trusted scratch parent with separate `game/Backline-Example.exe`
and `library/`. Only creation of fresh `state/` can provision the built-in external
demo-1 text bundle. Backline owns every target, receipt and deployment change.
Stagehand holds an exclusive file lock for the lifetime of the coordinator, storing
the directory identity, generation and product references by binding in an
atomically replaced JSON file. Reopening retains references. Review checks the
binding set against Backline and includes the generation to invalidate even
remove-and-readd changes. Only a shared product reference can be detached.
An interrupted attach that leaves mismatched binding sets blocks further review.
There is no automatic inventory repair, final unregister, power-loss guarantee,
protection against a malicious store writer or transfer from another installer.
This isolated store cannot establish ownership of a production directory.

## Later compatibility check against existing Overtone files

This is a future acceptance test. The synthetic lifecycle and handoff tests
do not read an installed game. Before using an existing installation, finish
the local owner and recovery integration, qualify the exact build set on
fixtures and arrange a read-only capture with the current deployment owner.
The owner's guard and an idle check must cover the capture. Stop on uncertain
activity, changing files, incomplete ownership evidence or unrecognized links.

1. Inventory only the selected installation's deployment slots, Overtone
   settings, chain metadata, saved originals and relevant tool companions.
   Record relative names, sizes and hashes privately. Exclude libraries,
   archives, account data and unrelated game content. Never register the
   installed directory with a second owner.
2. Verify a separate scratch copy against the inventory. Substitute inert
   starter and client files, isolate all profile and library paths and prevent
   writes through links or absolute paths in configuration. Keep a pristine
   baseline. Do not execute copied binaries or load copied DLLs.
3. On independent copies compare inspection, a refused migration of unknown
   bytes, an eligible signed migration, interrupted upgrade, rollback and
   removal. Require a reviewed plan for each change. Compare hashes against
   the expected owners and saved originals after every transition. Retain
   modified and unrecognized bytes. A missing signature or incomplete chain
   ends the test at inspection.
4. Report any differences and independently verify the source inventory is
   unchanged. A passing copy test does not authorize applying to the source.
