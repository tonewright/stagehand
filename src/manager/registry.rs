//! One cooperative manager per fresh registration. Never infer authority
//! from equivalent paths, an existing receipt or a caller's product list.
use crate::revision::revision;
use crate::{
    backline::*,
    game::{Owner, Selection},
    native::{self, Checkpoint},
};
use cap_fs_ext::MetadataExt;
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File, TryLockError},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub(super) struct Registry {
    pub store: Deployment,
    pub manager: String,
    pub(super) path: PathBuf,
    _lock: File,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub format: u32,
    pub id: String,
    pub manager: String,
    pub selection: Target,
    pub pending: Option<(String, Checkpoint)>,
}

impl Record {
    /// The CLI manages exactly one Overtone runtime reference. The external
    /// manager is checked separately and never provided as a native owner.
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
            manager,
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

    // Only use the validated ID returned by Backline to construct filenames.
    pub(super) fn binding_path(&self, id: &str) -> PathBuf {
        self.path.join(format!("{id}.json"))
    }

    // Only on RecoveryRequired. A normal lookup must never be replaced
    // with an unguarded path search or an imported product identity.
    pub fn pending_id(&self, loc: &super::Location) -> Result<String> {
        let mut found = None;
        for entry in fs::read_dir(&self.path)? {
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or(Error::Record)?;
            let Ok((_, record, _)) = self.binding(id) else {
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
    pub fn binding(&self, id: &str) -> Result<(Installation, Record, Status)> {
        let install = self.store.target(id)?;
        let record: Record = self
            .read_checked(&self.binding_path(install.id()))?
            .ok_or(Error::Blocked)?;
        if record.format != 1 || record.id != id {
            return Err(Error::Record);
        }
        if record.manager != self.manager {
            return Err(Error::Blocked);
        }
        if self
            .start_for(record.selection.game, &record.selection.root)?
            .is_some()
        {
            return Err(Error::RecoveryRequired);
        }
        let status = install.status(&Snapshot::capture())?;
        if status.bindings != [id] || status.placement != record.selection.placement {
            return Err(Error::Blocked);
        }
        Ok((install, record, status))
    }

    pub(super) fn new_record(&self, install: &Installation, selection: &Target) -> Record {
        Record {
            format: 1,
            manager: self.manager.clone(),
            id: install.id().to_owned(),
            selection: selection.clone(),
            pending: None,
        }
    }

    pub fn save(&self, record: &Record, fresh: bool) -> Result<()> {
        self.write_checked(&self.binding_path(&record.id), record, fresh)
    }

    pub(super) fn read_checked<T: serde::de::DeserializeOwned + Serialize>(
        &self,
        path: &Path,
    ) -> Result<Option<T>> {
        let mut bytes = Vec::new();
        let file = match regular(path) {
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        file.take(131073).read_to_end(&mut bytes)?;
        if bytes.len() > 131072 {
            return Err(Error::Record);
        }
        let (record, hash): (T, String) =
            serde_json::from_slice(&bytes).map_err(|_| Error::Record)?;
        if hash != revision(&record)? {
            return Err(Error::Record);
        }
        Ok(Some(record))
    }

    pub(super) fn write_checked(
        &self,
        path: &Path,
        record: &impl Serialize,
        fresh: bool,
    ) -> Result<()> {
        let bytes = serde_json::to_vec(&(record, revision(record)?)).map_err(|_| Error::Record)?;
        if bytes.len() > 131072 {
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

    pub(super) fn sync(&self) -> Result<()> {
        #[cfg(unix)]
        File::open(&self.path)?.sync_all()?;
        Ok(())
    }

    pub fn forget(&self, install: &Installation) -> Result<()> {
        install.unregister()?;
        fs::remove_file(self.binding_path(install.id()))?;
        Ok(())
    }
}
