//! Windows owner transfer. See the execution module for the product adapter.
//! The caller must exclude other writers, hold the product inventory lock
//! and reopen the same Backline store and binding throughout a transfer.
//! Keep reviews and their approvals in trusted storage across restarts.
mod protocol;
pub use protocol::{
    Back, File, Helper, Inspection, Phase, Plan, Reason, Registration, Report, Request, Status,
    Step,
};

use super::{Files, PROVIDER, valid};
use crate::{
    backline::{
        self, Deployment, Environment, Game, Intent, Placement, Reservation, RuntimeLayout,
    },
    game::{self, Owner, Selection},
    revision,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Deployment(#[from] backline::Error),
    #[error(transparent)]
    Transport(#[from] std::io::Error),
    #[error(transparent)]
    Malformed(#[from] serde_json::Error),
    #[error("unrecognized or inconsistent handoff response")]
    Protocol,
    #[error("handoff helper failed with exit {0}")]
    Helper(i32),
    #[error("handoff refused: {0}")]
    Refused(Value),
    #[error("all installed Overtone and Timbre writers must honor custody")]
    Writers,
    #[error("handoff requires a fresh review of the binding, owner and files")]
    Stale,
}
pub type Result<T> = std::result::Result<T, Error>;

/// Evidence from the product's locked inventory, never CLI input. Supply
/// the observed SHA-256 and an independently trusted custody v1 build pin.
#[derive(Debug, Serialize)]
pub enum Writer {
    Absent,
    Installed { observed: String, qualified: String },
    Legacy,
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct Writers {
    pub overtone: Writer,
    pub timbre: Writer,
}

impl Writers {
    fn check(&self) -> Result<()> {
        for writer in [&self.overtone, &self.timbre] {
            match writer {
                Writer::Absent => (),
                Writer::Installed {
                    observed,
                    qualified,
                } if valid(qualified) && observed == qualified => (),
                _ => return Err(Error::Writers),
            }
        }
        Ok(())
    }
}

/// A verified Proxy acquired before disturbing the old owner. A fresh
/// acquisition after restart must agree with the previously reviewed one.
#[derive(Debug, Serialize)]
pub struct Proxy {
    // Keep existing Proxy-only package revisions stable across upgrades.
    #[serde(flatten)]
    release: backline::Release,
    #[serde(skip_serializing_if = "Option::is_none")]
    standalone: Option<Standalone>,
}

/// Signed destination and effective graphics choices for a Standalone-first
/// handoff. Never persist an arbitrary launcher command line in an approval.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Standalone {
    pub version: String,
    pub files: Files,
    // Retain the old options-only shape for journal replay, never for a new trial.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial: Option<super::execution::KuroReview>,
}

fn files(release: &backline::Release) -> Files {
    release
        .artifacts()
        .iter()
        .map(|a| (a.destination.clone(), a.sha256.clone()))
        .collect()
}

impl Proxy {
    pub fn stage(store: &Deployment, release: &str, import: &Path) -> Result<Self> {
        let (_, resolved) = crate::native::stage_signed(
            store,
            Game::Wuwa,
            RuntimeLayout::Proxy,
            release,
            import,
            None,
        )?;
        Ok(Self {
            release: resolved,
            standalone: None,
        })
    }

    /// Cache both signed layouts before allowing Overtone to release anything.
    /// Backline selects Standalone from the same accepted index as Proxy.
    pub fn stage_for_standalone(
        store: &Deployment,
        release: &str,
        import: &Path,
        binding: &str,
        route: &super::execution::KuroRoute,
    ) -> Result<Self> {
        let trial = route.review(&store.target(binding)?)?;
        let (catalog, proxy) = crate::native::stage_signed(
            store,
            Game::Wuwa,
            RuntimeLayout::Proxy,
            release,
            import,
            None,
        )?;
        let mut package = Self {
            release: proxy,
            standalone: None,
        };
        let (_, next) = crate::native::stage_signed(
            store,
            Game::Wuwa,
            RuntimeLayout::Standalone,
            release,
            import,
            Some(&catalog),
        )?;
        let support = package.files();
        let files = files(&next);
        if next.layout() != Some(RuntimeLayout::Standalone)
            || next.version() != release
            || ["dxcompiler.dll", "overtone.settings.json"]
                .iter()
                .any(|&name| !support.contains_key(name) || support.get(name) != files.get(name))
        {
            return Err(Error::Stale);
        }
        package.standalone = Some(Standalone {
            version: release.to_owned(),
            files,
            options: Vec::new(),
            trial: Some(trial),
        });
        Ok(package)
    }

    fn files(&self) -> Files {
        files(&self.release)
    }

    fn check(&self, store: &Deployment, binding: &str) -> Result<()> {
        let catalog = store.accepted_catalog()?.ok_or(Error::Stale)?;
        if self.release.sequence() != catalog.sequence() {
            return Err(Error::Stale);
        }
        let source = store
            .source(Game::Wuwa, Some(RuntimeLayout::Proxy))?
            .at_catalog(&catalog);
        // Never acquire new bytes on an approval path. An empty path cannot
        // supply an object if the cache changes between checks.
        if !source.missing(self.release.version())?.is_empty()
            || source.stage(self.release.version(), Path::new(""))? != self.release
        {
            return Err(Error::Stale);
        }
        if let Some(next) = &self.standalone {
            let trial = next.trial.as_ref().ok_or(Error::Stale)?;
            trial.recheck(&store.target(binding)?)?;
            let source = store
                .source(Game::Wuwa, Some(RuntimeLayout::Standalone))?
                .at_catalog(&catalog);
            if !source.missing(&next.version)?.is_empty()
                || files(&source.stage(&next.version, Path::new(""))?) != next.files
            {
                return Err(Error::Stale);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Review {
    pub inspection: Inspection,
    pub plan: Plan,
    pub adoption_blocks: Vec<Reason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standalone: Option<Standalone>,
    context: String,
    package: Option<String>,
    generation: u64,
}

impl Review {
    pub fn revision(&self) -> Result<String> {
        Ok(revision(self)?)
    }
}

/// Separate approval for each Backline change. No journal or executable
/// Backline plan is serialized. The original owner revision remains bound.
#[derive(Debug, Serialize, Deserialize)]
pub struct Claim {
    pub intent: Intent,
    pub steps: Value,
    pub original_compiler: Option<String>,
    pub bindings: Vec<String>,
    pub local: Value,
    pub expected: Files,
    borrowed: Vec<String>,
    owner_revision: String,
    prior_status: String,
    prior_files: String,
    deployment: String,
    context: String,
    generation: u64,
    release_review: String,
}

impl Claim {
    pub fn revision(&self) -> Result<String> {
        Ok(revision(self)?)
    }
}

pub struct Transfer<'a> {
    pub store: &'a Deployment,
    pub selection: &'a Selection,
    pub writers: &'a Writers,
    pub helper: &'a dyn Helper,
}

impl Transfer<'_> {
    fn call<T: serde::de::DeserializeOwned>(&self, op: Value) -> Result<T> {
        protocol::call(self.helper, &self.selection.target.root, op)
    }

    fn binding(&self) -> Result<game::Review> {
        self.writers.check()?;
        let s = self.selection;
        if s.target.game != Game::Wuwa
            || s.target.placement != Placement::GameLocal
            || s.target.environment != Environment::Windows
            || !s.target.root.is_absolute()
            || s.owner != Owner::PendingTransfer
            || s.users.len() != 1
            || !s
                .users
                .get(&s.id)
                .is_some_and(|u| u.len() == 1 && u.contains(PROVIDER))
        {
            return Err(Error::Stale);
        }
        let r = game::inspect(self.store, s)?;
        if r.status.bindings != std::slice::from_ref(&s.id)
            || !r.status.addons.is_empty()
            || r.status
                .external_owner
                .as_deref()
                .is_some_and(|owner| owner != PROVIDER)
        {
            return Err(Error::Stale);
        }
        Ok(r)
    }

    fn context(&self, r: &game::Review) -> Result<String> {
        Ok(revision(&(
            self.selection,
            self.writers,
            r.directory_identity,
            &r.status.view,
        ))?)
    }

    fn validate(&self, r: &game::Review, owner: &Status) -> Result<()> {
        let consistent = match &owner.backline {
            Registration::Selected => {
                r.status.release.is_none() && r.status.external_owner.is_none()
            }
            Registration::Delegated { owner } => {
                owner == PROVIDER && r.status.external_owner.as_ref() == Some(owner)
            }
            Registration::Holds { release, layout } => {
                r.status.release.as_ref() == Some(release)
                    && match layout.as_deref() {
                        Some("proxy") | None => r.status.layout == Some(RuntimeLayout::Proxy),
                        Some("standalone") => r.status.layout == Some(RuntimeLayout::Standalone),
                        _ => false,
                    }
            }
            Registration::Unfinished => false,
        };
        if !consistent
            || owner.identity != r.directory_identity
            || !valid(&owner.key)
            || !self.selection.id.starts_with(&owner.key)
            || owner.phase == Phase::Replaced
            || !matches!(
                owner.refused.as_deref(),
                None | Some("owned_elsewhere" | "handoff_unfinished")
            )
            || owner.writable != owner.refused.is_none()
        {
            return Err(Error::Stale);
        }
        Ok(())
    }

    pub fn inspect(&self) -> Result<Inspection> {
        let r = self.binding()?;
        let inspection: Inspection = self.call(json!({"op":"inspect"}))?;
        self.validate(&r, &inspection.status)?;
        Ok(inspection)
    }

    fn status(&self, r: &game::Review) -> Result<Status> {
        let current: Status = self.call(json!({"op":"status"}))?;
        self.validate(r, &current)?;
        Ok(current)
    }

    fn plan(&self, request: Request, identity: [u64; 2]) -> Result<Plan> {
        let plan: Plan = self.call(json!({"op":"plan","request":request}))?;
        plan.validate(&request, identity)?;
        Ok(plan)
    }

    /// Show the inspection, the attempted adoption's blocks and the selected
    /// plan together. Only a pure release mismatch permits a restore fallback.
    pub fn release(&self, proxy: &Proxy, leave: Vec<String>) -> Result<Review> {
        self.review(Some(proxy), leave, None)
    }

    pub fn take_back(&self, back: Back) -> Result<Review> {
        self.review(None, vec![], Some(back))
    }

    fn review(
        &self,
        proxy: Option<&Proxy>,
        leave: Vec<String>,
        back: Option<Back>,
    ) -> Result<Review> {
        let inspection = self.inspect()?;
        let r = self.binding()?;
        let status = &inspection.status;
        if self.status(&r)? != *status
            || !inspection.links.is_empty()
            || !inspection.tools.is_empty()
            || r.status.release.is_some()
            || !matches!(
                inspection.compiler.as_str(),
                "missing" | "displaced" | "theirs" | "ours" | "unproven" | "unclear"
            )
        {
            return Err(Error::Stale);
        }
        let id = r.directory_identity;
        let mut adoption_blocks = vec![];
        let plan = match (proxy, back) {
            (Some(proxy), None)
                if status.writable
                    && matches!(status.phase, Phase::Untouched | Phase::Returned) =>
            {
                proxy.check(self.store, &self.selection.id)?;
                let restore = || self.plan(Request::Restore { leave }, id);
                if r.status.external_owner.is_some() {
                    restore()?
                } else {
                    let adoption = self.plan(
                        Request::Adopt {
                            release: proxy.release.version().to_owned(),
                            files: proxy.files(),
                        },
                        id,
                    )?;
                    if !adoption.ready
                        && adoption.blocks.iter().all(|b| b.code == "not_the_release")
                    {
                        adoption_blocks = adoption.blocks;
                        restore()?
                    } else {
                        adoption
                    }
                }
            }
            (None, Some(back)) if status.phase == Phase::Released && !status.writable => {
                self.plan(Request::TakeBack { back }, id)?
            }
            _ => return Err(Error::Stale),
        };
        Ok(Review {
            inspection,
            plan,
            adoption_blocks,
            standalone: proxy.and_then(|p| p.standalone.clone()),
            context: self.context(&r)?,
            package: proxy.map(revision).transpose()?,
            generation: r.status.generation,
        })
    }

    /// Resubmit this same approved call after a lost Overtone response.
    /// Completed and interrupted revisions are handled by Overtone itself.
    pub fn apply(&self, review: &Review, approved: &str, proxy: Option<&Proxy>) -> Result<Report> {
        self.execute(review, approved, proxy, false)
    }

    pub fn recover(&self, review: &Review, approved: &str) -> Result<Report> {
        self.execute(review, approved, None, true)
    }

    fn execute(
        &self,
        review: &Review,
        approved: &str,
        proxy: Option<&Proxy>,
        recover: bool,
    ) -> Result<Report> {
        let r = self.binding()?;
        let plan = &review.plan;
        if review.revision()? != approved
            || self.context(&r)? != review.context
            || r.status.generation != review.generation
            || !plan.ready
            || !plan.blocks.is_empty()
            || plan.identity != r.directory_identity
            || r.status.release.is_some()
        {
            return Err(Error::Stale);
        }
        let (pending, done) = match plan.request {
            Request::TakeBack { .. } => (Phase::Returning, Phase::Returned),
            _ => (Phase::Releasing, Phase::Released),
        };
        let status = self.status(&r)?;
        let same = status.revision.as_ref() == Some(&plan.revision);
        if recover {
            if !same || status.phase != pending {
                return Err(Error::Stale);
            }
        } else if !same {
            if status != review.inspection.status
                || review.package != proxy.map(revision).transpose()?
            {
                return Err(Error::Stale);
            }
            // Recreate the policy decision too. In particular a restore must
            // still be justified by delegation or a pure signed mismatch.
            let fresh = match (&plan.request, proxy) {
                (Request::Restore { leave }, Some(p)) => self.release(p, leave.clone())?,
                (Request::Adopt { .. }, Some(p)) => self.release(p, vec![])?,
                (Request::TakeBack { back }, None) => self.take_back(*back)?,
                _ => return Err(Error::Stale),
            };
            if fresh.revision()? != approved {
                return Err(Error::Stale);
            }
        } else if status.phase != pending && status.phase != done {
            return Err(Error::Stale);
        }
        let op = if recover {
            json!({"op":"recover"})
        } else {
            json!({"op":"apply","request":plan.request,"revision":plan.revision})
        };
        let report: Report = self.call(op)?;
        self.confirm(review, &report.status)?;
        Ok(report)
    }

    pub(super) fn confirm(&self, review: &Review, status: &Status) -> Result<()> {
        let plan = &review.plan;
        let done = match plan.request {
            Request::TakeBack { .. } => Phase::Returned,
            _ => Phase::Released,
        };
        let after = self.binding()?;
        if self.context(&after)? != review.context
            || after.status.generation != review.generation
            || self.status(&after)? != *status
            || status.phase != done
            || status.revision.as_ref() != Some(&plan.revision)
            || status.writable != (done == Phase::Returned)
        {
            return Err(Error::Stale);
        }
        Ok(())
    }

    pub(super) fn unchanged(&self, claim: &Claim) -> Result<bool> {
        let r = self.binding()?;
        let owner = self.status(&r)?;
        Ok(self.context(&r)? == claim.context
            && revision(&r.status)? == claim.prior_status
            && revision(&r.inspection)? == claim.prior_files
            && owner.phase == Phase::Released
            && owner.revision.as_ref() == Some(&claim.owner_revision)
            && !owner.writable)
    }
}
impl Transfer<'_> {
    /// A delegation requires a separate Reclaim review. Only after reclaiming
    /// the exact baseline can a second review propose an explicit Proxy install.
    pub fn claim(&self, review: &Review, proxy: &Proxy) -> Result<Claim> {
        let r = self.binding()?;
        let owner = self.inspect()?;
        let status = &owner.status;
        let delegated = r.status.external_owner.is_some();
        let was_delegated = matches!(
            review.inspection.status.backline,
            Registration::Delegated { .. }
        );
        let generation = review
            .generation
            .checked_add(u64::from(was_delegated && !delegated));
        let expected: Files = review
            .plan
            .steps
            .iter()
            .filter_map(|s| Some((s.name.clone(), s.after.clone()?)))
            .collect();
        let actual: Files = owner
            .files
            .iter()
            .map(|f| (f.name.clone(), f.sha256.clone()))
            .collect();
        if self.context(&r)? != review.context
            || review.package != Some(revision(proxy)?)
            || generation != Some(r.status.generation)
            || delegated && !was_delegated
            || status.phase != Phase::Released
            || status.writable
            || status.revision.as_ref() != Some(&review.plan.revision)
            || !owner.links.is_empty()
            || !owner.tools.is_empty()
            || actual != expected
            || owner.files.len() != expected.len()
            || !review.plan.ready
            || r.status.release.is_some()
        {
            return Err(Error::Stale);
        }
        let release = proxy.release.version().to_owned();
        let intent = match &review.plan.request {
            Request::Restore { .. } if delegated => Intent::Reclaim {
                owner: PROVIDER.into(),
            },
            Request::Restore { .. } => Intent::Install {
                release,
                layout: RuntimeLayout::Proxy,
            },
            Request::Adopt {
                files,
                release: version,
            } if !delegated && *files == proxy.files() && *version == release => Intent::Migrate {
                release,
                addons: vec![],
            },
            _ => return Err(Error::Stale),
        };
        proxy.check(self.store, &self.selection.id)?;
        let install = self.store.target(&self.selection.id)?;
        let plan = install.plan(intent)?;
        if !plan.ready()
            || !plan.changed()
            || plan.generation != r.status.generation
            || plan.bindings != r.status.bindings
            || self.status(&r)? != *status
        {
            return Err(Error::Stale);
        }
        let expected = if delegated {
            r.inspection
                .slots
                .iter()
                .filter_map(|s| Some((s.name.to_owned(), s.sha256.clone()?)))
                .collect()
        } else {
            proxy.files()
        };
        let borrowed = plan
            .steps
            .iter()
            .filter(|s| s.action == backline::Action::Borrow)
            .map(|s| s.name.clone())
            .collect();
        Ok(Claim {
            intent: plan.intent,
            steps: serde_json::to_value(plan.steps)?,
            local: serde_json::to_value(plan.local)?,
            original_compiler: plan.original_compiler,
            bindings: plan.bindings,
            deployment: plan.revision,
            generation: plan.generation,
            context: review.context.clone(),
            owner_revision: review.plan.revision.clone(),
            prior_status: revision(&r.status)?,
            prior_files: revision(&r.inspection)?,
            release_review: review.revision()?,
            expected,
            borrowed,
        })
    }

    /// Rebuild the separately approved claim. A lost Backline reply must be
    /// reconciled, never resubmitted as an Overtone operation.
    pub fn apply_claim(
        &self,
        review: &Review,
        proxy: &Proxy,
        approved: &str,
        proceed: impl FnMut(backline::Progress<'_>) -> bool,
    ) -> Result<Phase> {
        let claim = self.claim(review, proxy)?;
        if claim.revision()? != approved {
            return Err(Error::Stale);
        }
        self.store.target(&self.selection.id)?.apply_with_progress(
            claim.intent.clone(),
            &claim.deployment,
            proceed,
        )?;
        self.reconcile(&claim, approved)
    }

    /// Backline forbids read guards during recovery. Verify its last committed
    /// receipt, Overtone record and exact pending deployment before undo.
    pub fn recover_claim(&self, claim: &Claim, approved: &str) -> Result<()> {
        self.writers.check()?;
        if claim.revision()? != approved {
            return Err(Error::Stale);
        }
        let install = self.store.target(&self.selection.id)?;
        let mut status = install.status(&backline::Snapshot::capture())?;
        if !status.recovery_required || status.activity != backline::Activity::Idle {
            return Err(Error::Stale);
        }
        status.recovery_required = false;
        if revision(&status)? != claim.prior_status {
            return Err(Error::Stale);
        }
        let owner: Status = self.call(json!({"op":"status"}))?;
        if owner.backline != Registration::Unfinished
            || owner.writable
            || owner.phase != Phase::Taken
            || owner.refused.as_deref() != Some("owned_elsewhere")
            || owner.revision.as_ref() != Some(&claim.owner_revision)
            || !valid(&owner.key)
            || !self.selection.id.starts_with(&owner.key)
            || revision(&(self.selection, self.writers, owner.identity, &status.view))?
                != claim.context
        {
            return Err(Error::Stale);
        }
        crate::native::require_pending(&install, owner.identity, &claim.deployment)?;
        install.recover_revision(&claim.deployment)?;
        let r = self.binding()?;
        let owner = self.status(&r)?;
        if self.context(&r)? != claim.context
            || revision(&r.status)? != claim.prior_status
            || revision(&r.inspection)? != claim.prior_files
            || owner.phase != Phase::Released
            || owner.revision.as_ref() != Some(&claim.owner_revision)
            || owner.writable
        {
            return Err(Error::Stale);
        }
        Ok(())
    }

    pub fn reconcile(&self, claim: &Claim, approved: &str) -> Result<Phase> {
        let r = self.binding()?;
        let status = self.status(&r)?;
        let (phase, version) = match &claim.intent {
            Intent::Reclaim { .. } => (Phase::Released, None),
            Intent::Migrate { release, .. } | Intent::Install { release, .. } => {
                (Phase::Taken, Some(release))
            }
            _ => return Err(Error::Stale),
        };
        let observed: Files = r
            .inspection
            .slots
            .iter()
            .filter_map(|s| Some((s.name.to_owned(), s.sha256.clone()?)))
            .collect();
        if claim.revision()? != approved
            || claim.context != self.context(&r)?
            || status.phase != phase
            || status.revision.as_ref() != Some(&claim.owner_revision)
            || status.writable
            || r.status.external_owner.is_some()
            || r.status.last_revision.as_ref() != Some(&claim.deployment)
            || claim.generation.checked_add(1) != Some(r.status.generation)
            || r.status.release.as_ref() != version
            || r.status.layout != version.map(|_| RuntimeLayout::Proxy)
            || !r.inspection.conflicts.is_empty()
            || observed != claim.expected
            || r.inspection.slots.iter().any(|s| {
                let owned = version.is_some()
                    && s.sha256.is_some()
                    && !claim.borrowed.iter().any(|name| name == s.name);
                s.drifted || s.owned != owned
            })
        {
            return Err(Error::Stale);
        }
        Ok(phase)
    }

    pub(super) fn check_current(&self, release: &str) -> Result<()> {
        let r = self.binding()?;
        let status = self.status(&r)?;
        if status.phase != Phase::Taken
            || status.writable
            || r.status.release.as_deref() != Some(release)
            || !r.inspection.conflicts.is_empty()
            || r.inspection.slots.iter().any(|s| s.drifted)
        {
            return Err(Error::Stale);
        }
        Ok(())
    }

    /// Strict direct route. Manual trials use a separate Backline reservation.
    pub fn prepare_current(&self, release: &str, arguments: &[String]) -> Result<Reservation> {
        self.check_current(release)?;
        let install = self.store.target(&self.selection.id)?;
        install.preflight(arguments)?;
        Ok(install.prepare_current(release)?)
    }
}
