//! Trusted native runtime changes. The host refreshes protected enrollment,
//! consumer references and library requirements under its lock on every call.
use super::{acquisition::stamp, *};
use crate::{
    backline::{Deployment, DevelopmentAuthority, DevelopmentBuild, Progress},
    game::Review,
    native::{self, Binding, Checkpoint},
};

/// Only explicit signed return can be applied. Checking producer evidence
/// never authorizes development placement or Play.
#[derive(Clone, Copy)]
pub enum RuntimeChange<'a> {
    /// Reserved for native hosts. Placement is currently blocked.
    SelectDevelopment(&'a DevelopmentBuild),
    /// Reserved for native hosts. Development repair is currently blocked.
    RepairDevelopment(&'a DevelopmentBuild),
    /// Revision from a fresh signed runtime-only acquisition after staging.
    ReturnToSigned { acquisition: &'a str },
}

impl Request {
    fn runtime_only(&self, game: crate::backline::Game) -> Result<()> {
        if self.priority != [Product::Runtime]
            || !self.installed.is_empty()
            || self.runtime != Some(Runtime::fresh(game))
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
        request.runtime_only(build.game())?;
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
        build.recheck(authority)?;
        if store.accepted_catalog()?.as_ref().map(stamp) != floor {
            return Err(Error::Stale);
        }
        Ok(())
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
        let RuntimeChange::ReturnToSigned { acquisition } = change else {
            return Err(crate::backline::Error::Blocked.into());
        };
        request.runtime_only(binding.target().game)?;
        let store = binding.checked_store()?;
        let mut review =
            self.signed_review(request, &store, acquisition, binding.selection(), true)?;
        // Scope the approval to the product inputs. A raw game-only recheck
        // cannot replay it without the bin's state and the host's fresh request.
        review.revision =
            crate::revision(&("products/runtime-change/1", acquisition, &review.revision))?;
        Ok((store, review))
    }
}
