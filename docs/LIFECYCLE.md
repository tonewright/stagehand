# Disposable deployment lifecycle

Run `cargo test --locked --test lifecycle` on Windows or Linux. The
[test fixture](../tests/lifecycle.rs) creates a fresh directory under the
workspace's `target/` for each case. Linux needs a filesystem that supports
Wine drive symlinks. The Linux tests map only the fixture into the guest.
No actual runner, game, product checkout, credentials or downloads are needed.

Stagehand reviews each target. Backline owns the registration, files, release
selection on disk and final restoration. The tests compare the deployment
revision in the review with Backline's plan, apply through Backline and read
the receipt again after reopening. A fresh registration and a damaged runtime
retain their Stagehand blockers. Only the fixture owner provisions and repairs
those copies.

## Cases

- Install the external Example release `demo-1`, upgrade to `demo-2` and return
  to `demo-1`. Recheck manifest bytes, SHA-256, companion bytes and binding
  through an activation reservation at each step. A reservation blocks removal.
  Cancel unused starts. Even after returning to the same version, stale
  retirement and collection approvals must fail.
- Edit the managed companion. Reject the old plan and prevent activation.
  Repair into a different directory and preserve the edited bytes through
  retirement and explicit collection. Recheck originals, settings, library,
  profile and archive sentinels.
- Attach a second product in the review input. Reject stale retirement and
  show only product detachment. On Linux, attach a second disposable prefix
  through Backline and prove that the first binding can retire while the
  surviving binding still selects the same runtime.
- For game-local placement, borrow an existing identical text file, reject an
  upgrade that would replace it and keep it through removal and unregister.
- Cancel staging, then stop a child updater during publication. Reopen,
  recover twice and verify that the previous selection remains active and
  only the incomplete copy is collectible. Retry with a fresh review and
  exit after commit before sending the report. Confirm the committed
  revision from the receipt and refuse replay.

## Limits

Example uses built-in inert text releases. The one-file fixture exposes a
progress callback before the artifact copy. The process exits cover that
boundary and a lost response after commit. Other boundaries, power loss,
compiler restoration, real graphics initialization and full product-set
transactions remain unverified. These tests use advisory product inputs.
The [private ownership pilot](PARITY.md) separately checks durable reference
changes. See [Proton execution](PROTON.md) for client confirmation and
[product transactions](PRODUCTS.md) for signed catalog and MCP tests.
