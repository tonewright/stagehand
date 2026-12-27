use super::{Change, Data, Record, State};
use crate::{
    game::Selection,
    revision,
    wuwa::handoff::{Error, Request, Result, Review},
};
use cap_fs_ext::MetadataExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::windows::fs::{MetadataExt as _, OpenOptionsExt},
    path::PathBuf,
};
use tempfile::NamedTempFile;

const LIMIT: u64 = 8 << 20;
const REPARSE: u32 = 0x400;

/// The saved release outlives the latest operation, including a separate
/// delegated reclaim. Saved binaries and undo journals stay with their owners.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Ledger {
    pub latest: Option<Record>,
    release: Option<Box<Review>>,
}

impl Ledger {
    pub fn available(&self) -> Result<()> {
        if self
            .latest
            .as_ref()
            .is_some_and(|r| matches!(r.state, State::Approved | State::Started))
        {
            return Err(Error::Stale);
        }
        Ok(())
    }

    pub fn release(&self) -> Result<&Review> {
        self.release.as_deref().ok_or(Error::Stale)
    }

    pub fn require(&self, id: &str, state: State) -> Result<&Data> {
        let r = self.latest.as_ref().ok_or(Error::Stale)?;
        if r.revision != id || r.state != state {
            return Err(Error::Stale);
        }
        Ok(&r.proposal)
    }

    pub fn set(&mut self, state: State) -> Result<()> {
        let r = self.latest.as_mut().ok_or(Error::Stale)?;
        if !matches!(
            (r.state, state),
            (State::Approved, State::Started | State::Cancelled)
                | (
                    State::Started,
                    State::Completed | State::Unchanged | State::Undone
                )
        ) {
            return Err(Error::Stale);
        }
        if state == State::Completed
            && let Change::Overtone(review) = &r.proposal.change
        {
            self.release = match review.plan.request {
                Request::TakeBack { .. } => None,
                _ => Some(review.clone()),
            };
        }
        r.state = state;
        Ok(())
    }
}

pub(super) struct Store {
    pub root: PathBuf,
    path: PathBuf,
    _lock: File,
    _updater: File,
}

impl Store {
    pub fn open(current: &Selection) -> Result<Self> {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or(Error::Stale)?;
        Self::at(base, current)
    }

