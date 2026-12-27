use super::{
    Change,
    registry::{Record, Registry},
};
use crate::revision::revision;
use crate::{
    backline::*,
    game::{self, Operation},
    native::{self, Outcome},
};
use serde_json::{Value, json};

impl Registry {
    pub(super) fn registration(
        &self,
        selection: &Target,
    ) -> Result<(RegistrationPlan, LookupGuard)> {
        self.separate(selection)?;
        if self.start_for(selection.game, &selection.root)?.is_some() {
            return Err(Error::RecoveryRequired);
        }
        let plan = self.store.review_registration(selection)?;
        let guard = self.store.lookup_guarded(selection.game, &selection.root)?;
        if !guard.bindings().is_empty()
            || !plan.prior_bindings.is_empty()
            || guard.directory_identity() != Some(plan.directory_identity)
        {
            return Err(Error::Blocked);
        }
        Ok((plan, guard))
    }

    pub(super) fn register(
        &self,
        selection: &Target,
        revision: &str,
    ) -> Result<(Installation, Record)> {
        let install = self.store.register_reviewed(selection.clone(), revision)?;
        let record = Record {
            format: 1,
            manager: self.manager.clone(),
            id: install.id().to_owned(),
            selection: selection.clone(),
            pending: None,
        };
        self.save(&record, true)
            .map_err(|_| Error::RegistrationUncertain)?;
        Ok((install, record))
    }

    pub(super) fn commit(
        &self,
        record: &mut Record,
        approved: String,
        saved: native::Checkpoint,
    ) -> Result<Value> {
        record.pending = Some((approved, saved));
        self.save(record, false)?;
        let (_, saved) = record.pending.as_ref().ok_or(Error::Record)?;
        let outcome = native::apply(&self.store, &record.current(), saved, |_| true)?;
        record.pending = None;
        self.save(record, false)?;
        Ok(json!({"changed":outcome==Outcome::Committed}))
    }

    pub fn inspect(&self, id: &str) -> Result<Value> {
        let (install, record, status) = self.binding(id)?;
        Self::inspection(&install, &record, &status)
    }

    pub(super) fn inspection(
        install: &Installation,
        record: &Record,
        status: &Status,
    ) -> Result<Value> {
        let pending = install.pending_deployment()?;
        let checkpoint = record.pending.as_ref().map(|(id, _)| id);
        let mut result = json!({"status":status,"selection":record.selection,"pending":pending,"checkpoint":checkpoint});
        if status.activity == Activity::Idle
            && !status.recovery_required
            && status.retired_revision.is_none()
        {
            let guard = install.read_guard()?;
            result["registration"] = json!(guard.registration()?);
            result["inspection"] = json!(install.inspect()?);
            guard.check()?;
        }
        Ok(result)
    }

    pub fn change(&self, change: Change, approved: Option<String>) -> Result<Value> {
        // Recreate every preview under the manager lock. Backline checks its
        // own revision again inside the final write lock.
        let review = |preview: Value, ready: bool| -> Result<Option<Value>> {
            let revision = revision(&("integration-v1", &self.manager, &change, &preview))?;
            match &approved {
                None => Ok(Some(
                    json!({"ready":ready,"preview":preview,"revision":revision}),
                )),
                Some(id) if *id != revision => Err(Error::Stale),
                Some(_) if !ready => Err(Error::Blocked),
                Some(_) => Ok(None),
            }
        };
        let id = match &change {
            Change::Register { selection } => {
                let (plan, guard) = self.registration(selection)?;
                drop(guard);
                if let Some(response) =
                    review(json!({"registration":plan,"selection":selection}), true)?
                {
                    return Ok(response);
                }
                let (install, _) = self.register(selection, &plan.revision)?;
                return Ok(json!({"target":install.id()}));
            }
            Change::Deploy { target, .. }
            | Change::Paths { target }
            | Change::Unregister { target } => target,
        };
        let (install, mut record, status) = self.binding(id)?;
        if record.pending.is_some() {
            return Err(Error::RecoveryRequired);
        }
        if status.activity != Activity::Idle {
            return Err(Error::Held(status.activity));
        }
        if status.recovery_required {
            return Err(Error::RecoveryRequired);
        }
        match &change {
            Change::Register { .. } => unreachable!(),
            Change::Unregister { .. } => {
                let registration = install.read_guard()?.registration()?;
                if let Some(response) = review(
                    json!({"registration":registration,"status":status}),
                    status.release.is_none(),
                )? {
                    return Ok(response);
                }
                self.forget(&install)?;
                Ok(json!({}))
            }
            Change::Paths { .. } => {
                let plan = install.settings(Edit::Paths)?;
                if plan.bindings != [id.as_str()] {
                    return Err(Error::Blocked);
                }
                if let Some(response) = review(json!({"settings":plan,"view":status.view}), true)? {
                    return Ok(response);
                }
                Ok(json!({"changed":install.configure(Edit::Paths,&plan.revision)?}))
            }
            Change::Deploy { intent, .. }
                if record
                    .selection
                    .game
                    .supports_standalone(record.selection.placement) =>
            {
                let operation = match intent {
                    Intent::Install { release } => Operation::install(release),
                    Intent::Ensure { release } => Operation::Ensure {
                        release: release.clone(),
                    },
                    Intent::Repair => Operation::Repair,
                    Intent::Remove => Operation::Retire {
                        product: native::PROVIDER.to_owned(),
                    },
                    Intent::Disable => return Err(Error::Blocked),
                };
                let current = record.current();
                let plan = game::plan(&self.store, &current, operation)?;
                let saved = native::checkpoint(&plan);
                if let Some(response) = review(json!(plan), saved.is_ok())? {
                    return Ok(response);
                }
                self.commit(&mut record, approved.ok_or(Error::Stale)?, saved?)
            }
            Change::Deploy { intent, .. } => {
                // Managed bundles and the inert Example have no Standalone
                // inventory. A commit is still bound to the exact Backline plan.
                let plan = install.plan(intent.clone())?;
                if plan.bindings != [id.as_str()] {
                    return Err(Error::Blocked);
                }
                if let Some(response) = review(json!(plan), plan.ready())? {
                    return Ok(response);
                }
                Ok(json!(plan.apply(&install)?))
            }
        }
    }

    pub fn recover(&self, id: &str, approved: &str, expected: Option<Outcome>) -> Result<Value> {
        let (install, mut record, _) = self.binding(id)?;
        if let Some((revision, saved)) = &record.pending {
            if revision != approved {
                return Err(Error::Stale);
            }
            let current = record.current();
            let outcome = native::reconcile(&self.store, &current, saved)?;
            if expected.is_some_and(|prior| prior != outcome) {
                return Err(Error::Stale);
            }
            if outcome == Outcome::RecoveryRequired {
                native::recover(&self.store, &current, saved)?;
            }
            record.pending = None;
            self.save(&record, false)?;
            return Ok(
                json!({"committed":outcome==Outcome::Committed,"rolled_back":outcome==Outcome::RecoveryRequired}),
            );
        }
        if record
            .selection
            .game
            .supports_standalone(record.selection.placement)
        {
            return Err(Error::Stale);
        }
        install.recover_revision(approved)?;
        Ok(json!({"rolled_back":true}))
    }
}
