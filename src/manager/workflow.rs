//! A single reviewed action, shared by Rust and the JSON client.
use super::{
    Registry, download,
    effects::{self, Paths},
    registry::Record,
    source,
};
use crate::{
    backline::*,
    game::{self, Operation},
    native, revision,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
};

/// Exact game root and runtime environment, including the selected Proton user.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub game: Game,
    pub root: PathBuf,
    pub environment: Environment,
}

/// Only an explicit official request can use the network. A directory is offline.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    Official,
    #[serde(untagged)]
    Directory(PathBuf),
}

impl From<PathBuf> for Input {
    fn from(dir: PathBuf) -> Self {
        Self::Directory(dir)
    }
}

/// One operation and its acquisition policy.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Task {
    /// Register if needed, configure explicitly selected paths and install.
    /// A version pin is exact. Omit it for the newest eligible release.
    Install {
        source: Input,
        version: Option<String>,
        library: Option<PathBuf>,
    },
    /// Update an existing receipt. Never substitute an older release.
    Update {
        source: Input,
        version: Option<String>,
    },
    /// Restore the recorded runtime. A source may supply missing cache files.
    Repair { source: Option<Input> },
    /// Reapply the registered paths, preserving unrelated preferences.
    Configure {},
    /// Retire owned files and keep the registration and borrowed support.
    Remove {},
    /// Review the saved operation after a missing reply or interrupted write.
    Recover {},
}

impl Task {
    fn online(&self) -> bool {
        matches!(
            self,
            Self::Install {
                source: Input::Official,
                ..
            } | Self::Update {
                source: Input::Official,
                ..
            } | Self::Repair {
                source: Some(Input::Official)
            }
        )
    }
}

/// One trusted manager and one explicit location. Holds no lock across user input.
#[derive(Clone)]
pub struct Manager {
    id: String,
    location: Location,
}

impl Manager {
    pub fn new(id: impl Into<String>, location: Location) -> Result<Self> {
        let id = id.into();
        super::validate(&id)?;
        Ok(Self { id, location })
    }

    fn registry(&self) -> Result<Registry> {
        Registry::open(Deployment::open_user()?, self.id.clone())
    }

    /// Read manager ownership and progress without modifying a registration.
    pub fn status(&self) -> Result<Value> {
        self.registry()?.status(&self.location)
    }

    /// May verify and stage signed files in Backline's private cache.
    pub fn plan(&self, task: Task) -> Result<Plan> {
        self.plan_with(task, download::https)
    }

    /// Use the host's HTTP client or offline mirror. Only called for official
    /// inputs. Return the raw response body, including the intact compiler ZIP.
    pub fn plan_with(
        &self,
        task: Task,
        fetch: impl FnMut(&str) -> Result<Box<dyn Read>>,
    ) -> Result<Plan> {
        let files = if task.online() {
            // Never hold a manager lock over network I/O or host callbacks.
            let bound = self.registry()?.locate(&self.location)?;
            if bound
                .as_ref()
                .is_some_and(|(_, r, s)| r.pending.is_some() || s.recovery_required)
            {
                return Err(Error::RecoveryRequired);
            }
            let installed = bound.as_ref().and_then(|b| b.2.release.as_deref());
            let pin = match &task {
                Task::Install { version, .. } => version.as_deref(),
                Task::Update { version, .. } if installed.is_some() => version.as_deref(),
                Task::Repair { .. } if installed.is_some() => installed,
                _ => return Err(Error::Blocked),
            };
            Some(download::obtain(self.location.game, pin, installed, fetch)?)
        } else {
            None
        };
        Ok(self
            .registry()?
            .prepare(&self.location, &task, files.as_ref().map(|d| d.path()))?
            .0)
    }

    pub(super) fn apply(&self, task: &Task, revision: &str) -> Result<Value> {
        self.registry()?.workflow(&self.location, task, revision)
    }

    /// The caller decides whether to prompt. A callback runs once, without locks.
    pub fn run(&self, task: Task, approve: impl FnOnce(&Plan) -> bool) -> Result<Value> {
        let plan = self.plan(task)?;
        if plan.ready && plan.changed && !approve(&plan) {
            return Err(Error::Cancelled);
        }
        plan.apply()
    }
}

/// Display-only evidence. Apply reopens the store and reviews the original request.
#[derive(Serialize)]
pub struct Plan {
    pub ready: bool,
    pub changed: bool,
    pub preview: Value,
    revision: String,
    #[serde(skip)]
    manager: Manager,
    #[serde(skip)]
    task: Task,
}

