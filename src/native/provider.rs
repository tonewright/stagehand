//! Trusted launcher and desktop callers share the Overtone provider. The
//! host still owns its consumer inventory, approval and deployment checkpoint.
use super::{Checkpoint, Outcome, PROVIDER, exclusive, reconcile, sole_provider};
use crate::{
    backline::{Error, Registration, Result, Snapshot, Status, Target},
    bindings::{Location, Registry, Start},
    game::{self, Selection},
    revision,
};
use serde::Serialize;

/// A short exclusive lease over Stagehand registration evidence. Release it
/// before prompting, downloading, starting a game or entering host callbacks.
pub struct Bindings(Registry);

/// A verified snapshot of the sole Overtone reference. Refresh under the
/// product reference lock before work. This is not a deployment approval.
#[derive(Debug)]
pub struct Binding(Selection);

impl Binding {
    // Reopen private provider evidence even if the caller kept this snapshot.
    // game::plan checks the physical registration on the returned store.
    pub(crate) fn checked_store(&self) -> Result<crate::backline::Deployment> {
        let bindings = Bindings::open_user()?;
        let (_, current) = bindings.recorded(self.id())?;
        if current.target != *self.target() {
            return Err(Error::Stale);
        }
        Ok(bindings.0.store)
    }

    pub fn id(&self) -> &str {
        &self.0.id
    }
    pub fn target(&self) -> &Target {
        &self.0.target
    }
    pub fn selection(&self) -> &Selection {
        &self.0
    }
    pub fn into_selection(self) -> Selection {
        self.0
    }
}

/// Consent covers only registration of an empty, unclaimed runtime slot.
#[derive(Debug, Serialize)]
pub struct RegistrationReview {
    pub target: Target,
    pub directory_identity: [u64; 2],
    pub revision: String,
}

/// A saved ID permits completing publication of that exact unused binding.
/// With no ID, only a still-unbound checkpoint can be cleared.
#[derive(Debug, PartialEq, Serialize)]
pub struct RegistrationRecovery {
    pub target: Target,
    pub binding_id: Option<String>,
    pub revision: String,
}

impl Bindings {
    /// Use the same per-user store from every trusted host and worktree.
    pub fn open_user() -> Result<Self> {
        Ok(Self(Registry::provider()?))
    }

    fn review(&self, target: &Target) -> Result<(RegistrationReview, String)> {
        let (plan, _guard) = self.0.registration(target)?;
        let revision = revision(&("provider-registration/1", PROVIDER, target, &plan))?;
        Ok((
            RegistrationReview {
                target: target.clone(),
                directory_identity: plan.directory_identity,
                revision,
            },
            plan.revision,
        ))
    }

    pub fn review_registration(&self, target: &Target) -> Result<RegistrationReview> {
        Ok(self.review(target)?.0)
    }

    /// Revalidate the approved selection. Never adopt a pre-existing binding.
    pub fn register(&self, target: Target, approved: &str) -> Result<Binding> {
        let (fresh, inner) = self.review(&target)?;
        if fresh.revision != approved {
            return Err(Error::Stale);
        }
        let record = self.0.register_fresh(target, inner)?;
        self.open_binding(&record.id)
    }

    fn recorded(&self, id: &str) -> Result<(crate::backline::Installation, Selection)> {
        let (install, record) = self.0.owned(id)?;
        if record.pending.is_some() {
            return Err(Error::RecoveryRequired);
        }
        Ok((install, record.current()))
    }

    /// Verify the original target, physical registration, guest view, idle
    /// state and exclusive provider. Inspect drift separately when planning.
    pub fn open_binding(&self, id: &str) -> Result<Binding> {
        let (install, current) = self.recorded(id)?;
        let (_guard, status, _) = game::checked_registration(&install, &current)?;
        exclusive(&current, &status)?;
        Ok(Binding(current))
    }

    /// Read the committed receipt for this exact native target, even during Play.
    /// Checks registration and provider ownership, without inspecting deployed
    /// files or observing a session. Grants no lease, launch or write authority.
    pub fn status(&self, target: &Target) -> Result<Status> {
        Ok(self.registration_status(target, &Snapshot::capture())?.1)
    }

    /// Sample provider-verified registration and status together, including
    /// during Play. Compare the ID, physical directory, view and binding set
    /// with the host's saved evidence. The sample grants no lease or authority.
    pub fn registration_status(
        &self,
        target: &Target,
        snapshot: &Snapshot,
    ) -> Result<(Registration, Status)> {
        let record = self.0.exact_record(target)?;
        if record.pending.is_some() {
            return Err(Error::RecoveryRequired);
        }
        let install = self.0.store.target(&record.id)?;
        let (registration, status) = install.registration_status(snapshot)?;
        let current = record.current();
        game::verify_registration(&registration, &current, &status)?;
        sole_provider(&current, &status)?;
        Ok((registration, status))
    }

