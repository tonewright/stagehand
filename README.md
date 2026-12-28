# Stagehand

A shared Rust library and local JSON CLI for Overtone and Timbre setup, updates, rollback, recovery and removal. Development only. Use inert disposable layouts. No live installation has been migrated.

See [How Overtone uses the three libraries](docs/OVERTONE.md) for the intended product integration, current gaps and installation defaults.

The launcher and Timbre can share [native provider bindings](docs/OVERTONE.md#shared-native-bindings) across settings homes. Third-party managers use the separate [integration API](docs/INTEGRATION.md).

Building a mod manager? Start with the [manager API](docs/MANAGER-API.md).
Use the Rust API directly or call the versioned JSON CLI from any language.
See the [0.1.0 release notes](CHANGELOG.md) for the scope of the first release.

## Build and test

Use Rust 1.95 and Cargo. The lockfile pins
[Backline v0.2.0](https://github.com/tonewright/backline/releases/tag/v0.2.0) and
[Prelude v0.1.0](https://github.com/tonewright/prelude/releases/tag/v0.1.0).
Trusted native hosts can [select a verified development build and return to signed](docs/OVERTONE.md#development-evidence).
The CLI and manager API remain signed-only. The inert vectors are a test-only dependency.
For an offline build, run `cargo fetch --locked` while connected first.
Upgrade all writers sharing the per-user store together before enabling
format 3 development receipts. Backline v0.1.0 lacks registration reservations
and cannot read development receipts.
Import `stagehand::backline::prelude` to share the same launch types.
Tests use disposable layouts and need no product checkout
or signing credentials.

On WSL, run the suite from the Linux filesystem. Some fixtures use the
checkout's `target` directory even when Cargo builds elsewhere. Windows
process checks can block deployment tests while a matching game runs.

```sh
cargo build --locked
cargo test --workspace --locked
cargo clippy --workspace --locked --all-targets -- -D warnings
```

Run `stagehand --version` to identify a build. Use `capabilities` to check
the protocol before integrating it. See [release preparation](docs/RELEASE.md)
for local archive checks and outstanding work.

## Integrate a mod manager or runner

Use [`manager::Manager`](src/manager.rs) in Rust or run `stagehand integration`
as the player. Both use the same signed installation and recovery workflow.
The CLI reads one JSON request from stdin and writes one reply to stdout.
Start with a capability check that leaves the store untouched.

```json
{"version":1,"manager":"org.example.manager","request":{"command":"capabilities"}}
```

For WuWa and ZZZ, follow the [installation quickstart](docs/MANAGER-API.md).
Preview a change, then apply its exact revision. The manager decides whether
to prompt. Stagehand can fetch the official signed runtime or use a detached
offline directory. It never starts the game. Existing runners can use the
[runner protocol](docs/INTEGRATION.md#proton-anime-and-other-runners).

The [Python reference example](examples/stagehand.py) shows how a manager
can wrap the protocol. Python is optional and the example has no separate
package or compatibility guarantee. Try the [disposable examples](docs/INTEGRATION.md#fixtures)
from the source checkout.

## Inspect and plan

See the [architecture review and Prelude coordination](docs/ARCHITECTURE.md) for launch identity, external placement, graphics compatibility and the proposed fixture sequence.

[ONE-WAY-IN](docs/ONE-WAY-IN.md) is the only supported game-local layout for
WuWa and ZZZ. Backline owns deployment in one user store. Stagehand reviews
signed Standalone installation, update, repair, recovery and removal.
Unsupported prior deployments stay untouched. The [Kuro investigation](docs/KURO.md)
records historical compatibility findings.

The [deployment lifecycle suite](docs/LIFECYCLE.md) checks install, upgrade, rollback, repair, recovery and retirement with disposable Backline Example releases.

The [Windows copy test](docs/COPY-TEST.md) checks refusal of existing occupants, clean WuWa and ZZZ installs and original preservation. The private inputs are excluded from the repository.

The [Proton fixtures](docs/PROTON.md) exercise a WuWa-shaped starter and delayed client, plus approval, cancellation, lost replies and companion visibility across release changes in Backline Example. The normal build uses guarded registration reads and bound launches.

With no arguments the read-only CLI reads one JSON request from stdin (up to 64 KiB), emits one versioned result or error on stdout and exits nonzero on failure. For example, from a scratch folder containing an inert layout, pipe this request to the built helper.

```json
{"version":1,"command":"discover","game":"wuwa","sources":{"manual":["./fixture"]}}
```

Use `wuwa` or `zzz`. The library's `discovery::Sources` accepts a recorded root,
manual folders, individual Kuro and Epic records on Windows, resolved HoYoPlay
paths, Steam roots and named-folder containers. Stagehand checks only supplied
sources and never persists a choice. Recorded roots must match exactly. Manual
folders can contain one matching child.

For registered or mixed sources pass the absolute path of the existing Backline
store to `discover`. WuWa and ZZZ require the shared user store. In tests use
[an isolated home](tests/fixtures/home.rs) with `Deployment::open_user()`.
Discovery holds leases through grouping and returns binding IDs per physical
directory. A refused lease stops that lookup. Without a store, discovery is for
unregistered candidates only and `bindings` is null.

Each physical result keeps its verified Steam routes in `steam`. Save the chosen route's `identity` and resolve it with `Survey::steam_route` on a fresh survey from trusted sources. A changed or missing app, library, destination or default prefix identity invalidates that choice. `steam_folder_hint` alone supplies no launch route. Actual Steam options and prefix mappings still require independent checks.

For registered native or Proton fixtures, `game::inspect`, `plan` and `recheck` take a caller-opened Backline store and a selection. The matching CLI command is `review` with version 1, an absolute existing fixture `store`, `selection` (Backline id, target, owner and users by binding ID), `operation` and optional previous `revision`. Backline may create lock files in its store. These calls never register, stage, write settings, start a process or change a game or library. Successful review can report blockers. Use the separate integration mode for approved changes to its own registrations.

Game actions are `inspect`, `install` or `ensure` with a release, `repair` and `retire` with a product. Use `Operation::install(release)` or `{"action":"install","release":"26.1224.0"}` for fresh Standalone and `ensure` for an existing receipt. Check the returned bindings, blockers and ordered steps. Ready explicit WuWa and ZZZ plans include both file inventories under `deployment.local`. The shared [native checkpoint](src/native.rs) requires these inventories. Use `cargo test --locked --test parity signed_native -- --ignored` with the [signed fixture](docs/ONE-WAY-IN.md#reproduction) to exercise interruption, repair and removal for both games in one updater bin.

Use `Deployment::open_user()` for both games. Tests isolate the user home through [the fixture harness](tests/fixtures/home.rs). A refusal can include `next_step`. For `review_retirement`, use the read-only `retirement` command with version 1, the existing fixture `store` and the old binding's `id`. This inspects a displaced registration. It never removes files, quarantines a receipt or registers the replacement.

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
The [direct switch](docs/OVERTONE.md#direct-switch-for-both-games) requires
retiring legacy placement for both games in the same host change. The broader product
cutover remains deferred. No platform installer is bundled or run by Stagehand.

Use [products::Bin](src/products.rs) for a shared updater lock, signed catalog and [package staging](src/products/acquisition.rs). Stagehand selects matching runtime, Timbre and MCP releases. Backline independently verifies the same signed bytes and stages the game runtime. The host supplies downloads and platform trust. `plan_set`, `apply_set` and `recover_set` coordinate a cached runtime selection, MCP replacement and a host-provided Timbre setup adapter. The product transaction tests use inert files. The first coordinated change upgrades the private bin record and prevents independent MCP changes. See [product boundaries and next steps](docs/PRODUCTS.md).
