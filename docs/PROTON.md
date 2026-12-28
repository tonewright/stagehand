# Single-client and delayed-client Proton proofs

For the public runner interface see [Proton-Anime and other runners](INTEGRATION.md#proton-anime-and-other-runners).
The tests below exercise process and prefix behavior separately.

This test exercises a ZZZ-shaped launch with one Windows executable in the
installation root and the required `-force-d3d12` argument. Two fixtures keep the
trust boundary explicit.

- The real ZZZ catalog entry checks an inert `ZenlessZoneZero.exe` and guest
  paths under a Backline read guard. Registration alone remains blocked.
- The process test uses Backline's Example target, a cooperating Windows PE
  named `Backline-Example.exe` and the built-in external text releases.
  No game signature or deployment rule is bypassed. The game directory is a
  read-only mount. The separately mounted scratch volume holds the prefix,
  bundle, inventory and client reply.

## WuWa handoff

The [handoff tests](../tests/fixtures/handoff.rs) split layout and deployment
evidence into two runs. Backline's Example catalog recognizes only
`Backline-Example.exe`. Its target description stays unchanged.

1. Prelude uses the WuWa catalog with an inert `Wuthering Waves.exe` and
   `Client/Binaries/Win64/Client-Win64-Shipping.exe`. The client checks
   `-dx12 -krqlv=sd fixture`. A file signal holds the starter until the
   test observes it. The starter can exit with no client, exit with code
   37, overlap the client or delegate to a separate relay. The relay waits
   for another signal so the test observes a gap of several polls with
   neither image visible. A visible starter counts as activity. Only the
   distinct client establishes a handoff. Both missing-client cases stay
   unknown. When the client exits first the starter still blocks idle.
2. The same fixture binary runs as `FixtureStarter.exe` outside the Example
   game directory. It starts the gated relay, which starts the registered
   Example client. The adapter passes `-dx12` and a label. Texture tier
   validation belongs to the WuWa test above. Backline owns the observation
   history. Competing starts, upgrades, repairs and removal stay blocked
   through the gap and while the client runs. The test also
   checks the discovery lease. The client confirms the active bundle after
   install, upgrade, rollback and repair. During `demo-2` the local session
   is dropped after a client sighting. A fresh store uses the in-memory
   correlation and persisted sighting to observe exit. Replay fails.

A combined deployment test with distinct catalog images would need a fixed
inert Backline entry. See the [lifecycle suite](LIFECYCLE.md) for process
interruption, shared retirement and preservation.

## Approval and observation

The [pilot](../src/pilot/proton.rs) accepts one label and rejects all tool claims.
It owns the command and validates direct starts against ZZZ requirements.
A versioned digest covers the product
and deployment review, physical runner and client identities and hashes, prefix
identity, presentation including any starter and relay, profile, activation including release and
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

## Ordinary Linux tests alongside other worktrees

An inert client running in a different fixture can make a matching game
appear busy. Keep the activity check. On a Linux host with bubblewrap,
run the ordinary suite from the workspace root with a populated Cargo cache,
the native Linux toolchain on PATH and Cargo output under `target`.

```sh
mkdir -p target
bwrap --ro-bind / / --dev /dev --proc /proc --bind "$PWD/target" "$PWD/target" \
  --tmpfs /tmp --unshare-net --unshare-pid --die-with-parent --chdir "$PWD" \
  cargo test --offline --locked --workspace
```

This isolates process observation for tests. A real launcher must retain
visibility of the processes using the installation.

## Run the isolated proof

The normal Rust tests need no Proton installation. The ignored process tests
require a Linux host with bubblewrap user namespaces, Xvfb, xauth, Python 3.10+ and
a compatible UMU-Proton distribution. Tested on Ubuntu 24.04 under WSL with an
x64 Windows MSVC Rust client. From the project root on Windows build the inert
executables in a fresh `target/handoff-pe` directory.

```powershell
./tests/fixtures/build.ps1
```

Run the pilot from the same absolute checkout path used at compile time.
The test checks that path before interacting with the scratch prefix.
The pinned runner's x86_64 `ntdll.so` requires glibc 2.38. The Ubuntu
22.04 WSL fixture passed the Linux CLI checks but failed during Proton
prefix initialization with glibc 2.35. Use Ubuntu 24.04 for this proof.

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

For both game-local manager workflows in the same freshly initialized
UMU prefix, also supply the detached [signed fixture](ONE-WAY-IN.md#reproduction).
Build the Linux CLI with `cargo build --locked --offline`, then run
`bash tests/fixtures/proton.sh "$PILOT_BINARY" --manager`. The wrapper
mounts the signed inputs read-only and runs install, unchanged update,
repair and removal on two inert layouts. No game or signed DLL runs.
The two ignored pilot tests require this wrapper and should be excluded
from ordinary `--include-ignored` runs.

This fixture skips the Steam client, the UMU frontend and any container runtime
they might select. Proton reported a missing `amdxcffx64.dll` during prefix
setup. The inert client completed successfully. Real graphics providers,
ReShade, OptiScaler, game initialization, publisher launchers, Windows dispatch and live
prefixes remain unqualified. There is no automatic fallback or CLI launch.

## Integrated interfaces

The normal build uses the locked Backline and Prelude revisions. The read-only
activation preview lets Stagehand build the final command with the actual
guest bundle path before reserving it. Use the same locked build for the
workspace suite and the isolated process tests.

- `discover_guarded` acquires a Backline survey lease, looks up canonical
  candidates before Prelude checks their files and keeps registered binding
  leases through grouping. Registered review checks the typed registration.
- The pilot previews activation under a read guard, builds a command with an
  independent challenge, releases the guard, reserves that specific command
  and compares the complete returned activation with the preview. It consumes
  the hold only through the bound API. The integration test also rejects a
  changed command, an unbound dispatch and discovery during a held start.

The [direct switch](OVERTONE.md#direct-switch-for-both-games) applies to
both games. The process handoff above concerns observing a delayed client.