impl Plan {
    pub fn revision(&self) -> &str {
        &self.revision
    }
    /// Recompute and apply exactly this review. On any lost reply, check status.
    pub fn apply(&self) -> Result<Value> {
        self.manager.apply(&self.task, &self.revision)
    }
}

type Binding = (Installation, Record, Status);

struct Draft {
    ready: bool,
    changed: bool,
    preview: Value,
    next: Next,
}

enum Next {
    Register {
        target: Target,
        registration: String,
        files: Vec<effects::File>,
        version: String,
        paths: Paths,
    },
    Bound {
        record: Box<Record>,
        deployment: Option<native::Checkpoint>,
        paths: Option<Paths>,
    },
    Recover(String, String, native::Outcome),
    FinishRegistration(Box<super::registration::Start>),
}

impl Registry {
    fn locate(&self, loc: &Location) -> Result<Option<Binding>> {
        if self.start_at(loc)?.is_some() {
            return Err(Error::RecoveryRequired);
        }
        if !loc.game.supports_standalone(Placement::GameLocal) {
            return Err(Error::Blocked);
        }
        let id = match self.store.lookup_guarded(loc.game, &loc.root) {
            Ok(guard) => match guard.bindings() {
                [] => {
                    effects::binaries(loc)?;
                    return Ok(None);
                }
                [id] => id.clone(),
                _ => return Err(Error::Blocked),
            },
            // Backline lookup refuses an unsettled receipt. Find only our own
            // previously saved checkpoint, never infer authority from a path.
            Err(Error::RecoveryRequired) => self.pending_id(loc)?,
            Err(e) => return Err(e),
        };
        let bound = self.binding(&id)?;
        let target = &bound.1.selection;
        if target.game != loc.game
            || target.root != loc.root
            || target.environment != loc.environment
            || target.placement != Placement::GameLocal
        {
            return Err(Error::Blocked);
        }
        Ok(Some(bound))
    }

    pub(super) fn status(&self, loc: &Location) -> Result<Value> {
        match self.locate(loc) {
            Err(Error::RecoveryRequired) => {
                let start = self.start_at(loc)?.ok_or(Error::RecoveryRequired)?;
                let state = match self.settle_start(&start, false) {
                    Ok(_) => "recovery_required",
                    Err(Error::RegistrationUncertain) => "registration_uncertain",
                    Err(e) => return Err(e),
                };
                Ok(
                    json!({"state":state,"operation":{"action":"register"},"target":start.id,"selection":start.selection,"checkpoint":revision(&start)?}),
                )
            }
            Err(Error::Blocked) => Ok(json!({"state":"unmanaged"})),
            Err(e) => Err(e),
            Ok(None) => {
                let guard = self.store.lookup_guarded(loc.game, &loc.root)?;
                if !guard.bindings().is_empty() {
                    return Err(Error::Stale);
                }
                let bin = effects::binaries(loc)?;
                let occupied = effects::occupied(&bin)?;
                Ok(json!({"state":if occupied {"occupied"}else{"unregistered"},"directory":bin}))
            }
            Ok(Some((install, record, status))) => {
                let mut value = Self::inspection(&install, &record, &status)?;
                let state = if record.pending.is_some() || status.recovery_required {
                    "recovery_required"
                } else if status.release.is_some() {
                    "installed"
                } else {
                    "registered"
                };
                value["state"] = json!(state);
                if let Some((_, saved)) = &record.pending {
                    value["operation"] = json!(&saved.operation);
                }
                if state != "recovery_required" && status.activity == Activity::Idle {
                    value["paths_pending"] = json!(install.settings(Edit::Paths)?.changed);
                }
                Ok(value)
            }
        }
    }

    fn prepare(
        &self,
        loc: &Location,
        task: &Task,
        downloaded: Option<&Path>,
    ) -> Result<(Plan, Next)> {
        let Draft {
            ready,
            changed,
            preview,
            next,
        } = self.review_task(loc, task, downloaded)?;
        let revision = revision(&(
            "manager/1",
            &self.manager,
            loc,
            task,
            &preview,
            ready,
            changed,
        ))?;
        let plan = Plan {
            ready,
            changed: ready && changed,
            revision,
            preview,
            manager: Manager {
                id: self.manager.clone(),
                location: loc.clone(),
            },
            task: task.clone(),
        };
        Ok((plan, next))
    }