    fn inventory_ids(&self) -> Result<Vec<String>> {
        if !self.pending_registrations()?.is_empty() {
            return Err(Error::RecoveryRequired);
        }
        self.0.ids()
    }

    /// All native bindings in stable ID order. Fail closed on any unfinished
    /// registration or unverified entry. Never enumerate third-party claims.
    pub fn bindings(&self) -> Result<Vec<Binding>> {
        self.inventory_ids()?
            .into_iter()
            .map(|id| self.open_binding(&id))
            .collect()
    }

    /// Every registered game in ID order, once what an earlier run left unfinished is finished or undone by the
    /// layer that recorded it. A game whose folder is gone or replaced is let go of. One that cannot be reached or
    /// recovered now stays registered and listed, so only its own operations fail. Call it with no reservation held.
    pub fn settle(&self) -> Result<Vec<Selection>> {
        for start in self.0.starts()? {
            if start.manager == self.0.authority {
                self.0.finish_start(&start)?;
            }
        }
        let mut held = Vec::new();
        for id in self.0.ids()? {
            if !self.0.let_go(&id)? {
                held.push(self.0.read_record(&id)?.current());
            }
        }
        Ok(held)
    }

    /// Follow a registered game whose folder was renamed or whose library moved, by the folder's physical
    /// identity. Nothing happens where this provider holds no binding there. No game file changes.
    pub fn rebind(&self, target: &Target) -> Result<()> {
        self.0.rebind(target)
    }

    /// Reconcile one saved binding and return the complete current inventory
    /// in ID order. Only that binding may have a pending deployment. Every
    /// peer must pass ordinary idle verification. No writes or retries.
    pub fn bindings_for_recovery(
        &self,
        id: &str,
        saved: &Checkpoint,
    ) -> Result<(Vec<Binding>, Outcome)> {
        let mut outcome = None;
        let bindings = self
            .inventory_ids()?
            .into_iter()
            .map(|peer| {
                if peer != id {
                    return self.open_binding(&peer);
                }
                let (binding, reconciled) = self.open_for_recovery(id, saved)?;
                outcome = Some(reconciled);
                Ok(binding)
            })
            .collect::<Result<_>>()?;
        Ok((bindings, outcome.ok_or(Error::Stale)?))
    }

    /// A pending Backline journal excludes ordinary inspection. Only the
    /// saved checkpoint can validate the original binding in that state.
    pub fn open_for_recovery(&self, id: &str, saved: &Checkpoint) -> Result<(Binding, Outcome)> {
        let (_, current) = self.recorded(id)?;
        let outcome = reconcile(&self.0.store, &current, saved)?;
        Ok((Binding(current), outcome))
    }

    /// Diagnostic targets only. These confer no ownership.
    pub fn pending_registrations(&self) -> Result<Vec<Target>> {
        Ok(self
            .0
            .starts()?
            .into_iter()
            .filter(|s| s.manager == self.0.authority)
            .map(|s| s.selection)
            .collect())
    }

    fn interrupted(&self, target: &Target) -> Result<Start> {
        let start = self
            .0
            .start_at(&Location::from(target))?
            .ok_or(Error::Stale)?;
        if start.selection != *target {
            return Err(Error::Stale);
        }
        Ok(start)
    }

    pub fn review_registration_recovery(&self, target: &Target) -> Result<RegistrationRecovery> {
        let start = self.interrupted(target)?;
        let binding_id = self.0.review_start(&start)?;
        Ok(RegistrationRecovery {
            target: target.clone(),
            revision: revision(&(&start, &binding_id))?,
            binding_id,
        })
    }

    /// Verify every other native binding in ID order while this registration
    /// is interrupted. Compare the resulting inventory to the host approval
    /// under the reference lock before calling `recover_registration`.
    pub fn registration_peers(&self, review: &RegistrationRecovery) -> Result<Vec<Binding>> {
        if &self.review_registration_recovery(&review.target)? != review {
            return Err(Error::Stale);
        }
        if self.pending_registrations()? != std::slice::from_ref(&review.target) {
            return Err(Error::RecoveryRequired);
        }
        // The provider file can already exist if publication stopped before
        // clearing the registration checkpoint. review_start verified it.
        self.0
            .ids()?
            .into_iter()
            .filter(|id| Some(id) != review.binding_id.as_ref())
            .map(|id| self.open_binding(&id))
            .collect()
    }

    /// Never calls register, edits preferences or deploys runtime files.
    pub fn recover_registration(&self, target: &Target, approved: &str) -> Result<Option<Binding>> {
        let start = self.interrupted(target)?;
        let binding_id = self.0.review_start(&start)?;
        if revision(&(&start, &binding_id))? != approved {
            return Err(Error::Stale);
        }
        self.0
            .settle_start(&start, binding_id.is_some())?
            .map(|record| self.open_binding(&record.id))
            .transpose()
    }
}
