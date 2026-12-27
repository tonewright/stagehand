//! Manual Kuro trials. Nothing here starts a program or rewrites options.
use super::*;
use cap_fs_ext::MetadataExt;

/// A trusted host resolves the official launcher and reconciles the selected
/// user, route, tools and tier with the operator. Supply only graphics/tier
/// tokens. Fail collection on conflicting tools, uncertainty or a pending update.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct KuroRoute {
    pub launcher: PathBuf,
    pub user: String,
    pub route: String,
    pub tier_source: String,
    pub tools_revision: String,
    pub update_revision: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct KuroReview {
    route: KuroRoute,
    identity: [u64; 2],
    sha256: String,
    pub preflight: backline::ExternalPreflight,
}

impl KuroRoute {
    pub(crate) fn review(&self, binding: &backline::Installation) -> Result<KuroReview> {
        if !self.launcher.is_absolute()
            || [
                &self.user,
                &self.route,
                &self.tier_source,
                &self.tools_revision,
                &self.update_revision,
            ]
            .iter()
            .any(|v| v.trim().is_empty())
        {
            return Err(Error::Stale);
        }
        let preflight = binding.preflight_external(&self.options)?;
        let (file, size, sha256) = qualification::read(&self.launcher, false)?;
        if size == 0 {
            return Err(Error::Stale);
        }
        let meta = cap_std::fs::Metadata::from_file(&file)?;
        let mut route = self.clone();
        route.launcher = self.launcher.canonicalize()?;
        Ok(KuroReview {
            route,
            identity: [meta.dev(), meta.ino()],
            sha256,
            preflight,
        })
    }
}

impl KuroReview {
    pub(crate) fn recheck(&self, binding: &backline::Installation) -> Result<()> {
        if self.route.review(binding)? != *self {
            return Err(Error::Stale);
        }
        Ok(())
    }
}

/// Show this separate one-use Play proposal. The renderer is unverified even
/// when DX12 was explicitly requested. Do not retain consent after restart.
#[derive(Serialize)]
pub struct PlayReview {
    nonce: String,
    committed: String,
    binding: String,
    release: String,
    rollback_revision: String,
    trial: KuroReview,
}

impl PlayReview {
    pub fn revision(&self) -> Result<String> {
        Ok(revision(&("wuwa/manual-kuro/1", self))?)
    }
}

impl Executor {
    /// Refresh the host's route throughout the pilot, including on restart.
    /// No collector is needed to recover an interrupted deployment or undo it.
    pub fn with_kuro(
        mut self,
        collect: impl Fn() -> Result<KuroRoute> + Send + Sync + 'static,
    ) -> Self {
        self.kuro = Some(Box::new(collect));
        self
    }

    fn route(&self) -> Result<KuroRoute> {
        self.kuro.as_ref().ok_or(Error::Stale)?()
    }

    fn current_trial(&self) -> Result<KuroReview> {
        if !self.current.target.supports_external_trial() {
            return Err(Error::Stale);
        }
        self.route()?.review(&self.store.target(&self.current.id)?)
    }

    pub(super) fn review_route(&self, change: &Change, ledger: &Ledger) -> Result<()> {
        let next = match change {
            Change::Overtone(review) => review.standalone.as_ref(),
            Change::Claim(_) => ledger.release()?.standalone.as_ref(),
            Change::Native { checkpoint, .. } => {
                let Some((version, files)) = checkpoint.migration() else {
                    return Ok(());
                };
                let paired = ledger.release().ok().and_then(|r| r.standalone.as_ref());
                if paired.is_some_and(|p| p.version != version || p.files != *files) {
                    return Err(Error::Stale);
                }
                paired
            }
        };
        if let Some(next) = next
            && next.trial.as_ref() != Some(&self.current_trial()?)
        {
            return Err(Error::Stale);
        }
        Ok(())
    }

    pub fn review_standalone_test(&self, committed: &str) -> Result<PlayReview> {
        let mut nonce = [0; 16];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| Error::Stale)?;
        self.play_review(committed, hex::encode(nonce))
    }

    fn play_review(&self, committed: &str, nonce: String) -> Result<PlayReview> {
        idle()?;
        if self.refresh.is_none() {
            return Err(Error::Writers);
        }
        let ledger = self.approvals.load()?;
        let data = ledger.require(committed, State::Completed)?;
        self.check(data)?;
        let Change::Native { checkpoint, .. } = &data.change else {
            return Err(Error::Stale);
        };
        let (version, files) = checkpoint.migration().ok_or(Error::Stale)?;
        if native::reconcile(&self.store, &self.current, checkpoint)? != Outcome::Committed {
            return Err(Error::Stale);
        }
        let undo = game::plan(&self.store, &self.current, Operation::RollbackLayout)?;
        native::checkpoint(&undo)?;
        let release = undo.status.release.as_deref().ok_or(Error::Stale)?;
        let trial = self.current_trial()?;
        if version != release || native::observed(&undo) != *files {
            return Err(Error::Stale);
        }
        if let Ok(review) = ledger.release()
            && let Some(next) = &review.standalone
            && (next.version != release
                || next.files != *files
                || next.trial.as_ref().is_some_and(|saved| saved != &trial))
        {
            return Err(Error::Stale);
        }
        self.tx().check_current(release)?;
        Ok(PlayReview {
            nonce,
            committed: committed.into(),
            binding: self.current.id.clone(),
            release: release.into(),
            trial,
            rollback_revision: undo.deployment.ok_or(Error::Stale)?.revision,
        })
    }

    /// Consume explicit Play consent. The caller observes the dispatch session
    /// before asking the operator to press Play once. Never retry a lost reply.
    pub fn begin_standalone_test(
        &self,
        review: PlayReview,
        approved: &str,
    ) -> Result<backline::Dispatch> {
        if review.revision()? != approved
            || self
                .play_review(&review.committed, review.nonce.clone())?
                .revision()?
                != approved
        {
            return Err(Error::Stale);
        }
        let binding = self.store.target(&self.current.id)?;
        let reserved = binding.prepare_external_trial(
            &review.release,
            &review.trial.preflight,
            &review.rollback_revision,
        )?;
        // A reservation holds the binding. Backline rechecks the full external
        // preflight under its dispatch lock, so only refresh host evidence here.
        let check = || -> Result<_> {
            self.recheck_writers()?;
            let mut fresh = self.route()?;
            let (file, _, digest) = qualification::read(&fresh.launcher, false)?;
            let info = cap_std::fs::Metadata::from_file(&file)?;
            fresh.launcher = fresh.launcher.canonicalize()?;
            if fresh != review.trial.route
                || digest != review.trial.sha256
                || [info.dev(), info.ino()] != review.trial.identity
            {
                return Err(Error::Stale);
            }
            Ok((file, fresh.options))
        };
        let (_pin, options) = match check() {
            Ok(fresh) => fresh,
            Err(error) => {
                binding.cancel(&reserved.token)?;
                return Err(error);
            }
        };
        Ok(binding.begin_external_trial(&reserved.token, &options)?)
    }
}