    fn review_task(&self, loc: &Location, task: &Task, downloaded: Option<&Path>) -> Result<Draft> {
        if matches!(task, Task::Recover {})
            && let Some(start) = self.start_at(loc)?
        {
            let effect = if self.settle_start(&start, false)?.is_some() {
                "finish_registration"
            } else {
                "clear_unbound"
            };
            return Ok(Draft {
                ready: true,
                changed: true,
                preview: json!({"target":start.id,"selection":start.selection,"checkpoint":revision(&start)?,"operation":{"action":"register"},"effect":effect}),
                next: Next::FinishRegistration(Box::new(start)),
            });
        }
        let bound = self.locate(loc)?;
        let installed = bound.as_ref().and_then(|b| b.2.release.as_deref());
        if let Some((_, record, _)) = &bound
            && let Some((id, saved)) = &record.pending
        {
            if !matches!(task, Task::Recover {}) {
                return Err(Error::RecoveryRequired);
            }
            let outcome = native::reconcile(&self.store, &record.current(), saved)?;
            let effect = match outcome {
                native::Outcome::Committed => "acknowledge_commit",
                native::Outcome::Unchanged => "clear_unchanged",
                native::Outcome::RecoveryRequired => "restore_interrupted",
            };
            return Ok(Draft {
                ready: true,
                changed: true,
                preview: json!({"target":record.id,"checkpoint":id,"operation":saved.operation,"effect":effect}),
                next: Next::Recover(record.id.clone(), id.clone(), outcome),
            });
        }
        let stage = |input: &Input, pin: Option<&str>| {
            let cached;
            let dir = match input {
                Input::Directory(path) => path.as_path(),
                Input::Official => match downloaded {
                    Some(path) => path,
                    None => {
                        cached = download::cached(&self.store)?;
                        cached.path()
                    }
                },
            };
            source::stage(&self.store, loc.game, dir, pin, installed)
        };
        let release = match task {
            Task::Install {
                source, version, ..
            } => Some(stage(source, version.as_deref())?),
            Task::Update { source, version } if installed.is_some() => {
                Some(stage(source, version.as_deref())?)
            }
            Task::Repair { source: Some(dir) } if installed.is_some() => {
                Some(stage(dir, installed)?)
            }
            Task::Configure {} | Task::Remove {} | Task::Repair { source: None } => None,
            _ => return Err(Error::Blocked),
        };
        let catalog = self
            .store
            .accepted_catalog()?
            .map(|c| (c.sequence(), c.digest().to_owned()));
        if let Some(r) = &release
            && catalog.as_ref().map(|c| c.0) != Some(r.sequence())
        {
            return Err(Error::Stale);
        }
        match bound {
            Some(binding) => self.existing(loc, task, binding, release, catalog),
            None => self.fresh(loc, task, release.ok_or(Error::Blocked)?, catalog),
        }
    }

    fn fresh(
        &self,
        loc: &Location,
        task: &Task,
        release: Release,
        catalog: Option<(u64, String)>,
    ) -> Result<Draft> {
        let Task::Install { library, .. } = task else {
            return Err(Error::Blocked);
        };
        let (paths, library) = Paths::read(loc, library.as_deref())?;
        let target = Target {
            game: loc.game,
            root: loc.root.clone(),
            environment: loc.environment.clone(),
            library,
            placement: Placement::GameLocal,
        };
        let (registration, _guard) = self.registration(&target)?;
        let bin = effects::binaries(loc)?;
        let files = effects::bounds(&bin, &release)?;
        let occupied = effects::occupied(&bin)?;
        let ready = !occupied && !effects::blocked(&files);
        Ok(Draft {
            ready,
            changed: true,
            preview: json!({
                "register":target,"registration":registration,"paths":paths,"catalog":catalog,
                "release":release,"directory":bin,"files":files,"occupied":occupied
            }),
            next: Next::Register {
                target,
                registration: registration.revision,
                files,
                version: release.version().into(),
                paths,
            },
        })
    }

