# Preparing Stagehand 0.1.0

The first release targets a Git revision for Rust consumers and one native
CLI archive per platform. Keep both Cargo packages private to the workspace.
The Python example stays with the source. Never bundle a runtime, game file,
signing key, local configuration, test prefix or Cargo cache.

## Before tagging

1. Check that both manifests declare GPL-3.0-or-later. Review [the notices](../NOTICES.md)
   and confirm the license files for new or changed dependencies.
2. Verify both native consumers against the [coordinated dependency pins](OVERTONE.md#coordinated-dependency-update).
   Check that the normal and test dependencies resolve to the same Backline
   revision and only tests enable `development-fixtures`.
3. Check both package versions, update [release notes](../CHANGELOG.md)
   and remove development-only claims only where qualification supports it.
   Require clean Windows and Linux builds of the same commit.

## Test the candidate

Use Rust 1.95.0 with a native linker and Python 3.10 or later. Run the
[workspace checks](../CONTRIBUTING.md#run-the-checks). A fresh `cargo fetch --locked`
followed by `cargo build --frozen --release` should work without local path
overrides or sibling checkouts.

Run the following separately on disposable machines or isolated fixtures.
They need private or externally supplied inputs and are excluded from CI.

- Use the [detached signed import](ONE-WAY-IN.md#reproduction) and run
  `cargo test --frozen --test manager --test native_wuwa --test parity -- --ignored --test-threads=1`.
  Refresh expired inputs through the signed release process. Keep expiry checks enabled.
- Run the [Windows copy check](COPY-TEST.md) and [isolated Proton test](PROTON.md)
  with `--manager`. Preserve the original pilot build path.
- Recheck [native integration](OVERTONE.md) against the final revision. Keep
  gameplay, platform setup and development enrollment claims separate.

## Build and check the archives

Run `python -B tools/package.py` from the same clean revision on Windows x64
and Linux x64. The [packaging script](../tools/package.py) builds the native
CLI and creates a ZIP or tar.gz under the Cargo target directory in `dist`.
It adds the license, release notes, project and dependency notices and the
Rust standard library notices. It extracts the result, checks the version,
runs the three disposable examples and prints the archive SHA-256.

Verify the capability request in the release notes. Run the
[manager example](MANAGER-API.md#reproduce) and [signed CLI example](INTEGRATION.md#fixtures)
against each extracted executable. Run examples sequentially.

Create the source archive from the same commit, including Cargo.lock and
the packaging script. From the repository root with the default Cargo target
directory, run this after packaging.

```sh
git archive --format=tar.gz --prefix=stagehand-0.1.0/ -o target/dist/stagehand-0.1.0-source.tar.gz HEAD
```

Check that the extracted source builds with `cargo build --locked --release`.
Verify the checksums in `SHA256SUMS` for all three archives. Keep the
matching source available alongside the binaries.

The check workflow performs no tagging or publishing.
