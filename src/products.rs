//! Shared verified acquisition and coordinated product changes in a private bin.
//! No CLI mutation surface. This pilot requires a trusted, cooperating caller and store.
mod acquisition;
mod development;
pub(crate) use acquisition::match_runtime;
pub use development::RuntimeChange;
mod setup;
mod transaction;
use crate::{
    digest, identity,
    release::{self, Catalog, Contracts, Product, Stamp},
};
pub use acquisition::{Acquisition, Installer, Request, Runtime, Staged};
use cap_fs_ext::MetadataExt;
use serde::{Deserialize, Serialize};
pub use setup::{AppImage, AppOperation, AppTask, SetupReview};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
pub use transaction::{
    Inventory, Platform, ProductSet, RuntimeBuild, SetAction, SetPlan, SetStatus,
};

#[cfg(not(test))]
fn verify(bytes: &[u8], signature: &str, floors: &[Stamp]) -> Result<Catalog> {
    Ok(Catalog::verify(bytes, signature, floors)?)
}
#[cfg(test)]
use tests::verify;

const ACTIVE: &str = "overtone-mcp.exe";
const RECORD: &str = ".stagehand-mcp.json";
pub(crate) const MACHINE: &str = "windows-x86_64";
const MCP_STATE_FORMAT: u32 = 1;
const SUITE_STATE_FORMAT: u32 = 2;
const MAX_PRODUCT_STATE_BYTES: usize = 64 * 1024;
pub(crate) const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Release(#[from] release::Error),
    #[error(transparent)]
    Deployment(#[from] crate::backline::Error),
    #[error("another updater holds the bin")]
    Busy,
    #[error("unrecognized state, unsafe path or changed occupant")]
    Conflict,
    #[error("refresh the product plan")]
    Stale,
    #[error("recover the interrupted replacement first")]
    Recovery,
    #[error("product or game activity must be resolved first")]
    Active,
    #[error("package or installed app could not be verified")]
    Untrusted,
    #[error("other products still depend on this server")]
    Shared,
}
type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub version: String,
    pub sha256: String,
    pub size: u64,
}