    fn existing(
        &self,
        loc: &Location,
        task: &Task,
        binding: Binding,
        release: Option<Release>,
        catalog: Option<(u64, String)>,
    ) -> Result<Draft> {
        let (install, record, status) = binding;
        if status.recovery_required {
            return Err(Error::RecoveryRequired);
        }
        let operation = match task {
            Task::Configure {} => None,
            Task::Repair { .. } if status.release.is_some() => Some(Operation::Repair),
            Task::Remove {} if status.release.is_some() => Some(Operation::Retire {
                product: native::PROVIDER.into(),
            }),
            Task::Install { .. } | Task::Update { .. } => {
                let version = release.as_ref().ok_or(Error::Stale)?.version();
                if let Some(old) = &status.release {
                    if matches!(task, Task::Install { .. }) && old != version {
                        return Err(Error::Setup("use update for a different version"));
                    }
                    Some(Operation::Ensure {
                        release: version.into(),
                    })
                } else {
                    Some(Operation::install(version))
                }
            }
            _ => return Err(Error::Blocked),
        };
        let paths = match task {
            Task::Install {
                library: Some(dir), ..
            } if dir != &record.selection.library => {
                return Err(Error::Setup("the registered library differs"));
            }
            Task::Install { .. } | Task::Configure {} => {
                let (paths, _) = Paths::read(loc, Some(&record.selection.library))?;
                let settings = install.settings(Edit::Paths)?;
                if !paths.matches(&status.view) || settings.bindings != [install.id()] {
                    return Err(Error::Stale);
                }
                if settings.changed && matches!(task, Task::Install { library: None, .. }) {
                    return Err(Error::Setup(
                        "confirm the library explicitly to change paths",
                    ));
                }
                Some((paths, settings))
            }
            _ => None,
        };
        let review = operation
            .map(|op| game::plan(&self.store, &record.current(), op))
            .transpose()?;
        let mut ready = true;
        let mut changed = paths.as_ref().is_some_and(|(_, s)| s.changed);
        let mut deployment = None;
        if let Some(r) = &review {
            if !r.blockers.is_empty() {
                ready = false
            } else {
                let cp = native::checkpoint(r)?;
                if r.deployment.as_ref().is_some_and(|p| p.changed) {
                    if status.release.is_some() && matches!(task, Task::Install { .. }) {
                        return Err(Error::Blocked);
                    }
                    changed = true;
                    deployment = Some(cp);
                }
            }
        }
        let preview = json!({
            "target":record.id, "selection":record.selection, "generation":status.generation,
            "paths":paths.as_ref().map(|p|&p.0), "settings":paths.as_ref().map(|p|&p.1),
            "catalog":catalog, "release":release, "review":review
        });
        Ok(Draft {
            ready,
            changed,
            preview,
            next: Next::Bound {
                record: Box::new(record),
                deployment,
                paths: paths.map(|p| p.0),
            },
        })
    }

    pub(super) fn workflow(&self, loc: &Location, task: &Task, revision: &str) -> Result<Value> {
        let (plan, next) = self.prepare(loc, task, None)?;
        if plan.revision != revision {
            return Err(Error::Stale);
        }
        if !plan.ready {
            return Err(Error::Blocked);
        }
        if !plan.changed {
            return Ok(json!({"changed":false,"target":plan.preview["target"]}));
        }
        let (mut record, paths, deployment) = match next {
            Next::FinishRegistration(start) => {
                self.settle_start(&start, true)?;
                return Ok(
                    json!({"changed":true,"target":start.id,"registered":start.id.is_some()}),
                );
            }
            Next::Recover(id, inner, expected) => {
                let mut result = self.recover(&id, &inner, Some(expected))?;
                result["target"] = json!(id);
                result["changed"] = json!(true);
                return Ok(result);
            }
            Next::Bound {
                record,
                deployment,
                paths,
            } => (*record, paths, deployment),
            Next::Register {
                target,
                registration,
                files,
                version,
                paths,
            } => {
                let record = self.begin_install(target, registration)?;
                let review =
                    game::plan(&self.store, &record.current(), Operation::install(version))?;
                let saved = native::checkpoint(&review)?;
                effects::verify(&files, &review)?;
                if !paths.matches(&review.status.view) {
                    return Err(Error::Stale);
                }
                (record, Some(paths), Some(saved))
            }
        };
        let install = self.store.target(&record.id)?;
        if let Some(paths) = paths {
            let settings = install.settings(Edit::Paths)?;
            if settings.bindings != [install.id()]
                || Paths::read(loc, Some(&record.selection.library))?.0 != paths
            {
                return Err(Error::Stale);
            }
            if settings.changed {
                if matches!(task, Task::Install { library: None, .. }) {
                    return Err(Error::Setup(
                        "confirm the library explicitly to change paths",
                    ));
                }
                install.configure(Edit::Paths, &settings.revision)?;
                if install.settings(Edit::Paths)?.changed {
                    return Err(Error::Stale);
                }
            }
        }
        if let Some(saved) = deployment {
            self.commit(&mut record, revision.to_owned(), saved)?;
        }
        Ok(json!({"changed":true,"target":record.id}))
    }
}
