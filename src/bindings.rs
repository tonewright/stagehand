//! One private registry and lock for cooperative game registrations. Native
//! provider authority cannot be constructed from an external manager ID.
mod registration;
use crate::revision::revision;
use crate::{
    backline::*,
    game::{Owner, Selection},
    native::{self, Checkpoint},
};
use cap_fs_ext::MetadataExt;
pub(crate) use registration::Start;
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File, TryLockError},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAX_BINDING_RECORD_BYTES: usize = 128 * 1024;

/// Exact game root and runtime environment, including the selected Proton user.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub game: Game,
    pub root: PathBuf,
    pub environment: Environment,
}

impl From<&Target> for Location {
    fn from(target: &Target) -> Self {
        Self {
            game: target.game,
            root: target.root.clone(),
            environment: target.environment.clone(),
        }
    }
}

pub(crate) fn binaries(location: &Location) -> Result<PathBuf> {
    let files = location.game.description()?.at(&location.root)?;
    let client = files.executable(prelude::Entry::Client);
    Ok(client.parent().ok_or(Error::Record)?.to_owned())
}

// Another tool's DXGI module stands beside the Standalone runtime unless the client refuses one.
pub(crate) fn occupied(game: Game, bin: &Path) -> Result<bool> {
    let dxgi = game.refuses_dxgi().then_some("dxgi.dll");
    for file in ["d3d12.dll"].into_iter().chain(dxgi) {
        match bin.join(file).symlink_metadata() {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}

// Keep existing external records and approved revisions byte-compatible.
// The native variant has a distinct wire shape, even for the ID "overtone".
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum Authority {
    Manager(String),
    Native { provider: String },
}

impl Authority {
    pub fn manager_id(&self) -> Result<&str> {
        match self {
            Self::Manager(id) => Ok(id),
            Self::Native { .. } => Err(Error::Blocked),
        }
    }
}

pub(crate) struct Registry {
    pub store: Deployment,
    pub authority: Authority,
    path: PathBuf,
    _lock: File,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    pub format: u32,
    pub id: String,
    pub manager: Authority,
    pub selection: Target,
    pub pending: Option<(String, Checkpoint)>,
}

impl Record {
    /// One runtime provider. Manager IDs are never product references.
    pub fn current(&self) -> Selection {
        Selection {
            id: self.id.clone(),
            target: self.selection.clone(),
            owner: Owner::Backline,
            users: [(self.id.clone(), [native::PROVIDER.to_owned()].into())].into(),
        }
    }
}

fn regular(path: &Path) -> Result<File> {
    if !path.symlink_metadata()?.is_file() {
        return Err(Error::Record);
    }
    let file = File::open(path)?;
    if cap_std::fs::Metadata::from_file(&file)?.nlink() != 1 {
        return Err(Error::Record);
    }
    Ok(file)
}

impl Registry {
    pub fn open(store: Deployment, manager: String) -> Result<Self> {
        Self::open_as(store, Authority::Manager(manager))
    }

    pub fn provider() -> Result<Self> {
        Self::open_as(
            Deployment::open_user()?,
            Authority::Native {
                provider: native::PROVIDER.to_owned(),
            },
        )
    }

    fn open_as(store: Deployment, authority: Authority) -> Result<Self> {
        #[cfg(windows)]
        let parent = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        #[cfg(not(windows))]
        let parent = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")));
        let parent = parent
            .filter(|p| p.is_absolute())
            .ok_or(Error::SharedStoreRequired)?
            .canonicalize()?;
        let path = parent.join("stagehand-integrations");
        let mut options = fs::DirBuilder::new();
        let builder = &mut options;
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            result => result?,
        }
        if !path.symlink_metadata()?.is_dir() || path.canonicalize()? != path {
            return Err(Error::Record);
        }
        let lock_path = path.join("manager.lock");
        let lock = match File::create_new(&lock_path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => regular(&lock_path)?,
            result => result?,
        };
        lock.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => Error::Busy,
            TryLockError::Error(e) => Error::Io(e),
        })?;
        Ok(Self {
            store,
            authority,
            path,
            _lock: lock,
        })
    }

    pub fn separate(&self, target: &Target) -> Result<()> {
        let mut paths = vec![&target.root, &target.library];
        if let Environment::Proton { prefix, .. } = &target.environment {
            paths.push(prefix)
        }
        for path in paths {
            let path = path.canonicalize()?;
            if self.path.starts_with(&path) || path.starts_with(&self.path) {
                return Err(Error::Blocked);
            }
        }
        Ok(())
    }

    // IDs must come from Backline or a single filename in this registry.
    fn suffix(&self) -> &str {
        match self.authority {
            Authority::Manager(_) => "json",
            Authority::Native { .. } => "provider",
        }
    }

    fn binding_path(&self, id: &str) -> PathBuf {
        self.path.join(format!("{id}.{}", self.suffix()))
    }

    pub fn ids(&self) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(&self.path)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == self.suffix()) {
                ids.push(
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .ok_or(Error::Record)?
                        .to_owned(),
                );
            }
        }
        ids.sort();
        Ok(ids)
    }

    // Only on RecoveryRequired. A normal lookup must never be replaced
    // with an unguarded path search or an imported product identity.
    pub fn pending_id(&self, loc: &Location) -> Result<String> {
        let mut found = None;
        for id in self.ids()? {
            let Ok((_, record, _)) = self.binding(&id) else {
                continue;
            };
            if record.pending.is_some()
                && record.selection.root == loc.root
                && record.selection.game == loc.game
                && record.selection.environment == loc.environment
            {
                if found.is_some() {
                    return Err(Error::Record);
                }
                found = Some(record.id);
            }
        }
        found.ok_or(Error::RecoveryRequired)
    }
    pub(crate) fn read_record(&self, id: &str) -> Result<Record> {
        let record: Record = self
            .read_checked(&self.binding_path(id))?
            .ok_or(Error::Blocked)?;
        if record.format != 1 || record.id != id {
            return Err(Error::Record);
        }
        if record.manager != self.authority {
            return Err(Error::Blocked);
        }
        Ok(record)
    }

    // Match private evidence before opening any Backline receipt. A peer may
    // be held or pending. Its installation is unrelated to this status read.
    pub(crate) fn exact_record(&self, target: &Target) -> Result<Record> {
        if self.start_for(target.game, &target.root)?.is_some() {
            return Err(Error::RecoveryRequired);
        }
        let mut found = None;
        for id in self.ids()? {
            let record = self.read_record(&id)?;
            if record.selection.game != target.game || record.selection.root != target.root {
                continue;
            }
            if record.selection != *target || found.is_some() {
                return Err(Error::Stale);
            }
            found = Some(record);
        }
        found.ok_or(Error::Blocked)
    }

    pub fn owned(&self, id: &str) -> Result<(Installation, Record)> {
        let install = self.store.target(id)?;
        let record = self.read_record(install.id())?;
        if self
            .start_for(record.selection.game, &record.selection.root)?
            .is_some()
        {
            return Err(Error::RecoveryRequired);
        }
        Ok((install, record))
    }

    pub fn binding(&self, id: &str) -> Result<(Installation, Record, Status)> {
        let (install, record) = self.owned(id)?;
        let status = install.status(&Snapshot::capture())?;
        if status.bindings != [id]
            || status.placement != record.selection.placement
            || status.development.is_some() && matches!(self.authority, Authority::Manager(_))
        {
            return Err(Error::Blocked);
        }
        Ok((install, record, status))
    }

    pub(crate) fn new_record(&self, install: &Installation, selection: &Target) -> Record {
        Record {
            format: 1,
            manager: self.authority.clone(),
            id: install.id().to_owned(),
            selection: selection.clone(),
            pending: None,
        }
    }

    pub fn save(&self, record: &Record, fresh: bool) -> Result<()> {
        self.write_checked(&self.binding_path(&record.id), record, fresh)
    }

    pub(crate) fn read_checked<T: serde::de::DeserializeOwned + Serialize>(
        &self,
        path: &Path,
    ) -> Result<Option<T>> {
        let mut bytes = Vec::new();
        let file = match regular(path) {
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        file.take(MAX_BINDING_RECORD_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_BINDING_RECORD_BYTES {
            return Err(Error::Record);
        }
        let (record, hash): (T, String) =
            serde_json::from_slice(&bytes).map_err(|_| Error::Record)?;
        if hash != revision(&record)? {
            return Err(Error::Record);
        }
        Ok(Some(record))
    }

    pub(crate) fn write_checked(
        &self,
        path: &Path,
        record: &impl Serialize,
        fresh: bool,
    ) -> Result<()> {
        let bytes = serde_json::to_vec(&(record, revision(record)?)).map_err(|_| Error::Record)?;
        if bytes.len() > MAX_BINDING_RECORD_BYTES {
            return Err(Error::Record);
        }
        let mut file = tempfile::NamedTempFile::new_in(&self.path)?;
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        if fresh {
            file.persist_noclobber(path)
        } else {
            file.persist(path)
        }
        .map_err(|e| e.error)?;
        self.sync()
    }

    pub(crate) fn sync(&self) -> Result<()> {
        #[cfg(unix)]
        File::open(&self.path)?.sync_all()?;
        Ok(())
    }

    pub fn forget(&self, install: &Installation) -> Result<()> {
        install.unregister()?;
        self.unlist(install.id())
    }

    fn unlist(&self, id: &str) -> Result<()> {
        fs::remove_file(self.binding_path(id))?;
        self.sync()
    }

    /// Whether nothing is left at this binding to deploy to or give back. An interrupted change of one that stands
    /// is undone.
    pub fn let_go(&self, id: &str) -> Result<bool> {
        if self.store.forget_gone(id)? {
            self.unlist(id)?;
            return Ok(true);
        }
        let install = self.store.target(id)?;
        if install.pending_deployment()?.is_some() {
            // A refusal keeps the journal. Every later operation on this game then says so.
            let _ = install.recover();
        }
        Ok(false)
    }

    pub fn rebind(&self, target: &Target) -> Result<()> {
        self.separate(target)?;
        // A change cut short is undone only once its folder is found again.
        let Some(id) = self.store.bound(target)? else {
            return Ok(());
        };
        let Ok(mut record) = self.read_record(&id) else {
            return Ok(());
        };
        self.store.rebind(target)?;
        if record.selection != *target {
            record.selection = target.clone();
            self.save(&record, false)?;
        }
        Ok(())
    }
}
