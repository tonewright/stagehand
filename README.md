<h1 align="center">Stagehand</h1>

<p align="center">Install, update and remove Overtone from a mod manager.</p>

<p align="center">
  <a href="https://github.com/tonewright/stagehand/actions/workflows/check.yml"><img src="https://github.com/tonewright/stagehand/actions/workflows/check.yml/badge.svg?branch=main&amp;event=push" alt="Check Stagehand"></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20Linux-x64-d9c08a?labelColor=161920" alt="Windows and Linux x64">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-1.95%2B-d9c08a?labelColor=161920" alt="Rust 1.95 or later"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-d9c08a?labelColor=161920" alt="GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="#try-it-without-a-game">Try it</a> ·
  <a href="#command-line">Command line</a> ·
  <a href="#rust-library">Rust library</a> ·
  <a href="#guides">Guides</a>
</p>

Stagehand is a Rust library and JSON CLI for **Wuthering Waves** and
**Zenless Zone Zero**. On Linux, run Stagehand on the host and supply the
game’s existing Proton prefix.

Give Stagehand the game directory and mod library. It verifies the signed
release, previews the file changes and checks them again before applying.
Your manager decides when to ask for approval. Your launcher starts the game.

## Try it without a game

From the source directory, build with Rust 1.95 and a native linker.
Run the [deployment example](examples/integration.py) with Python 3.10 or later.

```sh
cargo build --locked
python3 -B examples/integration.py target/debug/stagehand deploy
```

On Windows use `python` and append `.exe` to the executable path.
The example installs a text file in a temporary directory, removes it and
checks that the library is intact. Expect `deploy passed`.

## Command line

Run `stagehand integration` as the player. Send one JSON object on stdin,
close the stream and read one reply from stdout. This request lists the
available games and operations without changing any files.

```json
{"version":1,"manager":"org.example.manager","request":{"command":"capabilities"}}
```

Check for `workflow: 1` in the result. To [install a runtime](docs/MANAGER-API.md#json-cli),
preview the change and send back the approved revision. After a lost reply,
[check status](docs/MANAGER-API.md#after-an-interruption) before doing anything else.

The CLI works from any language. [Python](examples/stagehand.py) is a reference example.

## Rust library

Add the Stagehand source directory to your project with
`cargo add stagehand --path ../stagehand`. [Create a manager](docs/MANAGER-API.md#rust-api)
for the selected game. Pass an approval callback or `|_| true` for unattended use.

```rust
use stagehand::manager::{Input, Manager, Plan, Task};
use std::path::PathBuf;

fn install(manager: &Manager, library: PathBuf, approve: impl FnOnce(&Plan) -> bool)
    -> stagehand::backline::Result<()>
{
    let task = Task::Install {
        source: Input::Official,
        version: None,
        library: Some(library),
    };
    manager.run(task, approve)?;
    Ok(())
}
```

Use [one manager per game directory](docs/INTEGRATION.md). Stagehand
refuses to take over another manager’s installation. Removing the runtime
restores originals and preserves borrowed files and the mod library.

## Guides

| Task | Guide |
| --- | --- |
| Install, update, repair or recover a signed runtime | [Manager API](docs/MANAGER-API.md) |
| Discover installations and inspect a plan | [Read-only commands](docs/INSPECTION.md) |
| Continue a launch through an existing runner | [Runner protocol](docs/INTEGRATION.md#proton-anime-and-other-runners) |
| Share an installation between Overtone and Timbre | [Native bindings](docs/OVERTONE.md#shared-native-bindings) |
| Coordinate application updates and rollback | [Product transactions](docs/PRODUCTS.md) |

## Project

[Checks](.github/workflows/check.yml) · [Contributing](CONTRIBUTING.md) ·
[Security](SECURITY.md) · [Changelog](CHANGELOG.md) · [Notices](NOTICES.md)

Licensed under [GPL-3.0-or-later](LICENSE). Overtone runtime files ship separately.