impl Build {
    fn check(&self, bytes: &[u8]) -> Result<()> {
        if self.size != bytes.len() as u64 || self.sha256 != digest(bytes) {
            return Err(release::Error::Artifact.into());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Saved {
    generation: u64,
    build: Build,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Pending {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    next: Option<Build>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct State {
    format: u32,
    directory: [u64; 2],
    generation: u64,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    floor: Option<Stamp>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    active: Option<Build>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    previous: Option<Saved>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pending: Option<Pending>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    suite: Option<transaction::Record>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Action {
    InstallOrUpdate,
    Rollback,
    Remove,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub action: Action,
    pub destination: PathBuf,
    pub before: Option<Build>,
    pub after: Option<Build>,
    pub stamp: Option<Stamp>,
    pub revision: String,
}

/// Local placement and recovery status. A cached floor alone is not permission
/// to select a release or launch it. Reopen the catalog for those decisions.
#[derive(Debug, Serialize)]
pub struct Inspection {
    pub active: Option<Build>,
    pub previous: Option<Build>,
    pub recovery_required: bool,
    pub products: Option<SetStatus>,
    pub stamp: Option<Stamp>,
}

#[derive(Debug, Serialize)]
pub struct Context {
    /// Combined compatible contracts of every product staying in place.
    pub pinned: Contracts,
    /// All consumers that will still need the MCP server after this operation.
    pub remaining: BTreeSet<String>,
    /// Trusted observations from cooperating stores.
    pub floors: Vec<Stamp>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    Committed,
    Restored,
}

/// Keep the updater lock until this handle drops. Re-open between review and approval.
pub struct Bin {
    root: PathBuf,
    _lock: File,
    // OS locks exclude other opens. Also reject concurrent or reentrant use of this handle.
    writer: std::sync::Mutex<()>,
    directory: [u64; 2],
}

fn regular(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(info) if info.is_file() => {
            let info = cap_std::fs::Metadata::from_file(&File::open(path)?)?;
            if info.nlink() != 1 {
                return Err(Error::Conflict);
            }
            Ok(true)
        }
        Ok(_) => Err(Error::Conflict),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    if !regular(path)? {
        return Err(Error::Conflict);
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Conflict);
    }
    Ok(bytes)
}

fn staged(dir: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

fn backup(generation: u64) -> String {
    format!(".stagehand-mcp-{generation}.old")
}

impl Bin {
    /// Only creates a new, empty, dedicated directory under a trusted parent.
    pub fn create(path: &Path) -> Result<Self> {
        fs::create_dir(path)?;
        let lock = File::create_new(path.join(".lock"))?;
        let bin = Self::locked(path, lock)?;
        bin.save(&State {
            format: MCP_STATE_FORMAT,
            directory: bin.directory,
            generation: 0,
            floor: None,
            active: None,
            previous: None,
            pending: None,
            suite: None,
        })?;
        Ok(bin)
    }

    pub fn open(path: &Path) -> Result<Self> {
        if !path.symlink_metadata()?.is_dir() || !regular(&path.join(".lock"))? {
            return Err(Error::Conflict);
        }
        let bin = Self::locked(
            path,
            File::options()
                .read(true)
                .write(true)
                .open(path.join(".lock"))?,
        )?;
        bin.state()?;
        Ok(bin)
    }

    fn locked(path: &Path, lock: File) -> Result<Self> {
        lock.try_lock().map_err(|e| match e {
            fs::TryLockError::WouldBlock => Error::Busy,
            fs::TryLockError::Error(e) => Error::Io(e),
        })?;
        let root = path.canonicalize()?;
        Ok(Self {
            directory: identity(&root)?,
            root,
            _lock: lock,
            writer: std::sync::Mutex::new(()),
        })
    }

    fn state(&self) -> Result<State> {
        let bytes = read(&self.root.join(RECORD), MAX_PRODUCT_STATE_BYTES as u64)?;
        let state: State = serde_json::from_slice(&bytes).map_err(|_| Error::Conflict)?;
        if let Some(floor) = &state.floor {
            Stamp::reconcile([floor])?;
        }
        let format = if state.suite.is_some() {
            SUITE_STATE_FORMAT
        } else {
            MCP_STATE_FORMAT
        };
        if state.format != format
            || state.directory != self.directory
            || identity(&self.root)? != self.directory
            || state.generation == u64::MAX
            || state
                .previous
                .as_ref()
                .is_some_and(|s| s.generation >= state.generation)
        {
            return Err(Error::Conflict);
        }
        state.check_set()?;
        Ok(state)
    }

    fn save(&self, state: &State) -> Result<()> {
        let bytes = serde_json::to_vec(state).map_err(|_| Error::Conflict)?;
        if bytes.len() > MAX_PRODUCT_STATE_BYTES || identity(&self.root)? != self.directory {
            return Err(Error::Conflict);
        }
        staged(&self.root, &bytes)?
            .persist(self.root.join(RECORD))
            .map_err(|e| e.error)?;
        Ok(())
    }

    fn idle(&self) -> Result<State> {
        let state = self.state()?;
        if state.recovery_required() {
            return Err(Error::Recovery);
        }
        self.check_active(&state)?;
        Ok(state)
    }

    fn check_active(&self, state: &State) -> Result<()> {
        let path = self.root.join(ACTIVE);
        match &state.active {
            Some(build) => build.check(&read(&path, MAX_ARTIFACT_BYTES)?)?,
            None if regular(&path)? => return Err(Error::Conflict),
            None => (),
        }
        Ok(())
    }

    /// Cache a verified index and advance the floor even when selection will fail.
    pub fn accept(&self, bytes: &[u8], signature: &str, other: &[Stamp]) -> Result<Stamp> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        self.accept_locked(bytes, signature, other)
    }

    fn accept_locked(&self, bytes: &[u8], signature: &str, other: &[Stamp]) -> Result<Stamp> {
        let mut state = self.state()?;
        if state.recovery_required() {
            return Err(Error::Recovery);
        }
        let mut floors = other.to_vec();
        floors.extend(state.floor.clone());
        let index = verify(bytes, signature, &floors)?;
        let stamp = index.stamp().clone();
        let cache = self.root.join(format!("index-{}.toml", stamp.digest));
        let content = index.kept();
        if regular(&cache)? {
            if read(&cache, release::MAX_KEPT_BYTES as u64)? != content {
                return Err(Error::Conflict);
            }
        } else {
            staged(&self.root, content)?
                .persist_noclobber(cache)
                .map_err(|e| e.error)?;
        }
        state.floor = Some(stamp.clone());
        self.save(&state)?;
        Ok(stamp)
    }

    fn catalog(&self, state: &State, floors: &[Stamp]) -> Result<Catalog> {
        let floor = state.floor.as_ref().ok_or(Error::Conflict)?;
        if Stamp::reconcile(floors.iter().chain([floor]))? != Some(floor) {
            return Err(release::Error::Replay.into());
        }
        let cached = read(
            &self.root.join(format!("index-{}.toml", floor.digest)),
            release::MAX_KEPT_BYTES as u64,
        )?;
        #[cfg(not(test))]
        let index = Catalog::reopen(&cached, std::slice::from_ref(floor))?;
        #[cfg(test)]
        let index = {
            let split = cached
                .iter()
                .position(|b| *b == b'\n')
                .ok_or(Error::Conflict)?;
            let signature = std::str::from_utf8(&cached[..split]).map_err(|_| Error::Conflict)?;
            verify(&cached[split + 1..], signature, std::slice::from_ref(floor))?
        };
        if index.stamp() != floor {
            return Err(Error::Conflict);
        }
        Ok(index)
    }

    pub fn plan(&self, action: Action, context: &Context) -> Result<Plan> {
        self.review(&self.idle()?, action, context)
    }

    pub fn inspect(&self) -> Result<Inspection> {
        let state = self.state()?;
        if !state.recovery_required() {
            self.check_active(&state)?;
        }
        Ok(Inspection {
            products: state.suite.as_ref().map(SetStatus::from),
            recovery_required: state.recovery_required(),
            active: state.active,
            previous: state.previous.map(|saved| saved.build),
            stamp: state.floor,
        })
    }

    fn review(&self, state: &State, action: Action, context: &Context) -> Result<Plan> {
        if state.suite.is_some() {
            return Err(Error::Shared);
        }
        let next = match action {
            Action::Remove => {
                if !context.remaining.is_empty() {
                    return Err(Error::Shared);
                }
                None
            }
            Action::InstallOrUpdate | Action::Rollback => {
                let index = self.catalog(state, &context.floors)?;
                let row = if action == Action::Rollback {
                    let old = state.previous.as_ref().ok_or(Error::Conflict)?;
                    if state.active.is_none() {
                        return Err(Error::Conflict);
                    }
                    old.build.check(&read(
                        &self.root.join(backup(old.generation)),
                        MAX_ARTIFACT_BYTES,
                    )?)?;
                    index
                        .releases()
                        .find(|r| {
                            r.product == Product::Mcp
                                && r.version == old.build.version
                                && r.agrees(&context.pinned)
                        })
                        .ok_or(release::Error::Incompatible)?
                } else {
                    let installed = state
                        .active
                        .iter()
                        .map(|build| {
                            (
                                Product::Mcp,
                                release::Installed::Release {
                                    version: build.version.clone(),
                                },
                            )
                        })
                        .collect();
                    index.select_update(&[Product::Mcp], MACHINE, &context.pinned, &installed)?[0]
                };
                let file = row.installer(MACHINE).ok_or(release::Error::Incompatible)?;
                if file.size > MAX_ARTIFACT_BYTES {
                    return Err(Error::Conflict);
                }
                let build = Build {
                    version: row.version.clone(),
                    size: file.size,
                    sha256: file.sha256.to_ascii_lowercase(),
                };
                if action == Action::Rollback
                    && state.previous.as_ref().is_none_or(|old| old.build != build)
                {
                    return Err(Error::Conflict);
                }
                Some(build)
            }
        };
        let destination = self.root.join(ACTIVE);
        let revision = digest(
            &serde_json::to_vec(&(action, &destination, state, context, &next))
                .map_err(|_| Error::Conflict)?,
        );
        Ok(Plan {
            action,
            destination,
            before: state.active.clone(),
            after: next,
            stamp: state.floor.clone(),
            revision,
        })
    }

    /// Caller supplies the download and package verifier. Rollback uses saved bytes only.
    pub fn apply(
        &self,
        action: Action,
        context: &Context,
        approved: &str,
        download: &[u8],
        trusted: impl FnOnce(&Path) -> bool,
    ) -> Result<Outcome> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        let state = self.idle()?;
        let plan = self.review(&state, action, context)?;
        if plan.revision != approved {
            return Err(Error::Stale);
        }
        let saved;
        let bytes = if action == Action::Rollback {
            let previous = state.previous.as_ref().ok_or(Error::Conflict)?;
            saved = read(
                &self.root.join(backup(previous.generation)),
                MAX_ARTIFACT_BYTES,
            )?;
            &saved[..]
        } else {
            download
        };
        self.replace(state, plan, context, bytes, trusted)
    }

    fn replace(
        &self,
        mut state: State,
        plan: Plan,
        context: &Context,
        bytes: &[u8],
        trusted: impl FnOnce(&Path) -> bool,
    ) -> Result<Outcome> {
        if plan.before == plan.after {
            return Ok(Outcome::Unchanged);
        }
        let file = if let Some(build) = &plan.after {
            build.check(bytes)?;
            let temp = staged(&self.root, bytes)?;
            if !trusted(temp.path()) {
                return Err(Error::Untrusted);
            }
            build.check(&read(temp.path(), MAX_ARTIFACT_BYTES)?)?;
            Some(temp)
        } else {
            None
        };
        // A platform prompt can outlive the signed catalog or the reviewed files.
        // Recompute the full selection before publishing even the pending record.
        if self.plan(plan.action, context)?.revision != plan.revision {
            return Err(Error::Stale);
        }
        let old = self.root.join(backup(state.generation));
        if regular(&old)? {
            return Err(Error::Conflict);
        }
        state.pending = Some(Pending { next: plan.after });
        self.save(&state)?;
        if state.active.is_some() {
            fs::rename(&plan.destination, old)?;
        }
        if let Some(file) = file {
            file.persist_noclobber(plan.destination)
                .map_err(|e| e.error)?;
        }
        self.finish()
    }

    /// Complete a verified placement, or restore the exact prior file after an interrupted rename.
    pub fn recover(&self) -> Result<Outcome> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        self.finish()
    }

    fn finish(&self) -> Result<Outcome> {
        let mut state = self.state()?;
        if state.suite.as_ref().is_some_and(|s| s.pending.is_some()) {
            return Err(Error::Recovery);
        }
        let Some(pending) = state.pending.take() else {
            return Ok(Outcome::Unchanged);
        };
        let active = self.root.join(ACTIVE);
        let old = self.root.join(backup(state.generation));
        let current = if regular(&active)? {
            Some(read(&active, MAX_ARTIFACT_BYTES)?)
        } else {
            None
        };
        let moved = regular(&old)?;
        if moved {
            state
                .active
                .as_ref()
                .ok_or(Error::Conflict)?
                .check(&read(&old, MAX_ARTIFACT_BYTES)?)?;
        }
        let outcome = match (current, &pending.next) {
            (Some(bytes), _) if !moved && state.active.is_some() => {
                state
                    .active
                    .as_ref()
                    .ok_or(Error::Conflict)?
                    .check(&bytes)?;
                Outcome::Restored
            }
            (None, Some(_)) => {
                if state.active.is_some() {
                    if !moved {
                        return Err(Error::Conflict);
                    }
                    fs::rename(old, active)?;
                }
                Outcome::Restored
            }
            // After a removal rename the live slot must be empty. An unknown
            // arrival belongs to neither side of the journal.
            (Some(_), None) => return Err(Error::Conflict),
            (bytes, next) => {
                if moved != state.active.is_some() {
                    return Err(Error::Conflict);
                }
                if let (Some(bytes), Some(build)) = (bytes, next) {
                    build.check(&bytes)?;
                }
                state.previous = state.active.take().map(|build| Saved {
                    generation: state.generation,
                    build,
                });
                state.active = pending.next;
                state.generation += 1;
                Outcome::Committed
            }
        };
        self.save(&state)?;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod transaction_tests;
