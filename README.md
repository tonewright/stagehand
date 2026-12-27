# Stagehand

A shared Rust library and small JSON helper for Overtone and Timbre setup, updates, rollback, recovery and removal. Development only. Use inert disposable layouts. No live installation has been migrated.

See [How Overtone uses the three libraries](docs/OVERTONE.md) for the intended product integration, current gaps and installation defaults.

## Build and test

Use Rust 1.95 and Cargo. The lockfile pins Backline and its Prelude dependency. No product checkout, installed app or signing credentials are required. The current Git revisions are local to the upstream development branches. Until they are published, a cold Cargo cache needs access to those exact commits. In this workspace the populated Windows cache is under `target/cargo-home` and the Linux cache under `target/lscratch/cargo`. Set `CARGO_HOME` to the corresponding absolute path for offline builds.

```sh
cargo build --locked
cargo test --workspace --locked
cargo clippy --workspace --locked --all-targets -- -D warnings
```

## Inspect and plan

See the [architecture review and Prelude coordination](docs/ARCHITECTURE.md) for launch identity, external placement, graphics compatibility and the proposed fixture sequence.

The [WuWa and Kuro investigation](docs/KURO.md) checks whether the existing startup files can coexist with a managed external runtime and records the open questions for Overtone, Prelude and Backline.

The [ONE-WAY-IN integration](docs/ONE-WAY-IN.md) uses Backline for signed WuWa Proxy and Standalone deployments, migration, rollback, repair, recovery and removal. The separate delegated pilot exercises an external owner. Both use disposable fixtures. The CLI has no game writer.

