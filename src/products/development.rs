//! Trusted native runtime changes. The host refreshes protected enrollment,
//! consumer references and library requirements under its lock on every call.
use super::{acquisition::stamp, *};
use crate::{
    backline::{Deployment, DevelopmentBuild, Progress},
    game::{Operation, Review},
    native::{self, Binding, Checkpoint},
};

/// A verified build is a temporary capability. Never keep it across consent,
/// a host lock release, or a restart. Only the checkpoint is durable.
#[derive(Clone, Copy)]
pub enum RuntimeChange<'a> {
    /// Fresh development runtime or an explicit switch, including equal bytes.
    SelectDevelopment(&'a DevelopmentBuild),
    /// Restore the exact build only. A ready unchanged review also checks Play.
    RepairDevelopment(&'a DevelopmentBuild),
    /// Revision from a fresh signed runtime-only acquisition after staging.
    ReturnToSigned { acquisition: &'a str },
}

impl Bin {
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
        if request.priority != [Product::Runtime]
            || !request.installed.is_empty()
            || request.runtime != Some(Runtime::fresh(current.target.game))
        {
            return Err(Error::Conflict);
        }
        let store = binding.checked_store()?;
        let (store, mut review, product) = match change {
            RuntimeChange::ReturnToSigned { acquisition } => {
                let review = self.signed_review(request, &store, acquisition, current, true)?;
                (store, review, acquisition.to_owned())
            }
            RuntimeChange::SelectDevelopment(build) | RuntimeChange::RepairDevelopment(build) => {
                if build.game() != current.target.game {
                    return Err(Error::Conflict);
                }
                let state = self.idle()?;
                // Never import a catalog or move either floor to authorize a local build.
                let floor = store.accepted_catalog()?.as_ref().map(stamp);
                if floor != state.floor
                    || Stamp::reconcile(request.floors.iter().chain(&floor))? != floor.as_ref()
                {
                    return Err(Error::Stale);
                }
                let mut pins = request.pinned.clone();
                if state.suite.is_some() || state.active.is_some() {
                    let index = self.catalog(&state, &request.floors)?;
                    state.constrain_products(
                        request,
                        &index,
                        &mut Default::default(),
                        &mut pins,
                    )?;
                }
                if build
                    .contracts()
                    .iter()
                    .any(|(key, n)| pins.get(key).is_some_and(|v| v != n))
                {
                    return Err(release::Error::Incompatible.into());
                }
                let scoped = store.with_development(build);
                let operation = match change {
                    RuntimeChange::SelectDevelopment(_) => Operation::SelectDevelopment {
                        build: build.id().clone(),
                    },
                    _ => Operation::Repair,
                };
                let review = crate::game::plan(&scoped, current, operation)?;
                if matches!(change, RuntimeChange::RepairDevelopment(_))
                    && review.status.development.as_ref() != Some(build.id())
                {
                    return Err(Error::Stale);
                }
                if scoped.accepted_catalog()?.as_ref().map(stamp) != floor {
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