    fn at(base: PathBuf, current: &Selection) -> Result<Self> {
        let base = base.canonicalize()?;
        let root = base.join("Stagehand").join("wuwa");
        let bin = base.join("Overtone").join("bin");
        for path in [&current.target.root, &current.target.library] {
            let path = path.canonicalize()?;
            if [&root, &bin]
                .iter()
                .any(|dir| path.starts_with(dir) || dir.starts_with(&path))
            {
                return Err(Error::Stale);
            }
        }
        for path in [bin.parent().unwrap(), &bin, root.parent().unwrap(), &root] {
            match fs::create_dir(path) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e.into()),
            }
            let info = path.symlink_metadata()?;
            if !info.is_dir() || info.file_attributes() & REPARSE != 0 {
                return Err(Error::Stale);
            }
        }
        // Same lock as overtone-release::place. Take it before Stagehand's
        // session lock and before opening either deployment owner's store.
        let updater = Self::lock(bin.join(".lock"))?;
        let lock = Self::lock(root.join("inventory.lock"))?;
        let path = root.join(format!("{}.json", revision(&current.id)?));
        Ok(Self {
            root,
            path,
            _lock: lock,
            _updater: updater,
        })
    }

    fn lock(path: PathBuf) -> Result<File> {
        let lock = File::options()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .custom_flags(0x00200000) // FILE_FLAG_OPEN_REPARSE_POINT
            .share_mode(3)
            .open(path)?;
        let info = cap_std::fs::Metadata::from_file(&lock)?;
        if !info.is_file() || info.nlink() != 1 {
            return Err(Error::Stale);
        }
        lock.try_lock().map_err(io::Error::from)?;
        Ok(lock)
    }

    pub fn load(&self) -> Result<Ledger> {
        match self.path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Ledger::default()),
            Ok(m) if m.is_file() && m.file_attributes() & REPARSE == 0 => (),
            _ => return Err(Error::Stale),
        }
        let file = File::open(&self.path)?;
        if cap_std::fs::Metadata::from_file(&file)?.nlink() != 1 {
            return Err(Error::Stale);
        }
        let mut bytes = vec![];
        file.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(Error::Stale);
        }
        let (hash, ledger): (String, Ledger) = serde_json::from_slice(&bytes)?;
        if hash != self.checksum(&ledger)? {
            return Err(Error::Stale);
        }
        if let Some(record) = &ledger.latest
            && record.revision != revision(&record.proposal)?
        {
            return Err(Error::Stale);
        }
        Ok(ledger)
    }

    fn checksum(&self, ledger: &Ledger) -> Result<String> {
        Ok(revision(&("wuwa/approval/1", &self.path, ledger))?)
    }

    pub fn save(&self, ledger: &Ledger) -> Result<()> {
        let checksum = self.checksum(ledger)?;
        let bytes = serde_json::to_vec(&(&checksum, ledger))?;
        if bytes.len() as u64 > LIMIT {
            return Err(Error::Stale);
        }
        let mut tmp = NamedTempFile::new_in(&self.root)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&self.path).map_err(|e| e.error)?.sync_all()?;
        if self.checksum(&self.load()?)? != checksum {
            return Err(Error::Stale);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        backline::{Environment, Game, Placement, Target},
        game::Owner,
    };
    use serde_json::json;

    #[test]
    fn durable_steps_are_exclusive_and_bound_to_the_record() {
        let home = tempfile::tempdir().unwrap();
        let base = home.path().to_owned();
        let target = Target {
            game: Game::Wuwa,
            root: base.join("root"),
            library: base.join("library"),
            placement: Placement::GameLocal,
            environment: Environment::Windows,
        };
        fs::create_dir(&target.root).unwrap();
        fs::create_dir(&target.library).unwrap();
        let selected = Selection {
            target,
            owner: Owner::PendingTransfer,
            id: "one".into(),
            users: Default::default(),
        };
        let open = || Store::at(base.clone(), &selected);
        let store = open().unwrap();
        assert!(open().is_err());
        let updater = File::options()
            .read(true)
            .write(true)
            .open(base.join("Overtone/bin/.lock"))
            .unwrap();
        assert!(matches!(
            updater.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        drop(store);
        updater.try_lock().unwrap();
        assert!(open().is_err());
        drop(updater);
        let store = open().unwrap();
        let release: Review = serde_json::from_value(json!({
            "inspection":{"status":{"identity":[1,2],"key":"mock","phase":"untouched",
                "backline":{"state":"selected"},"writable":true},"files":[],"links":[],
                "compiler":"missing","tools":[],"saved":[],"config_lines":false},
            "plan":{"request":{"action":"restore","leave":[]},"identity":[1,2],
                "ready":true,"blocks":[],"notes":[],"steps":[],"recoverable":true,
                "config_lines":false,"revision":"mock"},
            "adoption_blocks":[],
            "standalone":{"version":"legacy","files":{},"options":["-dx12","-krqlv=sd"]},
            "context":"mock","generation":0
        }))
        .unwrap();
        // Recovery must retain the previous serialization and review digest.
        // An old options list does not supply external trial evidence.
        let legacy = release.standalone.as_ref().unwrap();
        assert!(legacy.trial.is_none());
        assert_eq!(
            serde_json::to_string(legacy).unwrap(),
            r#"{"version":"legacy","files":{},"options":["-dx12","-krqlv=sd"]}"#
        );
        let proposal = Data {
            selection: selected.clone(),
            nonce: "one".into(),
            inventory: "mock".into(),
            qualification: None,
            change: Change::Overtone(Box::new(release)),
        };
        let id = revision(&proposal).unwrap();
        let mut ledger = store.load().unwrap();
        ledger.latest = Some(Record {
            proposal,
            state: State::Approved,
            revision: id.clone(),
        });
        store.save(&ledger).unwrap();
        drop(store);
        let mut ledger = open().unwrap().load().unwrap();
        assert!(ledger.available().is_err());
        assert!(ledger.require("other", State::Approved).is_err());
        assert!(ledger.set(State::Completed).is_err());
        ledger.require(&id, State::Approved).unwrap();
        ledger.set(State::Started).unwrap();
        open().unwrap().save(&ledger).unwrap();
        let store = open().unwrap();
        let mut ledger = store.load().unwrap();
        assert!(ledger.set(State::Cancelled).is_err());
        assert!(ledger.require(&id, State::Approved).is_err());
        ledger.require(&id, State::Started).unwrap();
        ledger.set(State::Completed).unwrap();
        store.save(&ledger).unwrap();
        let other = store
            .root
            .join(format!("{}.json", revision(&"two").unwrap()));
        fs::copy(&store.path, &other).unwrap();
        drop(store);
        let mut other_selection = selected.clone();
        other_selection.id = "two".into();
        assert!(
            Store::at(base.clone(), &other_selection)
                .unwrap()
                .load()
                .is_err()
        );
        let store = open().unwrap();
        let mut ledger = store.load().unwrap();
        assert!(ledger.set(State::Started).is_err());
        ledger.available().unwrap();
        assert_eq!(ledger.release().unwrap().plan.revision, "mock");
        let text = fs::read_to_string(&store.path)
            .unwrap()
            .replace("completed", "approved");
        fs::write(&store.path, text).unwrap();
        assert!(store.load().is_err());
    }
}
