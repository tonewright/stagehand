# Security

Run Stagehand as the player. Keep its executable, store, profiles and
backups private. Use a single deployment writer for each game directory.
The manager ID coordinates cooperating tools and cannot authenticate one.
Keep paths, approval policy and launch requests under the manager’s control.
Do not pass commands from mods to the helper.

After an interrupted change, check [status and recovery](docs/MANAGER-API.md#after-an-interruption).
Preserve pending records and original files. Never bypass a refusal by
changing stores, launching a second writer or elevating the helper.

## Reporting a problem

Contact the maintainers privately. Include the Stagehand version, operating
system and a minimal example using disposable files. Exclude credentials,
personal paths, game data and user profiles. If private reporting is
unavailable, request a private contact without posting the details publicly.

See [Tonewright’s reporting instructions](https://github.com/tonewright/.github/blob/main/SECURITY.md) for private contact options.
