# Working on Stagehand

Read README.md and the relevant local design notes before changing the project.

- Keep Stagehand buildable without a checkout of Overtone or Timbre. Keep product UI and signing credentials outside this repository.
- Reuse Prelude for discovery and launch, and Backline for deployment, receipts and restoration. Keep one deployment owner per directory.
- Test on disposable layouts with inert files. Never target a real game, user library or installed product in a test.
- Check the target and revision again before applying a plan. Preserve originals, shared bindings, user libraries and recovery state.
- Keep the implementation and its tests together. Document what remains unverified.
- Leave obvious numbers inline. Name non-obvious limits, protocol values and shared thresholds. For a one-off value whose rationale is unclear, add a short comment explaining why it was chosen.
