//! Install a signed game-local runtime from a trusted mod manager.
//!
//! Use [Manager::run] for one decision, or [Manager::plan] followed by
//! [Plan::apply] for a separate review screen. The callback never holds a
//! store lock. Pass `|_| true` only when your manager authorizes unattended
//! changes. On a lost reply check [Manager::status] before doing anything else.
//!
//! ```no_run
//! use stagehand::{backline::{Environment, Game}, manager::{Location, Manager, Task}};
//! use std::path::PathBuf;
//! # fn install(game_root: PathBuf, mods: PathBuf, signed_files: PathBuf) -> stagehand::backline::Result<()> {
//! let manager = Manager::new("org.example.manager", Location {
//!     game: Game::Wuwa, root: game_root, environment: Environment::Windows,
//! })?;
//! let task = Task::Install { source: signed_files.into(), version: None, library: Some(mods) };
//! let result = manager.run(task, |_| true)?;
//! # Ok(())
//! # }
//! ```
//!
//! No caller-supplied store, owner, checkpoint, product inventory or launch
//! command is accepted. Keep manager identities and approval policies outside mods.
mod changes;
mod download;
mod effects;
pub use crate::bindings::Location;
pub mod source;
mod workflow;
pub use source::Input;
pub use workflow::{Manager, Plan, Task};

use crate::bindings::Registry;
use crate::{
    backline::*,
    discovery::{self, Sources},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u32,
    manager: String,
    request: Request,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Register { selection: Target },
    Deploy { target: String, intent: Intent },
    Paths { target: String },
    Unregister { target: String },
}

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Capabilities {},
    Status {
        location: Location,
    },
    Workflow {
        location: Location,
        task: Task,
        revision: Option<String>,
    },
    Discover {
        game: Game,
        sources: Sources,
    },
    Resolve {
        game: Game,
        release: String,
        directory: PathBuf,
    },
    Stage {
        game: Game,
        release: String,
        directory: PathBuf,
        revision: String,
    },
    Inspect {
        target: String,
    },
    Plan {
        change: Change,
    },
    Apply {
        change: Change,
        revision: String,
    },
    Recover {
        target: String,
        revision: String,
    },
    Preview {
        target: String,
        profile: LaunchProfile,
    },
    Prepare {
        target: String,
        release: String,
        profile: LaunchProfile,
        presentation: PresentationIdentity,
    },
    Begin {
        target: String,
        token: String,
        profile: LaunchProfile,
        presentation: PresentationIdentity,
    },
    Cancel {
        target: String,
        token: String,
    },
    Observe {
        target: String,
        session: String,
    },
    ReconcileCancelled {
        target: String,
        hold_revision: String,
        owner_stopped: bool,
    },
}

const MAX_MANAGER_ID_BYTES: usize = 128;

fn validate(manager: &str) -> Result<()> {
    if manager.is_empty()
        || manager.len() > MAX_MANAGER_ID_BYTES
        || !manager
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(Error::Record);
    }
    Ok(())
}

/// Handle one local integration v1 envelope. The CLI owns transport and size limits.
pub fn run(bytes: &[u8]) -> Result<Value> {
    let Envelope {
        version,
        manager,
        request,
    } = serde_json::from_slice(bytes).map_err(|_| Error::Record)?;
    validate(&manager)?;
    if version != 1 {
        return Err(Error::Record);
    }
    use Request::*;
    let registry = || Registry::open(Deployment::open_user()?, manager.clone());
    match request {
        Capabilities { .. } => {
            let games: Vec<_> = Game::ALL
                .iter()
                .map(|&game| {
                    json!({
                        "game":game,"standalone":game.supports_standalone(Placement::GameLocal),
                        "requirements":game.requirements()
                    })
                })
                .collect();
            Ok(json!({
                "integration":1, "workflow":1, "games":games,
                "placements":["game_local","managed_external"],
                "activation":[1], "presentation":[1],
                "network":true, "official_download":1, "elevation":false, "launch":false
            }))
        }
        Status { location } => Manager::new(manager, location)?.status(),
        Workflow {
            location,
            task,
            revision,
        } => {
            let client = Manager::new(manager, location)?;
            match revision {
                None => Ok(json!(client.plan(task)?)),
                Some(id) => client.apply(&task, &id),
            }
        }
        Discover { game, sources } => Ok(json!(discovery::discover_guarded(
            &Deployment::open_user()?,
            game,
            &sources
        )?)),
        Resolve {
            game,
            release,
            directory,
        } => acquire(&Deployment::open_user()?, game, &release, directory, None),
        Stage {
            game,
            release,
            directory,
            revision,
        } => acquire(
            &Deployment::open_user()?,
            game,
            &release,
            directory,
            Some(revision),
        ),
        Plan { change } => registry()?.change(change, None),
        Apply { change, revision } => registry()?.change(change, Some(revision)),
        Inspect { target } => registry()?.inspect(&target),
        Recover { target, revision } => registry()?.recover(&target, &revision, None),
        action => registry()?.runner(action),
    }
}

