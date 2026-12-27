# A high-level API for mod managers

Design proposal. The Python below illustrates the intended interface. The
existing integration protocol on `feature/integration-cli` at `9e75919`
still requires separate registration, settings and deployment requests.

## One installation, optional confirmation

Stagehand plans the exact changes. The manager decides whether to show
them to the player. It can run unattended or use its existing Install
button without asking the player twice.

```python
stage = Stagehand(manager="org.example.manager")
game = stage.game("wuwa", root=game_directory)
release = stage.release(download_directory)

result = game.install(source=release, library=mods_directory, confirm=False)
```

A manager with its own UI can supply a function that receives the complete
plan and returns a decision. Stagehand never opens a dialog.

```python
result = game.install(source=release, library=mods_directory, confirm=show_review)
```

A manager that separates preview and execution can keep the plan as data.

```python
plan = game.plan_install(source=release, library=mods_directory)
if plan.ready and plan.changed and policy.accepts(plan):
    result = plan.apply()
```

These are alternatives. After showing a preview, apply that specific plan.
Calling `install` again requests a new one.

- Pass `confirm=False` to apply a ready change without prompting. For
  interactive use, pass a callback. Stagehand calls it once for a ready
  change and proceeds only if it returns `True`. A missing policy, a
  callback returning `False` or a callback error never authorizes a write.
- The same choice applies to update, repair, path configuration and
  removal. Status and preview never require confirmation. Ready plans
  with no changes return unchanged without prompting.
- The manager controls this policy. A mod, package or release manifest
  cannot set it. Skipping a prompt grants no extra authority.

## What stays inside Stagehand

Use one Rust implementation for the CLI and bindings. The binding can
call plan and apply back to back when confirmation is disabled. A JSON
client can do the same with the returned revision. There is no need for
a persistent helper, a second deployment engine or a force flag.

1. Resolve an explicit root or a user-selected discovery result. Require
   the actual environment, including the prefix and guest user on Proton.
   Stop on ambiguity. Check the physical client directory and the manager's
   binding in the shared user store.
2. Select the newest compatible eligible runtime in the supplied signed
   catalog unless the caller pins a version. Verify the exact game
   payload through Backline. The manager supplies local files and handles
   missing downloads. Catalog acceptance may advance the stored floor.
   No implicit network access or silent substitution of a pinned release.
3. Preview registration, affected bindings, runtime-visible paths and
   file changes together. Include the old and proposed Install and Library
   values, any Organize reset, borrowed files and originals to preserve.
   Omitted library means keep the existing value. If none is usable,
   return a request for a library. Only an explicit path authorizes a
   preference change. Never move or delete the library.
4. Bind the plan to the manager, selection, directory identity, catalog,
   release, settings and file evidence. Release guards while waiting for
   a callback. Reopen and revalidate before each write. Use existing
   Backline revisions and Stagehand checkpoints. Verify the result.
   A changed plan stops even in unattended mode. Never silently approve
   a replacement plan.

## Lifecycle boundaries

`game.status()` distinguishes a clean slot, this manager's binding, an
existing binding it cannot manage, an unowned occupant and pending work.
Report an owner only when known. A matching DLL alone confers no ownership.

Installation selects ONE-WAY-IN. Update targets an existing managed
installation. Repair restores missing owned files. Removal restores
originals and preserves borrowed files and preferences. Each is a distinct
request. None takes over another writer, launches a game, or silently
switches to repair, removal or recovery.

If the manager loses a reply, inspect the saved state. Report completed
steps and any outstanding work. Reconcile only the matching checkpoint.
Recovery that changes files is a separate operation and can use the same
manager-controlled confirmation policy. Never replay a write or clear an
unresolved launch hold to make an install succeed.

## First implementation milestone

Backline currently previews settings and deployment on a registered
installation. Add a preview for a fresh selection before promising one
combined review. Compare the reviewed effects again when registration
creates the real binding ID. A single review covers multiple writes and
does not make them atomic. Preserve partial progress on interruption.

Prove the following on disposable WuWa and ZZZ fixtures before exposing
the high-level API.

| Case | Expected result |
| --- | --- |
| Callback accepts vs. unattended | Same planned effects, installed bytes, ownership and recovery protections |
| Callback declines or fails | No registration, preference edit or deployment |
| No change | No callback or deployment write |
| Library, directory, catalog or file changes before apply | Stale result, no automatic replan |
| Other manager, occupied slot or active game | Same refusal under both policies |
| Lost reply or interrupted write | Inspect and reconcile the same work, no replay |
| Removal | Original restored, borrowed support and library preserved |
