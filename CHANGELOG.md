# Stagehand 0.1.0

Stagehand lets a manager install the signed Overtone runtime for Wuthering
Waves or Zenless Zone Zero without starting the game. It runs on Windows
x64 and Linux x64. On Linux, supply an existing Proton prefix and guest user.

## Interfaces

- Rust hosts can use the library directly. Mod managers can run the
  `stagehand integration` CLI and exchange one version 1 JSON request per process.
- Use `stagehand --version` for diagnostics. To check supported operations,
  send the following request to `stagehand integration` on stdin and close it.

```json
{"version":1,"manager":"org.example.manager","request":{"command":"capabilities"}}
```

- Check for `workflow: 1` in the result. The manager can preview an install,
  choose whether to prompt and apply the exact revision. Signed downloads
  and offline imports use the same release checks.
- Update, repair, recovery and removal use the same registration. After a
  missing reply, check status before acting. Never replay a lost write or
  launch request.

## Scope

Stagehand is licensed under GPL-3.0-or-later. This build uses Backline
0.2.0 and Prelude 0.1.0. Update all writers sharing
the user store before enabling format 3 development receipts. Existing
signed receipts and registration IDs retain their meaning.

Use one manager per directory. Fresh game-local installations use Standalone
(ONE-WAY-IN). Stagehand refuses occupied runtime slots and preserves borrowed
files, originals and libraries. It cannot adopt an existing product binding.
The CLI accepts signed runtimes only. The native development workflow needs
an independently trusted host.

Python is optional. The source examples illustrate the JSON protocol and
have no separate package or version. See docs/MANAGER-API.md and
docs/INTEGRATION.md in the matching source tree.

Test coverage uses disposable fixtures. Live gameplay, launcher compatibility,
upgrades between distinct eligible signed releases and production platform
installers remain unqualified.

## Since 0.1.0

- `products::Request::whole` moves every product in place together and pins no
  contract, so a release that moves one can be chosen. `Request::preview`
  answers what it would choose from the catalog alone.
- `products::Runtime::exact` deploys the runtime a set holds after a newer one
  is published. `Runtime` holds a version and is no longer `Copy`.
- A rollback brings Backline to the current catalog before it verifies a
  different runtime.
- Backline compares only the settings contract, and only when deploying.
