# Preparing Stagehand 0.1.0

The first release targets a Git revision for Rust consumers and one native
CLI archive per platform. Keep both Cargo packages private to the workspace.
The Python example stays with the source. Never bundle a runtime, game file,
signing key, local configuration, test prefix or Cargo cache.

## Before tagging

1. Agree on the repository license and include its text and required
   notices in the source and binary archives. The example headers alone
   do not establish licensing for the workspace.
2. Confirm a durable Backline revision with registration reservations,
   development origins and held registration status. Backline v0.1.0 lacks
   these APIs. Keep both dependency entries and Cargo.lock aligned.
   Verify the final pin with a fresh Cargo home and both native consumers.
3. Check both package versions, update [release notes](../CHANGELOG.md)
   and remove development-only claims only where qualification supports it.
   Require clean Windows and Linux builds of the same commit.

## Test the candidate

Use Rust 1.95.0. Run the [workspace checks](../.github/workflows/check.yml)
including the release build and all three disposable CLI examples. A fresh
`cargo fetch --locked` followed by `cargo build --frozen --release` should
work without local path overrides or sibling checkouts.

Run the following separately on disposable machines or isolated fixtures.
They need private or externally supplied inputs and are excluded from CI.

- Use the [detached signed import](ONE-WAY-IN.md#reproduction) and run
  `cargo test --frozen --test manager --test native_wuwa --test parity -- --ignored --test-threads=1`.
  Refresh expired inputs through the signed release process. Keep expiry checks enabled.
- Run the [Windows copy check](COPY-TEST.md) and [isolated Proton test](PROTON.md)
  with `--manager`. Preserve the original pilot build path.
- Recheck [native integration](OVERTONE.md) against the final revision. Keep
  gameplay, platform setup and development enrollment claims separate.

## Check the archives

Use a fresh staging directory containing only the optimized executable,
release notes, license and notices. Make a ZIP for Windows x64 and a tar.gz
for Linux x64 with the executable bit preserved. Name each archive with the
version and target. Mark incomplete local rehearsals as previews.

Extract each archive outside the checkout. Verify `stagehand --version` and
the capability request in the release notes. Run the [manager example](MANAGER-API.md#reproduce)
and [signed CLI example](INTEGRATION.md#fixtures) against the extracted
executable. Record SHA-256 checksums of the final archives and verify them
before distribution. Keep the matching source revision available.

The check workflow performs no tagging or publishing.