// Bind local import to the exact signed bytes shown before acquisition. A
// withdrawn selection can advance Backline's durable floor even on refusal.
fn acquire(
    store: &Deployment,
    game: Game,
    version: &str,
    directory: PathBuf,
    approved: Option<String>,
) -> Result<Value> {
    let source = store.source(game);
    let release = source.resolve(version, &directory)?;
    let catalog = if game == Game::Example {
        None
    } else {
        Some(store.accepted_catalog()?.ok_or(Error::Stale)?)
    };
    let stamp = catalog.as_ref().map(|c| (c.sequence(), c.digest()));
    let source = if let Some(c) = &catalog {
        if c.sequence() != release.sequence() {
            return Err(Error::Stale);
        }
        source.at_catalog(c)
    } else {
        source
    };
    let revision = crate::revision::revision(&("import-v1", game, &release, stamp))?;
    if let Some(id) = approved
        && (id != revision || source.stage(version, &directory)? != release)
    {
        return Err(Error::Stale);
    }
    Ok(
        json!({"release":release,"catalog":stamp,"revision":revision,"missing":source.missing(version)?}),
    )
}

impl Registry {
    fn runner(&self, action: Request) -> Result<Value> {
        use Request::*;
        let target = match &action {
            Preview { target, .. }
            | Prepare { target, .. }
            | Begin { target, .. }
            | Cancel { target, .. }
            | Observe { target, .. }
            | ReconcileCancelled { target, .. } => target,
            _ => return Err(Error::Record),
        };
        let (install, record, _) = self.binding(target)?;
        if record.pending.is_some() {
            return Err(Error::RecoveryRequired);
        }
        let managed = record.selection.placement == Placement::ManagedExternal;
        match action {
            Preview { profile, .. } => {
                let conflicts = profile.conflicts(record.selection.game)?;
                if !conflicts.is_empty() {
                    return Ok(json!({"ready":false,"conflicts":conflicts}));
                }
                let guard = install.read_guard()?;
                let registration = guard.registration()?;
                if registration.bindings != [install.id()]
                    || registration.target != record.selection
                {
                    return Err(Error::Stale);
                }
                let status = install.status(&Snapshot::capture())?;
                let activation = if managed {
                    Some(guard.preview_activation(&profile)?)
                } else {
                    // Preflight checks the route, not the deployed files. Inspect
                    // the installed receipt without requiring a new catalog.
                    if status.development.is_some() {
                        return Err(Error::Blocked);
                    }
                    if !crate::game::installed(&registration.target, &status) {
                        return Ok(json!({"ready":false,"reason":"not_installed"}));
                    }
                    install.preflight(&profile.arguments)?;
                    let inspection = install.inspect()?;
                    if !inspection.conflicts.is_empty()
                        || inspection.slots.iter().any(|s| s.drifted)
                    {
                        return Ok(
                            json!({"ready":false,"reason":"deployment_conflict","inspection":inspection}),
                        );
                    }
                    None
                };
                guard.check()?;
                Ok(
                    json!({"ready":true,"registration":registration,"activation":activation,
                    "release":status.release,"generation":status.generation}),
                )
            }
            Prepare {
                release,
                profile,
                presentation,
                ..
            } => {
                let hold = if managed {
                    install.prepare_bound_activation(&release, &profile, &presentation)?
                } else {
                    install.prepare_runner(&release, &profile, &presentation)?
                };
                Ok(json!(hold))
            }
            Begin {
                token,
                profile,
                presentation,
                ..
            } => {
                let sent = if managed {
                    install.begin_bound_activation(&token, &profile, &presentation)?
                } else {
                    install.begin_runner(&token, &profile, &presentation)?
                };
                Ok(json!({"dispatch_once":true,"session":sent.session}))
            }
            Observe { session, .. } => Ok(json!({"activity":install.observe(&session)?})),
            Cancel { token, .. } => {
                install.cancel(&token)?;
                Ok(json!({}))
            }
            ReconcileCancelled {
                hold_revision,
                owner_stopped: true,
                ..
            } => {
                install.reconcile_cancelled(&hold_revision)?;
                Ok(json!({}))
            }
            _ => Err(Error::Blocked),
        }
    }
}
