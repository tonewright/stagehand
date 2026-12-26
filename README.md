# Stagehand

Stagehand coordinates installation, updates, rollback, recovery and removal for Overtone and Timbre.

The design calls for a Rust library and a small command-line program that can run during setup or removal without either application installed. Prelude discovers and starts games. Backline owns deployment and restoration for each migrated game directory. Stagehand selects compatible product releases and coordinates those operations.

## Status

Initial development. Use disposable fixtures only. No live installation has been migrated.

## Design

The initial boundaries and migration checks are in Overtone's `docs/INSTALL-OWNER.md` and `docs/TIMBRE-APART.md` at commit `9aa5c0061`. Stagehand must build independently of that checkout.
