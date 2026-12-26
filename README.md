# Stagehand

A shared Rust library and small JSON helper for Overtone and Timbre setup, updates, rollback, recovery and removal. Development only. Use inert disposable layouts. No live installation has been migrated.

## Build and test

Use Rust 1.95 and Cargo. The lockfile pins Backline and its Prelude dependency. No product checkout, installed app or signing credentials are required.

```sh
cargo build --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

## Inspect and plan

The CLI reads one JSON request from stdin (up to 64 KiB), emits one versioned result or error on stdout and exits nonzero on failure. For example, from a scratch folder containing an inert layout, pipe this request to the built helper.

```json
{"version":1,"command":"discover","game":"wuwa","sources":{"manual":["./fixture"]}}
```

Use `wuwa` or `zzz`. The library's `discovery::Sources` accepts a recorded root, manual folders, individual Kuro and Epic records on Windows, resolved HoYoPlay paths, Steam roots and named-folder containers. It never searches the machine implicitly or persists a choice. Use discovery for unregistered candidates. Readers of registered directories need a Backline guard.

For registered Windows game-local fixtures, `game::inspect`, `plan` and `recheck` take a caller-opened Backline store and a selection. The matching CLI command is `review` with version 1, an absolute existing fixture `store`, `selection` (Backline id, target, owner and users by binding ID), `operation` (action inspect, ensure with release, repair or retire with product) and optional previous `revision`. Backline may create lock files in its store. These calls never register, stage, write settings, start a process or change a game or library. Successful review can report blockers. There is no game apply command.

See [fixture findings and integration limits](docs/PARITY.md). The design follows INSTALL-OWNER and TIMBRE-APART at Overtone revision `9aa5c0061`.
