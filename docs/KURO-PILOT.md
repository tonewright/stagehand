# WuWa through Kuro

**Hold the live transfer.** The disposable Windows tests cover installation
and recovery. They cannot establish that the launcher preserves files, the
game loads a module or the user's mods draw. Keep the existing deployment
until the conditions below hold. The Stagehand JSON CLI is read-only for
this handoff. Its output cannot grant consent.

## Kuro graphics selection

The observed Kuro crash report recorded D3D12 as the renderer and
`-krqlv=uhd` on the command line. That command line contained neither
`-dx12` nor `-d3d12`. Both installed texture bundles reported 4.0.0.
Renderer evidence from a previous run cannot establish the next run's
arguments. Overtone findings 514 and 602 cover explicit DX11 and a
client that used DX11 despite the launcher's DX12 preference.

Backline `41bd7bc` keeps direct preflight strict. For an explicitly
approved external Kuro trial, a known tier with no graphics override
produces `ImplicitUnconfirmed`. A single DX12 option produces
`ExplicitDx12`. Both require fresh evidence of the renderer in the new
client. Never invent a flag, infer the tier from installed bundles or
change Kuro settings. The host must verify the selected tier with the
operator and refuse unresolved overrides or a pending update.

The [Windows regression](../tests/fixtures/adapter.rs)
`kuro_uhd_external_trial_does_not_relax_direct_launch` checks the
distinction. The disposable adapter uses implicit UHD with both bundles
at 4.0.0. This test concerns the signed Backline workflow. A private
Overtone-owned Proxy update stays with Overtone and has its own writer
qualification and consent.

## What matters for development

| Source | Treatment for the selected game |
| --- | --- |
| Ordinary Cargo, main's background builds, pooled targets | Compiling needs no enrollment. Build data alone grants no authority. Runnable outputs in reach still need disposition, including stale, unpromoted and renamed copies. |
| Runtime | Check `forte build runtime all --plan` before using the named build target. Bare build deploys. Run can deploy and start. Cargo run, sound placement and the D3D12 spike can reach direct writers. |
| Timbre | Dev selects Tauri debug. Run can select a fast ready image with custom protocol, from-checkout and simulate. Inspect all fallbacks. A default-feature receipt cannot qualify those images. Setup, uninstall and update can invoke Timbre. |
| MCP | Resolve the actual executable selected by forte, the installed bin, ready copies and any loaded or replaced images. Verified v1 MCPs can stay active. Library operations do not grant deployment rights. |
| Blender | Check the selected extension, wheel and child programs. The reviewed authoring surface has no game deployment command. An extension invoking a writer inherits that route. A different extension version alone is no reason to stop Blender. |
| Published tools | Verify the selected helper, CLI and every other reachable writer or companion using the [existing evidence](QUALIFICATION.md). Honor each applicable signed contract. Never equate product versions, trust an installer for its extracted executable, or promote a copied receipt. |

Git enumerates current worktrees. It cannot enumerate a detached surviving
copy or predict what a future shell will run. Neither polling nor a Cargo
filename establishes that an old executable is safe. Treat a candidate's
role as a hint until qualified. A cache entry can be the very program
selected by a developer command. Build scripts and harnesses under the
same user may also run arbitrary code. An unknown image blocks this
handoff, without denying authoring or compilation.

The smallest enforceable separation is an existing OS access boundary.
For example, build and run unreviewed development jobs in an environment
without write access to this game, its deployed files, stores or trusted
publication state, and without a route to dispatch a writable host process.
Keep their runnable caches inaccessible to the game-side account throughout
ownership. Record the effective access restrictions, principals, physical
scope and lifetime with the review. Check all remaining accessible paths.
A different working directory, a voluntary command convention, a scan or
a new account that can still run the old binaries is insufficient. No
such separation was established on the inspected desktop. There is no
exclusion flag in Stagehand.

## One durable publication authority

Only after an owner selects a trusted build principal, stable checkout
and private parent, review that checkout and the builder. Keep the parent
outside source trees and protected against modification, key disclosure
and rollback. Use a separate principal if other build code is untrusted.
The published guard floor is `8ada36306c35f863e1bd4022c6d7d76576d3fad7`.
From the trusted checkout with the pinned Rust toolchain, Node 22.18 and
frozen dependencies, initialize a new child of that protected parent once.

```powershell
$env:OVERTONE_WRITER_HOME = Join-Path $privateParent 'wuwa'
node tools/overtone/writer.ts init $env:OVERTONE_WRITER_HOME
$builder = Join-Path $env:OVERTONE_WRITER_HOME 'overtone/writer.ts'
node $builder source
```

