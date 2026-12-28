# Contributing to Stagehand

Use Rust 1.95.0 and a native linker. The workspace builds without a product
checkout, game, signing credentials or installed mod manager. Cargo fetches
[Backline and Prelude](NOTICES.md) on the first build.

## Run the checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo doc --locked --workspace --no-deps
```

The tests compile the README’s Rust example. Run the [CLI examples](docs/INTEGRATION.md#fixtures)
one at a time after the workspace tests. A running example client can make
a second fixture appear busy. On WSL use the native Linux filesystem.

## Test installation changes

Use disposable directories and inert files. Never point a test at a player’s
installation, profile or library. For changes to deployment or recovery,
cover stale approval and preservation of originals as well as success.

- [Deployment lifecycle](docs/LIFECYCLE.md) covers upgrades, interruption and rollback.
- [Signed runtime fixtures](docs/ONE-WAY-IN.md#reproduction) cover both supported games.
- [Proton fixtures](docs/PROTON.md) cover a fresh prefix and a delayed client.
- [Release checks](docs/RELEASE.md) cover the distributable archives.

State which platforms and fixtures you tested. Keep product UI and signing
credentials outside this repository.
