# Stagehand

Stagehand coordinates installation, updates, rollback, recovery and removal for Overtone and Timbre.
Use disposable fixtures only. No live installation has been migrated.

## Build and test

Use Rust 1.95 and run `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings`.
The workspace pins Backline and uses its Prelude re-export. It has no path dependencies, application UI or private build inputs.

## Inspect a fixture

The CLI reads one JSON request from stdin (up to 64 KiB) and returns one versioned JSON result or error.
A successful review can still have blockers. No command starts a game or applies a deployment.

```json
{"version":1,"command":"discover","game":"wuwa","sources":{"manual":["fixtures/game"]}}
```

Discovery takes explicit inputs. Use only unregistered fixture paths here. Supply a recorded root,
manual folders, named search containers, Steam roots, HoYoPlay paths or (on Windows) Kuro and Epic record files.
It never scans drives or saves a choice.

For an existing disposable Backline store use `review` with its absolute `store` path,
a [Selection](src/game.rs) and an `operation` such as `{"action":"retire","product":"timbre"}`.
Pass back the top-level `revision` to recheck the same request. See [the CLI test](tests/parity.rs).
Backline may create lock files in its state directory. Review leaves game files, receipts, settings
and libraries alone. Never use a second store to manage a real installation.

## Design

See [parity and integration notes](docs/PARITY.md). The design baseline is Overtone's
`docs/INSTALL-OWNER.md` and `docs/TIMBRE-APART.md` at `9aa5c0061`.
