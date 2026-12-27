# Windows deployment copy test

**Current behavior.** With Backline `dc16156`, a WuWa migration without
Overtone's release returns `handoff_required` even for an exact signed
copy. The Windows [ownership tests](HANDOFF.md#fixture-evidence) exercise
successful adoption and return using the actual v1 helper. The table
below records the earlier behavior for comparison.

Stagehand 0fd4902, Backline 5b8a93d and Prelude 40008b6 were tested against
two detached Overtone layouts. The current Overtone checkout was e63f42c7a.
A temporary comparison driver linked existing local fast-build libraries.
Their exact source provenance was not independently attested.

## Results

Timbre's cached signed catalog verified at sequence 68. Stagehand selected
runtime 26.1224.0. Backline independently resolved and staged that version.
The compiler matched the pinned DXC digest and the schema matched the signed
release in both snapshots. The activation DLLs did not match any release in
the cache. No displaced compiler or chain was present.

| Check | WuWa | ZZZ |
| --- | --- | --- |
| Captured files | Compiler, schema, D3D12, DXGI, version | Compiler, schema, D3D12 |
| Direct adoption | Blocked on D3D12 and DXGI. Optional version slot left alone. | Blocked on D3D12 |
| Original owner's removal | Five files removed | Three files removed |
| Exact signed migration after clean placement | Adopted D3D12, DXGI and version | Adopted only the D3D12 runtime |
| Removal after adoption | Three modules removed | One module removed |
| Handback to original owner | Five original hashes restored | Three original hashes restored |
| Removal after fresh Backline install | No deployed files remained | No deployed files remained |

A separate mixed ZZZ copy included WuWa's original Overtone DXGI and startup
modules. Backline refused DXGI. The original owner's ZZZ placement recognized
and removed both Overtone modules, then placed the standalone D3D12 runtime.
This does not allow deleting arbitrary third-party proxies.

## What rollback means here

- An interrupted removal restored the pre-operation bytes. A new review
  succeeded after recovery. Replaying a completed migration failed.
- The previous signed runtime, 26.1223.0, used description contract 97.
  This Backline build requires 98. It refused the downgrade without mutations.
- For ownership rollback, Backline restored and unregistered first. The
  matching compiler and schema were borrowed and stayed in place. The
  original owner received only those detached files and the saved build.
  Replaying its placement in memory reproduced both original file sets.
  No private build was accepted as a signed release.
- The original owner's in-memory copy optimization skipped two equal-size
  WuWa files with identical synthetic timestamps in a preliminary in-place
  replacement. That run was excluded from adoption. Clean placement passed
  full content checks. This result alone says nothing about actual file times.

## Reproducing the opt-in check

The [test](../tests/copied_install.rs) only reads prepared inputs under
`target/copy-review`. It creates independent private roots with inert game
executables, local libraries and isolated Backline stores. It never invokes a
copied module. The ordinary workspace tests require no captured files.

1. Prepare detached `baseline/{wuwa,zzz}` directories with just the slots
   listed above. Check idle activity and reject links during capture. Keep
   profiles, game executables, other game data and user libraries out.
2. In `signed/` provide the exact index bytes as `index.toml`, the detached hex
   signature as `index.toml.sig`, the verified module assets named by the
   release, the schema and the pinned compiler. Stop if the catalog is expired
   or inconsistent with a trusted floor.
3. Separately use the original owner's `deploy::remove` and `deploy::place`
   with `Io::memory`, inert starter and client paths, and its own install
   tables. Save slot-only outputs in `removed/{wuwa,zzz}` and
   `clean/{wuwa,zzz}`. Put the mixed input described above in `mixed/zzz`.
   No legacy implementation or private binary is bundled here.
4. Run `cargo test --locked --test copied_install -- --ignored --nocapture`.
   This regression requires a v1 release for the two WuWa adoption attempts
   and checks the earlier exact-match behavior for ZZZ.
   For an independent owner comparison, setting `STAGEHAND_EXPORT_HANDBACK=1`
   preserves a fresh directory with only the borrowed ZZZ files. Use the original
   owner in memory to restore the saved build and compare every hash.
5. Check the original source again and discard private scratch files. The
   eight source names, sizes, write times and SHA-256 digests matched before
   and after this run.

This exercises deployment files only. It does not test the Timbre UI,
configuration edits outside those slots, the elevation helper, graphics
initialization, live game execution or transfer between active writers.
Keep the existing installation under its original owner.
