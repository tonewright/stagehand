# Game fixtures and ownership

Compared Overtone at checkout 9aa5c0061 (WuWa table 15 and ZZZ table 11), Backline a89dfbc and its Prelude e6a5991. The Windows comparison used a temporary driver linked against existing local Overtone fast build libraries, with synthetic payloads and private scratch folders. Those build artifacts were not independently rebuilt or attested. No legacy code or binaries are required by the Stagehand test suite.

## Original synthetic observations

- Called legacy Install::at, located and listed with one and two sibling installs. A valid recorded root came first, duplicate sources collapsed, a stale parent failed the exact check, a single child resolved and two children required a choice. Stagehand also records every matching source and reports access errors. Legacy automatic near can take the first child or search ancestors. Stagehand deliberately refuses ambiguous parents and does not walk up. It blocks discovery on unknown or running activity instead of assuming a held executable exists.
- WuWa starts Wuthering Waves.exe and deploys beside Client/Binaries/Win64/Client-Win64-Shipping.exe. Legacy install wrote dxcompiler.dll, overtone.settings.json, d3d12.dll, dxgi.dll and version.dll. ReShade moved to dxgi.reshade.dll and returned to dxgi.dll on removal. OptiScaler moved from d3d12.dll to winmm.dll and stayed there.
- ZZZ starts ZenlessZoneZero.exe in the root. Legacy install wrote dxcompiler.dll, overtone.settings.json and the runtime as d3d12.dll. No dxgi.dll or version.dll.
- Both saved the earlier compiler under overtone-chain/kept/game. Replacing the deployed compiler with a simulated game patch before legacy removal left the patch in place and removed the saved older compiler. A synthetic compiler cannot prove restoration against the actual pinned DXC digest.
- The independent fixtures in tests/parity.rs recreate these occupants. Backline inspection sees the files as unowned, reports the WuWa chain and refuses an exclusively held compiler. A patch invalidates review. See the [subsequent signed copy test](COPY-TEST.md) for staging, migration and restoration on the game layouts.

## Coordination before adoption

- Backline now reopens the original target under a read guard. Stagehand compares
  the typed registration, guest view, selected ID and full binding list before planning.
- Caller-supplied ownership and product references are advisory. A new registration, DLL or caller label
  cannot establish ownership. The private Example pilot below tests cooperative ownership.
  WuWa transfer requires a journal and a common directory lock in every writer, including developer deploy, setup,
  helper and CLI. ZZZ uses the [direct switch](OVERTONE.md#zzz-writer-exclusion) without a transfer.
  Leave unowned runtime files intact. Never elevate or fall back.
- Share the reviewed game catalog, including publisher IDs and launcher hints. Check named search
  coverage and benchmark discovery before changing the picker. Use the same user store in production.
  Keep settings with Overtone and agree on console configuration ownership.
- Use [shared acquisition](PRODUCTS.md) to reconcile Backline's verified catalog
  with the updater and bind staging to the approved sequence and digest.
  Keep Backline responsible for backups, rollback, recovery and final restoration.
- Test actual signed deployment, compiler restoration, linked aliases, concurrent writers, multiple
  Proton bindings, ACL denial and recovery after interruption before any transfer. The Windows locked
  record test simulates a sharing violation. Live play, launch reservation and observation remain unverified.
- Removal needs preflight for all games and Blender, both scopes, bundled client and Blender adapters,
  leftovers and exit codes. Detach a retiring product first, unregister only unused bindings, restore
  through the owner on authorized final removal and remove product files last. Keep nested libraries,
  archives, links' destinations, recovery state and shared dependencies. Updates never run uninstall.

## Isolated ZZZ host check

A disposable export of Overtone `4a0f3b79b` ran its Windows shared host
trial against Stagehand `02b9c2c` and Backline `2783c42`. In the export
only, nine ZZZ legacy entry points in `deploy.rs` failed the test if
called. The four existing scenarios and one added case passed through
both launcher and desktop. The added case introduced matching and foreign
unowned runtime bytes after consent, discarded an install reply, reconciled
the saved checkpoint in a reopened store and changed the runtime before
removal. Neither adapter reached a trapped writer. The test did not run
the shipping entry points or prove that their [legacy calls](OVERTONE.md#zzz-writer-exclusion)
have been removed. Keep that coverage in the host when it switches.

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

## Compatibility checks against existing Overtone files

The [copy test](COPY-TEST.md) used detached inputs. The synthetic lifecycle and handoff tests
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
   blocks adoption. Exercise the original owner's removal on a separate copy
   before considering a clean signed installation.
4. Report any differences and independently verify the source inventory is
   unchanged. A passing copy test does not authorize applying to the source.
