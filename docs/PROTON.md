# Single-client Proton proof

This test exercises a ZZZ-shaped launch with one Windows executable in the
installation root and the required `-force-d3d12` argument. Two fixtures keep the
trust boundary explicit.

- The real ZZZ catalog entry checks an inert `ZenlessZoneZero.exe` and guest
  paths under a Backline read guard. Registration alone remains blocked.
- The process test uses Backline's Example target, a cooperating Windows PE
  named `Backline-Example.exe` and the built-in external `demo-1` text release.
  No game signature or deployment rule is bypassed. The game directory is a
  read-only mount. The separately mounted scratch volume holds the prefix,
  bundle, inventory and client reply.

## Approval and observation

The [pilot](../src/pilot/proton.rs) accepts one label and rejects all tool claims.
It owns the command, validates the effective tokens against ZZZ requirements and
passes exactly those tokens to the client. A versioned digest covers the product
and deployment review, physical runner and client identities and hashes, prefix
identity, single-client presentation, profile, activation including release and
manifest, and a fresh random challenge and reply location. Raw arguments and
reservation capabilities stay out of the approval report. The host supplies a
trusted, fixed environment and a verified runner distribution. The adapter
rechecks the launcher file, not the entire distribution.

Before dispatch, changing the approval, arguments, tools, runner, client, prefix
or drive mappings prevents a start. Backline checks the current bundle and
authorization. Cancelling or dropping an unused preparation attempts cancellation.
A sent hold survives a lost reply. A timeout or launcher exit alone never clears
it. Only reconcile a specific outstanding hold after independently stopping or
ruling out the outstanding launch. The simulated loss test uses a program that
cannot start the client.

Backline observes the Prelude session through Running and Idle. Independently,
the test client reads the external companion and manifest through the guest path.
Stagehand checks the fresh challenge, label, companion bytes and manifest SHA-256,
and rejects a modified reply. This protocol assumes a cooperating test client.
It proves file visibility and argument delivery. It supplies no evidence of
graphics initialization or authentic game code running.

## Run the isolated proof

The normal Rust tests need no Proton installation. The ignored process test
requires a Linux host with bubblewrap user namespaces, Xvfb, xauth, Python 3 and
a compatible UMU-Proton distribution. Tested on Ubuntu 24.04 under WSL with an
x64 Windows MSVC Rust client. From the project root on Windows build the inert
client in a fresh directory, keeping just the executable there.

```powershell
New-Item -ItemType Directory -Path target/fixture-game
rustc --edition 2024 tests/fixtures/client.rs -C strip=debuginfo -o target/fixture-game/Backline-Example.exe
```

Supply the trusted `UMU-Proton-11.0-2e-x86_64.tar.gz` archive locally as
`target/umu-proton.tar.gz`. The [wrapper](../tests/fixtures/proton.sh) verifies
its pinned SHA-256, creates private mounts and PID and network namespaces,
initializes a fresh prefix, and uses the distribution's non-Steam launcher
directly. It does not install a runner. On Linux use the absolute path of
the test executable printed by the first command as the argument to the second.

```sh
cargo test --locked --test pilot --no-run
bash tests/fixtures/proton.sh "$PILOT_BINARY"
```

This fixture skips the Steam client, the UMU frontend and any container runtime
they might select. Proton reported a missing `amdxcffx64.dll` during prefix
setup. The inert client completed successfully. Real graphics providers,
ReShade, OptiScaler, game initialization, wrappers, Windows dispatch and live
prefixes remain unqualified. There is no automatic fallback or CLI launch.

## Coordinated development interfaces

The standalone build uses Backline a89dfbc and Prelude e6a5991. Stagehand keeps
the launch private and checks it locally. Those pins cannot independently bind
a custom command to a reservation or guard discovery before validation.

An optional integration build tested Prelude c60439d and the in-progress
Backline activation-binding tree based on a89dfbc. The PRELUDE session added
a guarded activation preview to resolve the ordering dependency between
knowing the guest bundle path and reserving the final command. Use matching
read-only checkouts to reproduce the integration on Linux.

```sh
python3 -B tests/fixtures/upstream.py "$PRELUDE" "$BACKLINE"
cargo test --manifest-path target/upstream/Cargo.toml --test pilot
bash tests/fixtures/proton.sh "$UPSTREAM_PILOT_BINARY" upstream
```

The generator puts temporary manifests and a build script in `target/upstream`.
Only that test build enables `stagehand_next`. It reads the local libraries
directly. It leaves the normal dependency pins and lockfile alone.

- `discover_guarded` acquires a Backline survey lease, looks up canonical
  candidates before Prelude checks their files and keeps registered binding
  leases through grouping. Registered review checks the typed registration.
- The pilot previews activation under a read guard, builds a command with an
  independent challenge, releases the guard, reserves that specific command
  and compares the complete returned activation with the preview. It consumes
  the hold only through the bound API. The integration test also rejects a
  changed command, an unbound dispatch and discovery during a held start.

Once both upstream revisions are available to standalone consumers, pin them,
remove the temporary build switch and the older reservation path, and repeat
the Windows and Linux fixture suites before allowing production integration.
Keep all existing writers with their current owner until a coordinated transfer
and recovery protocol is tested. See [ownership limits](PARITY.md).
