# Inspect and plan

With no arguments the read-only CLI reads one JSON request from stdin (up to 64 KiB), emits one versioned result or error on stdout and exits nonzero on failure. For example, from a scratch folder containing an inert layout, pipe this request to the built helper.

```json
{"version":1,"command":"discover","game":"wuwa","sources":{"manual":["./fixture"]}}
```

## Discovery sources

Use `wuwa` or `zzz`. The library's `discovery::Sources` accepts a recorded root,
manual folders, individual Kuro and Epic records on Windows, resolved HoYoPlay
paths, Steam roots and named-folder containers. Stagehand checks only supplied
sources and never persists a choice. Recorded roots must match exactly. Manual
folders can contain one matching child.

For registered or mixed sources pass the absolute path of the existing Backline
store to `discover`. WuWa and ZZZ require the shared user store. In tests use
[an isolated home](../tests/fixtures/home.rs) with `Deployment::open_user()`.
Discovery holds leases through grouping and returns binding IDs per physical
directory. A refused lease stops that lookup. Without a store, discovery is for
unregistered candidates only and `bindings` is null.

Each physical result keeps its verified Steam routes in `steam`. Save the chosen route's `identity` and resolve it with `Survey::steam_route` on a fresh survey from trusted sources. A changed or missing app, library, destination or default prefix identity invalidates that choice. `steam_folder_hint` alone supplies no launch route. Actual Steam options and prefix mappings still require independent checks.

## Review a deployment

For registered native or Proton fixtures, `game::inspect`, `plan` and `recheck` take a caller-opened Backline store and a selection. The matching CLI command is `review` with version 1, an absolute existing fixture `store`, `selection` (Backline id, target, owner and users by binding ID), `operation` and optional previous `revision`. Backline may create lock files in its store. These calls never register, stage, write settings, start a process or change a game or library. Successful review can report blockers. Use the separate integration mode for approved changes to its own registrations.

Game actions are `inspect`, `install` or `ensure` with a release, `repair` and `retire` with a product. Use `Operation::install(release)` or `{"action":"install","release":"26.1224.0"}` for fresh Standalone and `ensure` for an existing receipt. Check the returned bindings, blockers and ordered steps. Ready explicit WuWa and ZZZ plans include both file inventories under `deployment.local`. The shared [native checkpoint](../src/native.rs) requires these inventories. Use `cargo test --locked --test parity signed_native -- --ignored` with the [signed fixture](ONE-WAY-IN.md#reproduction) to exercise interruption, repair and removal for both games in one updater bin.

Use `Deployment::open_user()` for both games. Tests isolate the user home through [the fixture harness](../tests/fixtures/home.rs). A refusal can include `next_step`. For `review_retirement`, use the read-only `retirement` command with version 1, the existing fixture `store` and the old binding's `id`. This inspects a displaced registration. It never removes files, quarantines a receipt or registers the replacement.

## Review removal

For a product leaving multiple games, use `review_removal` with version 1, the existing fixture `store`, optional previous `revision` and a `request` containing `product`, `games` (all selections) and `scope`. Use `{"kind":"games"}` or `{"kind":"everything","blender":"ready","clients":"absent"}`. Full removal requires fresh host checks for both adapters. Each accepts `ready`, `absent`, `busy` or `unknown`. Busy, unknown or a blocked game withholds the aggregate revision. The report lists each binding and any inspection errors. This is a preflight only. Refresh the entire inventory before acting and after detaching a binding.

See [fixture findings and integration limits](PARITY.md). The design follows INSTALL-OWNER and TIMBRE-APART at Overtone revision `9aa5c0061`.

## Signed releases

The [stagehand-index](../crates/index/src/lib.rs) crate verifies format 1 signed TOML with the two public Overtone keys. Pass the original bytes, detached hex signature and all accepted sequence/digest pairs to `Catalog::verify`. Preserve the verified signed bytes and floor even when selection fails. `Catalog::select` takes the ordered products, machine and contracts staying in place. It searches newest first in that priority order and returns a whole pairwise-compatible combination. It skips withdrawn rows and requires exactly one machine installer for MCP and Timbre. Runtime selection is provisional until Backline verifies the exact game payload. URLs are metadata only.

`Catalog::history` authenticates a catalog past its expiry. Use it for release notes, the sequence and `Catalog::published`, which lists every row in published order. Every selection, `windows_writer` and `windows_setup` still refuse an expired catalog. `windows_setup` finds the one Timbre release a Windows setup belongs to and checks that the release qualifies its installed program.

This crate is a candidate for use below both libraries. [Product acquisition](PRODUCTS.md) reconciles the signed Stagehand and Backline catalogs when given the deployment store. Backline independently verifies the runtime and binds staging to the selected sequence and digest. There is no payload metadata generator, signed command-capability schema or expired-index Play authorization in Stagehand yet. Reject host-dependent setup until the protocol offers and requirements are available.

To preview selection, put the original index.toml and detached hex index.toml.sig in a fixture directory and send the following request. Supply both stores' trusted sequence and digest observations in floors when present.

```json
{"command":"select","version":1,"directory":"fixtures/releases","priority":["runtime","timbre","mcp"],"machine":"windows-x86_64","pinned":{},"floors":[]}
```

The result contains the authenticated stamp and either the selected rows or null when the set is incompatible. The command performs no downloads or writes. It cannot advance a durable floor or authorize installation.

For an update use `Catalog::select_update` or include `installed` in the same request. For example, with the priority above, `"installed":{"runtime":{"kind":"development","contracts":{"profile":2}},"mcp":{"kind":"release","version":"26.1226.10"}}` keeps the development runtime, requires agreement on its contracts and prevents MCP downgrade. Timbre is treated as a fresh install. An all-development set can return an empty list. The host must supply complete observations for the selected installation and use `pinned` for other products staying in place. These inputs confer no writer trust.