Independently verify and pin the canonical checkout, home, builder digest,
Ed25519 SPKI and exact trimmed `rustc -vV` with LF separators. Use
[the existing policy](QUALIFICATION.md#authority-and-inventory) with a new
positive revision, dev profile, clean source and empty default feature
lists for `overtone-handoff` and only the other needed programs. Preserve
existing release floors and policy. Never reuse a test key or import the
builder's own policy as authorization. Review the tree digest independently
each time, including guard ancestry, features, dependencies and build code.

```powershell
node $builder build dev overtone-handoff $reviewedTree
node $builder check dev overtone-handoff
```

`forte build writers` previews source. Its build form takes the bin,
reviewed tree and explicit profile. Publish additional roles only when
needed. The pilot requires the helper. A CLI is useful for the refusal
test. Do not install Timbre for this purpose. Existing MCPs need evidence
for their actual loaded generation or effective isolation. One authority
can serve several profiles and successive reviews. Ordinary worktrees
need no keys. Revoke a lost key or reused publication checkout and
invalidate outstanding approvals. A byte-identical new publication still
requires fresh approval.

For a new protected profile, use the [first enrollment review](QUALIFICATION.md#authority-and-inventory)
once. This is separate from changing the game. A successful enrollment
can still leave other accessible writers unresolved.

## First approved test

1. Recheck the selected physical directory, client and starter. Confirm
   the intended Kuro launcher and normal user access. Exclude active games,
   pending updates, graphics chains, conflicting bindings, alternate stores
   and inventory changes. Reopen the current signed index with every
   applicable floor, expiry, withdrawal, platform and contract check. Verify
   the runtime payload and the compiled mod format independently.
2. Under trusted host coordination refresh the complete inventory, including
   loaded process provenance, indirect launches and caches. Recheck selection
   and approvals at every boundary. Present each exact proposal separately.
   Do not hold game locks over consent. Save the private baseline and verify
   recovery space before allowing the first write.
3. If the folder has no binding, separately review and register it with
   Backline after verifying discovery and inventory. Use
   [`Proxy::stage_for_standalone`](HANDOFF.md#order-of-operations) with
   the selected binding and current Kuro route before requesting release. Verify both
   signed variants, the runtime profile and the selected texture tier.
   For the rehearsed private build, approve Overtone `restore`, explicitly
   leaving the compiler of uncertain origin. Require recoverable saved
   files and config. At `released` review Backline `install` for signed
   Proxy. Confirm `taken`, Overtone nonwritable, one owner, signed file
   hashes and no drift. A changed baseline requires a new plan.
4. To play Standalone first, use signed Proxy only as the rollback point.
   Recheck both variants. Review and approve the migration separately. Verify
   the full signed D3D12 runtime, absence of the Proxy DLLs and availability
   of the saved Proxy. Confirm the effective Kuro graphics and texture tier
   arguments. Use the [manual start handoff](HANDOFF.md#manual-standalone-start)
   and press Play once in Kuro. Do not start a second client through Prelude.
5. Check the new client PID and module paths against the reviewed files.
   Require a fresh per-game log for that PID, expected build and D3D12
   initialization, nonzero mod draws in a known scene, correct visible
   mods, faces, HDR and stable gameplay. Check a read-only MCP/library
   operation and an ordinary authoring action away from game files. Recheck
   custody, file hashes and config after exit. A crash in a previous private
   build makes it unsuitable as a known-good gameplay baseline. Compare
   against signed Proxy separately if needed. Returning the original bytes
   restores the original behavior, including any defect.

## Stop and return

- If Kuro fails, the runtime is absent, rendering is wrong or mods do
  not draw, do not click Play again. Retain the log and launcher evidence.
  Wait for confirmed idle and resolve any pending start. Reinspect both
  owners and files before requesting a recovery action.
- Reconcile any started operation using the persisted approval and matching
  revision. Replay a lost helper answer idempotently. Recover Overtone
  `releasing` or `returning` with that review. Undo an interrupted Backline
  claim or migration with its matching checkpoint. Do not clear records.
- From Standalone, review layout rollback to the signed Proxy. This leaves
  Backline in charge. For the original private build, review Backline
  removal of its managed files, check the released state, then separately
  approve Overtone `take_back(saved)`. From an already released state with
  no Backline claim, proceed directly to the return review. Confirm
  `returned`, writable, six baseline digests and intact user data. Do not
  unregister the returned folder.
- If the launcher changed files or replaced the directory, stop automatic
  recovery. Preserve unexpected files, stores, originals and saved bytes.
  Resolve identity and drift with the owner before any reviewed repair.
  Never force a restore over unknown files or substitute `as_it_is` for a
  failed saved return.

## Coordination

**Overtone** should keep named compile-only targets available and document
or expose the exact selected program, feature set and fallbacks for any
deployment-capable forte route. If normal Timbre dev or ready images must
deploy during this pilot, provide a reviewed publication path for those
actual configurations or route deployment through a qualified writer.
Test both the selected and stale fallback paths against a disposable
Backline-owned folder. A default builder receipt cannot cover a Tauri
feature variant. No change to release signing or a new compatibility list
is needed.

**Stagehand host** needs a protected approval surface and evidence for the
actual execution boundary before live use. The diagnostic reports visible
paths. It does not enforce isolation or lock arbitrary shell launches.
**Backline** provides the external trial reservation and dispatch. See
the [integration procedure](HANDOFF.md#manual-standalone-start).
**Prelude** remains responsible for observation. Use the same snapshot
for status, distinguish the wrapper from the client and verify the
actual PID and executable separately. A process name or DLL load alone
does not establish D3D12 initialization or a successful draw.
