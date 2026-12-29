//! Trusted native runtime changes. The host refreshes protected enrollment,
//! consumer references and library requirements under its lock on every call.
use super::{acquisition::stamp, *};
use crate::{
    backline::{Deployment, DevelopmentAuthority, DevelopmentBuild, Progress, RuntimeOrigin},
    game::{self, Operation, Review},
    native::{self, Binding, Checkpoint},
};

/// A native host must supply a freshly authorized build for each review and
/// apply. Drop scoped handles before releasing the host locks.
#[derive(Clone, Copy)]
pub enum RuntimeChange<'a> {
    /// Explicit install or switch, including a new identity with identical files.
    SelectDevelopment(&'a DevelopmentBuild),
    /// Restore the exact installed build. Play requires an unchanged review.
    RepairDevelopment(&'a DevelopmentBuild),
    /// Revision from a fresh signed runtime-only acquisition after staging.
    ReturnToSigned { acquisition: &'a str },
}

impl Request {
    fn runtime_only(&self, game: crate::backline::Game) -> Result<()> {
        if self.priority != [Product::Runtime]
            || !self.installed.is_empty()
            || self.runtime.as_ref().is_none_or(|r| r.game != game)
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}

impl Bin {
    /// Read-only product compatibility check for a verified local build.
    /// Hold both host locks. Check the selected checkout, profile, provenance
    /// and outputs separately with Backline. Success grants no action.
    pub fn check_development(
        &self,
        request: &Request,
        store: &Deployment,
        build: &DevelopmentBuild,
        authority: &dyn DevelopmentAuthority,
    ) -> Result<()> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        let state = self.development_state(request, store, build)?;
        build.recheck(authority)?;
        if store.accepted_catalog()?.as_ref().map(stamp) != state.floor {
            return Err(Error::Stale);
        }
        Ok(())
    }

    // Both read-only qualification and the operation itself use the same
    // compatibility rules. A local build must never advance either floor.
    fn development_state(
        &self,
        request: &Request,
        store: &Deployment,
        build: &DevelopmentBuild,
    ) -> Result<State> {
        request.runtime_only(build.game())?;
        if request.runtime != Some(Runtime::fresh(build.game())) {
            return Err(Error::Conflict);
        }
        let state = self.idle()?;
        let floor = store.accepted_catalog()?.as_ref().map(stamp);
        if floor != state.floor
            || Stamp::reconcile(request.floors.iter().chain(&floor))? != floor.as_ref()
        {
            return Err(Error::Stale);
        }
        let mut pins = request.pinned.clone();
        if state.suite.is_some() || state.active.is_some() {
            let index = self.catalog(&state, &request.floors)?;
            state.constrain_products(request, &index, &mut Default::default(), &mut pins)?;
        }
        if build
            .contracts()
            .iter()
            .any(|(key, n)| pins.get(key).is_some_and(|v| v != n))
        {
            return Err(release::Error::Incompatible.into());
        }
        Ok(state)
    }

    /// Supply a runtime-only request with the host's current pins and floors.
    /// The verified binding supplies the prior runtime, never an installed hint.
    /// Save native::checkpoint of the approved review before applying.
    pub fn review_runtime_change(
        &self,
        request: &Request,
        binding: &Binding,
        change: RuntimeChange<'_>,
    ) -> Result<Review> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        Ok(self.change_locked(request, binding, change)?.1)
    }

    /// Repeat the complete product and game review under the updater lock.
    /// Resolve ambiguous results through the ordinary native checkpoint.
    pub fn apply_runtime_change(
        &self,
        request: &Request,
        binding: &Binding,
        change: RuntimeChange<'_>,
        saved: &Checkpoint,
        proceed: impl FnMut(Progress<'_>) -> bool,
    ) -> Result<native::Outcome> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        let (store, review) = self.change_locked(request, binding, change)?;
        Ok(native::apply_reviewed(&store, &review, saved, proceed)?)
    }

    fn change_locked(
        &self,
        request: &Request,
        binding: &Binding,
        change: RuntimeChange<'_>,
    ) -> Result<(Deployment, Review)> {
        let current = binding.selection();
        let store = binding.checked_store()?;
        let (store, mut review, product) = match change {
            RuntimeChange::ReturnToSigned { acquisition } => {
                request.runtime_only(current.target.game)?;
                let review = self.signed_review(request, &store, acquisition, current, true)?;
                (store, review, acquisition.to_owned())
            }
            RuntimeChange::SelectDevelopment(build) | RuntimeChange::RepairDevelopment(build) => {
                if build.game() != current.target.game {
                    return Err(Error::Conflict);
                }
                let state = self.development_state(request, &store, build)?;
                let scoped = store.with_development(build);
                let repair = matches!(change, RuntimeChange::RepairDevelopment(_));
                let operation = if repair {
                    Operation::Repair
                } else {
                    Operation::SelectDevelopment {
                        build: build.id().clone(),
                    }
                };
                // Backline rechecks the attached authority while planning and
                // again at commit. A scoped handle alone grants no permission.
                let review = game::plan(&scoped, current, operation)?;
                if repair
                    && review.status.origin()
                        != Some(RuntimeOrigin::Development(build.id().clone()))
                {
                    return Err(Error::Stale);
                }
                if scoped.accepted_catalog()?.as_ref().map(stamp) != state.floor {
                    return Err(Error::Stale);
                }
                let product = crate::revision(&(&self.root, state, request, build.id()))?;
                (scoped, review, product)
            }
        };
        // Scope the approval to the product inputs. A raw game-only recheck
        // cannot replay it without the bin's state and the host's fresh request.
        review.revision =
            crate::revision(&("products/runtime-change/1", product, &review.revision))?;
        Ok((store, review))
    }
}
