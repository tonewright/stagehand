//! Write ahead of the first irreversible boundary. An empty-slot approval
//! cannot identify a later binding. Only Backline's returned ID can do that.
use super::{Location, Registry, registry::Record};
use crate::{backline::*, revision};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Start {
    pub manager: String,
    pub selection: Target,
    approval: String,
    identity: [u64; 2],
    nonce: [u8; 16],
    pub id: Option<String>,
}

impl Registry {
    // An unbound checkpoint has no Backline ID yet. A different path
    // spelling must not let another caller register the same client slot.
    // Only the original request may resolve the checkpoint via start_at.
    pub(super) fn check_vacant(&self, guard: &LookupGuard) -> Result<()> {
        let identity = guard.directory_identity().ok_or(Error::Blocked)?;
        if !guard.bindings().is_empty() {
            return Err(Error::Blocked);
        }
        for entry in fs::read_dir(&self.path)? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "start")
                && let Some(start) = self.read_checked::<Start>(&path)?
                && start.identity == identity
            {
                return Err(Error::Blocked);
            }
        }
        Ok(())
    }

    fn start_path(&self, game: Game, root: &Path) -> Result<PathBuf> {
        let key = revision(&("register/1", game, root))?;
        Ok(self.path.join(format!("{key}.start")))
    }

    pub(super) fn start_for(&self, game: Game, root: &Path) -> Result<Option<Start>> {
        let start: Option<Start> = self.read_checked(&self.start_path(game, root)?)?;
        if let Some(s) = &start
            && (s.selection.game != game || s.selection.root != root)
        {
            return Err(Error::Record);
        }
        Ok(start)
    }

    pub(super) fn start_at(&self, loc: &Location) -> Result<Option<Start>> {
        let start = self.start_for(loc.game, &loc.root)?;
        if let Some(s) = &start
            && (s.manager != self.manager || s.selection.environment != loc.environment)
        {
            return Err(Error::Blocked);
        }
        Ok(start)
    }

    fn reserve(&self, selection: Target, approval: String) -> Result<Start> {
        let (plan, guard) = self.registration(&selection)?;
        if approval != plan.revision {
            return Err(Error::Stale);
        }
        let start = Start {
            manager: self.manager.clone(),
            selection,
            approval,
            identity: plan.directory_identity,
            nonce: ring::rand::generate(&ring::rand::SystemRandom::new())
                .map_err(|_| Error::Record)?
                .expose(),
            id: None,
        };
        let path = self.start_path(start.selection.game, &start.selection.root)?;
        self.write_checked(&path, &start, true)?;
        drop(guard);
        Ok(start)
    }

    fn bind(&self, start: &mut Start) -> Result<()> {
        let path = self.start_path(start.selection.game, &start.selection.root)?;
        let install = self
            .store
            .register_reviewed(start.selection.clone(), &start.approval)?;
        start.id = Some(install.id().to_owned());
        self.write_checked(&path, start, false)
            .map_err(|_| Error::RegistrationUncertain)
    }

    pub(super) fn begin_install(&self, selection: Target, approval: String) -> Result<Record> {
        let mut start = self.reserve(selection, approval)?;
        self.bind(&mut start)?;
        self.settle_start(&start, true)?.ok_or(Error::Stale)
    }

    // Before publication, review only. On apply repeat every check under a
    // fresh guard. Both outcomes touch only the private manager registry.
    pub(super) fn settle_start(&self, start: &Start, apply: bool) -> Result<Option<Record>> {
        let target = &start.selection;
        let path = self.start_path(target.game, &target.root)?;
        let clear = || -> Result<()> {
            if apply {
                fs::remove_file(&path)?;
                self.sync()?;
            }
            Ok(())
        };
        let Some(id) = &start.id else {
            let guard = self.store.lookup_guarded(target.game, &target.root)?;
            if !guard.bindings().is_empty() {
                return Err(Error::RegistrationUncertain);
            }
            if guard.directory_identity() != Some(start.identity) {
                return Err(Error::Stale);
            }
            clear()?;
            return Ok(None);
        };
        let install = self.store.target(id)?;
        let guard = install.read_guard()?;
        let actual = guard.registration()?;
        let status = install.status(&Snapshot::capture())?;
        if actual.id != *id
            || actual.target != *target
            || actual.directory_identity != start.identity
            || actual.bindings != [id.as_str()]
            || status.generation != 0
            || status.release.is_some()
            || status.last_revision.is_some()
            || status.recovery_required
            || status.activity != Activity::Idle
            || status.retired_revision.is_some()
            || install.pending_deployment()?.is_some()
        {
            return Err(Error::Stale);
        }
        let record = self.new_record(&install, target);
        let previous: Option<Record> = self.read_checked(&self.binding_path(id))?;
        if let Some(previous) = previous {
            if revision(&previous)? != revision(&record)? {
                return Err(Error::Record);
            }
        } else if apply {
            self.save(&record, true)?;
        }
        guard.check()?;
        clear()?;
        Ok(Some(record))
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
#[path = "registration_tests.rs"]
mod tests;
