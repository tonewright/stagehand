//! Persist Backline's reserved ID before registration. A lost reply can
//! publish only this exact, still unused binding, never another at its path.
use super::{Authority, Location, Record, Registry};
use crate::{backline::*, revision};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Start {
    pub manager: Authority,
    pub selection: Target,
    approval: String,
    identity: [u64; 2],
    // Older checkpoints used a nonce and recorded the ID only after commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nonce: Option<[u8; 16]>,
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reservation: Option<String>,
}

impl Start {
    fn binding_id(&self) -> Result<&str> {
        match (&self.reservation, &self.id) {
            (Some(id), None) | (None, Some(id)) => Ok(id),
            _ => Err(Error::RegistrationUncertain),
        }
    }
}

impl Registry {
    pub(crate) fn registration(
        &self,
        selection: &Target,
    ) -> Result<(RegistrationPlan, LookupGuard)> {
        self.separate(selection)?;
        if self.start_for(selection.game, &selection.root)?.is_some() {
            return Err(Error::RecoveryRequired);
        }
        let plan = self.store.review_registration(selection)?;
        let guard = self.store.lookup_guarded(selection.game, &selection.root)?;
        self.check_vacant(&guard)?;
        if !plan.prior_bindings.is_empty()
            || guard.directory_identity() != Some(plan.directory_identity)
        {
            return Err(Error::Blocked);
        }
        if matches!(self.authority, Authority::Native { .. })
            && (selection.placement != Placement::GameLocal
                || !selection.game.supports_standalone(selection.placement)
                || super::occupied(
                    selection.game,
                    &super::binaries(&Location::from(selection))?,
                )?)
        {
            return Err(Error::Blocked);
        }
        Ok((plan, guard))
    }

    // A reservation does not exclude other writers. A different path
    // spelling must not let another caller register the same client slot.
    // Only the original request may resolve the checkpoint via start_at.
    pub(crate) fn check_vacant(&self, guard: &LookupGuard) -> Result<()> {
        let identity = guard.directory_identity().ok_or(Error::Blocked)?;
        if !guard.bindings().is_empty() {
            return Err(Error::Blocked);
        }
        if self.starts()?.iter().any(|s| s.identity == identity) {
            return Err(Error::Blocked);
        }
        Ok(())
    }

    pub fn starts(&self) -> Result<Vec<Start>> {
        let mut starts = Vec::new();
        for entry in fs::read_dir(&self.path)? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "start") {
                let start = self.read_checked::<Start>(&path)?.ok_or(Error::Record)?;
                if self.start_path(start.selection.game, &start.selection.root)? != path {
                    return Err(Error::Record);
                }
                starts.push(start);
            }
        }
        Ok(starts)
    }

    fn start_path(&self, game: Game, root: &Path) -> Result<PathBuf> {
        let key = revision(&("register/1", game, root))?;
        Ok(self.path.join(format!("{key}.start")))
    }

    pub(crate) fn start_for(&self, game: Game, root: &Path) -> Result<Option<Start>> {
        let start: Option<Start> = self.read_checked(&self.start_path(game, root)?)?;
        if let Some(s) = &start
            && (s.selection.game != game || s.selection.root != root)
        {
            return Err(Error::Record);
        }
        Ok(start)
    }

    pub(crate) fn start_at(&self, loc: &Location) -> Result<Option<Start>> {
        let start = self.start_for(loc.game, &loc.root)?;
        if let Some(s) = &start
            && (s.manager != self.authority || s.selection.environment != loc.environment)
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
        drop(guard);
        let reservation = self.store.reserve_registration(&selection, &approval)?;
        let start = Start {
            manager: self.authority.clone(),
            selection,
            approval,
            identity: plan.directory_identity,
            nonce: None,
            id: None,
            reservation: Some(reservation),
        };
        let path = self.start_path(start.selection.game, &start.selection.root)?;
        self.write_checked(&path, &start, true)?;
        Ok(start)
    }

    fn bind(&self, start: &Start) -> Result<()> {
        let id = start.reservation.as_deref().ok_or(Error::Record)?;
        self.store
            .register_reserved(start.selection.clone(), &start.approval, id)?;
        Ok(())
    }

    pub(crate) fn register_fresh(&self, selection: Target, approval: String) -> Result<Record> {
        let start = self.reserve(selection, approval)?;
        self.bind(&start)?;
        self.publish(&start, true)
    }

    fn lookup(&self, start: &Start) -> Result<LookupGuard> {
        let guard = self
            .store
            .lookup_guarded(start.selection.game, &start.selection.root)?;
        if guard.directory_identity() != Some(start.identity) {
            return Err(Error::Stale);
        }
        Ok(guard)
    }

    pub(crate) fn review_start(&self, start: &Start) -> Result<Option<String>> {
        let guard = self.lookup(start)?;
        if guard.bindings().is_empty() {
            // A legacy saved ID is evidence of a committed binding.
            if start.id.is_some() {
                return Err(Error::Stale);
            }
            return Ok(None);
        }
        if guard.bindings() != [start.binding_id()?] {
            return Err(Error::RegistrationUncertain);
        }
        drop(guard);
        Ok(Some(self.publish(start, false)?.id))
    }

    fn clear(&self, start: &Start) -> Result<()> {
        fs::remove_file(self.start_path(start.selection.game, &start.selection.root)?)?;
        self.sync()
    }

    // Only perform the reviewed effect. In particular a late registration
    // must not turn an approved cancellation into publication.
    pub(crate) fn settle_start(&self, start: &Start, bound: bool) -> Result<Option<Record>> {
        if bound {
            return self.publish(start, true).map(Some);
        }
        if let Some(id) = &start.reservation {
            if !self.lookup(start)?.bindings().is_empty() {
                return Err(Error::Stale);
            }
            match self.store.cancel_registration(id, &start.approval) {
                // Superseded, already cancelled or consumed before publication.
                Ok(()) | Err(Error::Stale) => (),
                Err(e) => return Err(e),
            }
        }
        let guard = self.lookup(start)?;
        if start.id.is_some() || !guard.bindings().is_empty() {
            return Err(Error::Stale);
        }
        self.clear(start)?;
        Ok(None)
    }

    /// Complete or cancel one interrupted registration. One whose folder cannot be asked about now is left as it is.
    pub(crate) fn finish_start(&self, start: &Start) -> Result<()> {
        if let Ok(bound) = self.review_start(start) {
            self.settle_start(start, bound.is_some())?;
            return Ok(());
        }
        let Some(id) = &start.reservation else {
            return Ok(());
        };
        if self.store.forget_gone(id)? {
            self.clear(start)?;
        }
        Ok(())
    }

    fn publish(&self, start: &Start, apply: bool) -> Result<Record> {
        let target = &start.selection;
        let id = start.binding_id()?;
        let install = self.store.target(id)?;
        let guard = install.read_guard()?;
        let actual = guard.registration()?;
        let status = install.status(&Snapshot::capture())?;
        if actual.id != id
            || actual.target != *target
            || actual.directory_identity != start.identity
            || actual.bindings != [id]
            || actual.view != status.view
            || status.bindings != actual.bindings
            || status.id != id
            || status.placement != target.placement
            || status.runtime.is_some()
            || status.layout.is_some()
            || status.generation != 0
            || status.release.is_some()
            || status.development.is_some()
            || guard.origin().is_some()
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
        if apply {
            self.clear(start)?;
        }
        Ok(record)
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
#[path = "registration_tests.rs"]
mod tests;