The [Windows execution adapter](docs/HANDOFF.md#execution-and-persistent-approvals) connects Overtone's v1 handoff program to Backline. It binds [signed release claims or enrolled development receipts](docs/QUALIFICATION.md) to each WuWa approval and reconciles interrupted operations. Rebuilding requires fresh consent even when the bytes match. Use the library with a locked product inventory on disposable folders. The Windows CLI's `qualify` command only reports evidence. See [the Kuro pilot](docs/KURO-PILOT.md) for the remaining trust and recovery checks.

The [deployment lifecycle suite](docs/LIFECYCLE.md) checks install, upgrade, rollback, repair, recovery and retirement with disposable Backline Example releases.

The [Windows copy test](docs/COPY-TEST.md) covers existing Overtone files, separate WuWa and ZZZ placement, signed migration, handback and removal. The private inputs are excluded from the repository.

The [Proton fixtures](docs/PROTON.md) exercise a WuWa-shaped starter and delayed client, plus approval, cancellation, lost replies and companion visibility across release changes in Backline Example. The normal build uses guarded registration reads and bound launches.

The CLI reads one JSON request from stdin (up to 64 KiB), emits one versioned result or error on stdout and exits nonzero on failure. For example, from a scratch folder containing an inert layout, pipe this request to the built helper.

```json
{"version":1,"command":"discover","game":"wuwa","sources":{"manual":["./fixture"]}}
```

Use `wuwa` or `zzz`. The library's `discovery::Sources` accepts a recorded root, manual folders, individual Kuro and Epic records on Windows, resolved HoYoPlay paths, Steam roots and named-folder containers. It never searches the machine implicitly or persists a choice. For registered or mixed sources pass the absolute existing Backline fixture `store` to `discover`. This holds discovery and binding leases and returns the binding IDs per physical directory. Without a store, discovery is for unregistered candidates only and `bindings` is null. A refused guard never triggers an unguarded retry.

Each physical result keeps its verified Steam routes in `steam`. Save the chosen route's `identity` and resolve it with `Survey::steam_route` on a fresh survey from trusted sources. A changed or missing app, library, destination or default prefix identity invalidates that choice. `steam_folder_hint` alone supplies no launch route. Actual Steam options and prefix mappings still require independent checks.

For registered native or Proton fixtures, `game::inspect`, `plan` and `recheck` take a caller-opened Backline store and a selection. The matching CLI command is `review` with version 1, an absolute existing fixture `store`, `selection` (Backline id, target, owner and users by binding ID), `operation` and optional previous `revision`. Backline may create lock files in its store. These calls never register, stage, write settings, start a process or change a game or library. Successful review can report blockers. There is no game apply command.

The operation's `action` accepts `inspect`, `ensure` with release, `migrate` with release and explicit addons array, `repair` or `retire` with product. A fresh game-local `install` with a release defaults to ONE-WAY-IN (`standalone`). The library equivalent is `Operation::install(release)`. A supported layout may be selected explicitly. Use `ensure` for an existing layout, `migrate_layout` with a layout for an explicit switch or `rollback_layout` to return to the saved layout. For example, `{"action":"migrate_layout","layout":"standalone"}` previews a change to an owned WuWa Proxy installation. Check the returned bindings, blockers and ordered steps. Ready explicit WuWa and ZZZ plans include both file inventories under `deployment.local`. The shared [native checkpoint](src/native.rs) requires these inventories. Use `cargo test --locked --test parity signed_native -- --ignored` with the [signed fixture](docs/ONE-WAY-IN.md#reproduction) to exercise interruption, repair and removal for both games in one updater bin.

WuWa uses `Deployment::open_user()` in an isolated test process with a shared local home for both owners. See [the fixture harness](tests/fixtures/home.rs). A custody refusal can include `next_step`. For `review_retirement`, use the read-only `retirement` command with version 1, the existing fixture `store` and the old binding's `id`. This inspects a displaced registration. It never removes files, quarantines a receipt or registers the replacement.

For a product leaving multiple games, use `review_removal` with version 1, the existing fixture `store`, optional previous `revision` and a `request` containing `product`, `games` (all selections) and `scope`. Use `{"kind":"games"}` or `{"kind":"everything","blender":"ready","clients":"absent"}`. Full removal requires fresh host checks for both adapters. Each accepts `ready`, `absent`, `busy` or `unknown`. Busy, unknown or a blocked game withholds the aggregate revision. The report lists each binding and any inspection errors. This is a preflight only. Refresh the entire inventory before acting and after detaching a binding.

See [fixture findings and integration limits](docs/PARITY.md). The design follows INSTALL-OWNER and TIMBRE-APART at Overtone revision `9aa5c0061`.

## Signed releases

The [stagehand-index](crates/index/src/lib.rs) crate verifies format 1 signed TOML with the two public Overtone keys. Pass the original bytes, detached hex signature and all accepted sequence/digest pairs to `Catalog::verify`. Preserve the verified signed bytes and floor even when selection fails. `Catalog::select` takes the ordered products, machine and contracts staying in place. It searches newest first in that priority order and returns a whole pairwise-compatible combination. It skips withdrawn rows and requires exactly one machine installer for MCP and Timbre. Runtime selection is provisional until Backline verifies the exact game payload. URLs are metadata only.

This crate is a candidate for use below both libraries. [Product acquisition](docs/PRODUCTS.md) reconciles the signed Stagehand and Backline catalogs when given the deployment store. Backline independently verifies the runtime and binds staging to the selected sequence and digest. There is no payload metadata generator, signed command-capability schema or expired-index Play authorization in Stagehand yet. Reject host-dependent setup until the protocol offers and requirements are available.

To preview selection, put the original index.toml and detached hex index.toml.sig in a fixture directory and send the following request. Supply both stores' trusted sequence and digest observations in floors when present.

```json
{"command":"select","version":1,"directory":"fixtures/releases","priority":["runtime","timbre","mcp"],"machine":"windows-x86_64","pinned":{},"floors":[]}
```

The result contains the authenticated stamp and either the selected rows or null when the set is incompatible. The command performs no downloads or writes. It cannot advance a durable floor or authorize installation.

For an update use `Catalog::select_update` or include `installed` in the same request. For example, with the priority above, `"installed":{"runtime":{"kind":"development","contracts":{"profile":2}},"mcp":{"kind":"release","version":"26.1226.10"}}` keeps the development runtime, requires agreement on its contracts and prevents MCP downgrade. Timbre is treated as a fresh install. An all-development set can return an empty list. The host must supply complete observations for the selected installation and use `pinned` for other products staying in place. These inputs confer no writer trust.

## Product acquisition and placement

The [Windows host contract](docs/PRODUCTS.md#windows-host-parity) separates
signed installer identity from the installed executable. It covers reviewed
adoption, private setup copies, interrupted changes and cleanup reports.
The [direct ZZZ switch](docs/OVERTONE.md#zzz-writer-exclusion) requires
retiring legacy ZZZ placement in the same host change. The broader product
cutover remains deferred. No platform installer is bundled or run by Stagehand.

Use [products::Bin](src/products.rs) for a shared updater lock, signed catalog and [package staging](src/products/acquisition.rs). Stagehand selects matching runtime, Timbre and MCP releases. Backline independently verifies the same signed bytes and stages the game runtime. The host supplies downloads and platform trust. `plan_set`, `apply_set` and `recover_set` coordinate a cached runtime selection, MCP replacement and a host-provided Timbre setup adapter. The product transaction tests use inert files. The first coordinated change upgrades the private bin record and prevents independent MCP changes. See [product boundaries and next steps](docs/PRODUCTS.md).
