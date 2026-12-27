# Architecture review and Prelude coordination

**Historical review.** See the [current direct switch](OVERTONE.md#direct-switch-for-both-games). The findings below describe the original baseline.
Stagehand now retains Steam routes, tests [shared ownership](PARITY.md) in a
private store and runs the [single-client Proton proof](PROTON.md). Guarded discovery and bound dispatch now use the coordinated upstream commits in the normal build.

Reviewed Stagehand e73c8f6, Backline a89dfbc and its Prelude pin e6a5991.
Prelude cd4310c has the same library sources. The product baseline is Overtone
9aa5c0061. The PRELUDE session agreed with this division of responsibilities.
The changes below are proposals. Stagehand currently offers game previews and a
[standalone MCP pilot](PRODUCTS.md).

**Keep one deployment owner per physical installation. Preserve every launch option.**
The same installation can have several routes, prefixes and product users.
External placement changes where the runtime lives. The runner must still make
the files visible, the client must load them and graphics tools must coexist.

## Findings in priority order

### 1. Bind approval to the actual launch before adding Play

Backline checks installation, prefix and launch validity in
[handoff.rs](https://github.com/tonewright/backline/blob/a89dfbc/src/handoff.rs#L190).
Its [activation authorization](https://github.com/tonewright/backline/blob/a89dfbc/src/activation.rs#L40)
binds the deployment plan, declared profile and activation manifest. The launcher
constructs a separate Prelude command.

In a Windows scratch store I reserved the external Example bundle with a profile
containing `--reviewed`. I passed the unchanged profile and a Windows launch with
`--different` to `begin_activation_launch`. Binding succeeded. I never called
`start`. The caller must establish that both inputs describe the same start.

Build the profile and command from one reviewed selection. Bind its versioned
fingerprint to the Backline reservation and recheck it at dispatch. Include the
target and binding IDs, root and library identities, prefix and guest account,
route and runner identity, effective game arguments, entry and wrapper coverage,
presentation mechanism and session identity, provider, ordered tool plan, release
and manifest digests. Keep raw arguments and private tokens out of reports.
Literal command-line comparison would be wrong for wrappers and Steam. Require
the runner to account for effective game options. If it cannot, keep that route
unavailable.

### 2. Split discovery identity from deployment identity

[Survey::add](../src/discovery.rs#L74) correctly groups by physical client directory.
[Steam discovery](../src/discovery.rs#L143) reduces a verified manifest to its root
and gives the folder-name fallback the same source label. Two inert app manifests
with IDs 42 and 43 pointing at one WuWa layout yielded two Prelude candidates with
distinct default prefix paths and one Stagehand candidate labelled Steam. The
result cannot recover which manifest was selected.

Keep the single installation row. Under it retain the distinct launch candidates.
Keep Prelude's validated [Candidate](https://github.com/tonewright/prelude/blob/e6a5991/src/steam.rs#L20)
in process. For JSON, return an app ID and library identity plus an explicit source
kind and prefix hint. Rediscover and revalidate the exact entry before use. A
folder hint alone cannot enable a Steam launch. Preserve recorded ordering and
explicit choice. Never register a runner's temporary view as another installation.

### 3. Establish authority before game writes or shared removal

[Game review](../src/game.rs#L115) holds the read guard and checks the registered
view. It accepts caller-supplied ownership and consumers. It can detect missing
binding IDs but cannot detect an omitted second product on the same binding.
[Discovery](../src/discovery.rs#L102) only takes a process snapshot. A launcher or
folder scan can encounter a registered path by another name.

Request a typed target and binding query, plus a physical-directory lookup and a
way to guard registered reads before candidate validation. Keep one durable
product-reference inventory coordinated with Backline. Never mirror its receipts.
The current design removes independent deployment paths. A retirement detaches a product, then an
unused binding. Only the authorized final user can request restoration through
the owner. Keep the [parity checks](PARITY.md) for all layouts.

### 4. Qualify runtime placement and graphics tool placement independently

| Runtime | Tools | Current decision |
| --- | --- | --- |
| Game-local | Game-local | Preserve current launch and tool behavior under the existing owner. Prove parity before switching. |
| External | Existing game-local | Valuable next compatibility target. Blocked by Backline v1 for occupied proxy slots. |
| External | External | Separate future qualification for the runner and each tool. |

For both WuWa and ZZZ, declaring a ReShade DXGI claim and an OptiScaler WinMM
claim produced two exclusive conflicts with the runtime. In a separate external
Example fixture, adding an inert `winmm.dll` turned a clean plan into a
`graphics_occupant` blocker, made the earlier approval stale and preserved the
file. Omitting declared claims cannot resolve the on-disk conflict.

Keep [Backline's conservative checks](https://github.com/tonewright/backline/blob/a89dfbc/src/graphics.rs#L93).
Request a versioned plan that distinguishes runtime requirements, verified existing
tools, platform-owned resources, explicitly compatible arrangements and unknown
occupants. Stagehand shows the consequences and binds the plan revision to approval.
Backline owns the conflict logic. Preserve ReShade chaining and OptiScaler's independent
loading, configuration and companions. Keep the runner's DXVK and VKD3D-Proton under
runner ownership. Hosted ReShade and generic chains need their own parity tests.

### 5. Separate a compatible offer from a deployable product set

[Catalog::choose](../crates/index/src/lib.rs#L295) accepts a runtime row with any
matching or machine-neutral artifact. A schema alone can pass. Backline checks
specific game modules and pinned payloads later. The first compatible combination
may therefore be unusable even when an older complete set exists.

Expose a read-only runtime eligibility check from the deployment owner or shared
public metadata. Include it in set selection before offering a result. Agree on a
single priority and downgrade policy across setup, CLI and Timbre. [Product acquisition](PRODUCTS.md)
now reconciles both stores when supplied, including after refusal, and binds runtime
staging to the signed sequence and digest. Distinguish
an incomplete candidate from a signature, withdrawal or replay refusal. Never retry
against an older index. Revalidate exact artifacts before staging and apply.

The [MCP transaction](../src/products.rs) checks one binary against a caller's
snapshot of contracts, consumers and accepted sequences. Recomputing a plan with the
same snapshot cannot discover a newly attached consumer. Before expanding beyond the
private pilot, refresh authoritative inventory under the shared lock. Commit or
recover a whole product set under one journal. Keep deployment recovery in Backline
and library migration in the products.

## Ownership and the first proof

| Owner | Contract |
| --- | --- |
| Stagehand | Order candidates, reconcile releases, review the entire selection, coordinate product changes and reservation recovery. |
| Prelude | Validate installations and prefixes, construct routes and track process evidence. Stay independent of product and graphics policy. |
| Backline | Own targets, receipts, bundles, graphics plans, restoration, reservations and the authoritative launch history. |
| Runner adapter | Report readiness, effective options, provider, prefix session, visibility, wrapper coverage and cleanup. |
| Overtone and Fundamental | Confirm runtime initialization and the expected graphics provider and companions. Keep settings with their current owner. |
| Timbre and other callers | Present choices and consequences, supply transport, consent and platform prompts. |

Start with an **inert ZZZ-shaped non-Steam Proton fixture**. Use one physical
installation, a separate immutable bundle, an existing disposable prefix and a
cooperating test client. Verify companion resolution, explicit client confirmation
and zero writes inside the physical installation. Reject changed runner, prefix,
presentation, arguments or tool plan. Test cancellation before dispatch and lost
replies after dispatch. A process observation proves activity only.

Release read guards before reserving. Keep the token private, bind once and use
Backline's observation path throughout. A wrapper exit or timeout cannot clear an
unknown session. Do not retry a possibly dispatched launch. Never fall back to
game-local writes. Keep prefix-only disabled. Switching placements requires its
own reviewed transition.

Then exercise a WuWa starter and eventual client, Steam-managed options, multiple
bindings, existing graphics tools and unsupported Windows routes separately.
External placement may require using the cooperating launcher every time. Make
that tradeoff visible before approval.

The probes above ran on Windows with inert files. They did not exercise a live
game, Proton, real graphics tools or runtime initialization. None of those routes
is qualified by this review.
