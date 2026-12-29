//! Prepare one compatible product set. Only content caches change here.
//! Deployment and platform installer execution require their own approvals.
use super::*;
use crate::{
    backline::{self, Deployment, Game, RuntimeLayout},
    game::{self, Operation},
    release::{Artifact, Installed},
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Runtime {
    pub game: Game,
    /// Exactly this release, for a request of the runtime alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

impl Runtime {
    /// For updates, also supply the installed release from the receipt.
    pub fn fresh(game: Game) -> Self {
        Self {
            game,
            version: None,
        }
    }

    /// Deploy the runtime a set already holds, whatever has been published
    /// since and whatever a game still has after the set was rolled back.
    pub fn exact(game: Game, version: impl Into<String>) -> Self {
        Self {
            game,
            version: Some(version.into()),
        }
    }
}

/// Trusted product observations under the caller's coordination. The local
/// MCP record supplies its own version. No game paths come from the index.
#[derive(Debug, Default, Serialize)]
pub struct Request {
    pub priority: Vec<Product>,
    pub pinned: Contracts,
    pub installed: BTreeMap<Product, Installed>,
    pub floors: Vec<Stamp>,
    pub runtime: Option<Runtime>,
}

impl Request {
    /// Every product in place, moved together. Nothing is pinned, or a release
    /// that moves a shared contract could never be chosen. The runtime files
    /// are those of `game`.
    pub fn whole(current: &ProductSet, game: Game) -> Self {
        let mut request = Self::default();
        if current.timbre.is_some() {
            request.priority.push(Product::Timbre);
        }
        if current.mcp.is_some() {
            request.priority.push(Product::Mcp);
        }
        if current.runtime.is_some() {
            request.priority.push(Product::Runtime);
            request.runtime = Some(Runtime::fresh(game));
        }
        request
    }

    /// The releases this request would choose over `current`, by the rules of
    /// [Bin::resolve_set], from the catalog alone. An answer to show, even while
    /// a game runs. It opens no store and checks no cache or installed bytes,
    /// so resolve the set before staging it.
    pub fn preview<'a>(
        &self,
        catalog: &'a Catalog,
        current: &ProductSet,
    ) -> Result<Vec<&'a release::Release>> {
        let mut installed = self.installed.clone();
        let mut pinned = self.pinned.clone();
        current.constrain(self, catalog, &mut installed, &mut pinned)?;
        self.choose(catalog, &installed, &pinned)
    }

    fn choose<'a>(
        &self,
        index: &'a Catalog,
        installed: &BTreeMap<Product, Installed>,
        pinned: &Contracts,
    ) -> Result<Vec<&'a release::Release>> {
        let Some(exact) = self.runtime.as_ref().and_then(|r| r.version.as_ref()) else {
            return Ok(index.select_update(&self.priority, MACHINE, pinned, installed)?);
        };
        let development = |v: &Installed| matches!(v, Installed::Development { .. });
        if self.priority != [Product::Runtime] || installed.values().any(development) {
            return Err(Error::Conflict);
        }
        let row = index.runtime(MACHINE, Some(exact), None)?;
        if !row.agrees(pinned) {
            return Err(release::Error::Incompatible.into());
        }
        Ok(vec![row])
    }
}

#[derive(Debug, Serialize)]
pub struct Installer {
    pub product: Product,
    pub version: String,
    pub file: Artifact,
}

#[derive(Debug, Serialize)]
pub struct Acquisition {
    pub stamp: Stamp,
    pub installers: Vec<Installer>,
    pub runtime: Option<backline::Release>,
    pub missing_runtime: Vec<backline::Artifact>,
    pub missing_installers: Vec<Product>,
    pub revision: String,
}

/// Cache locations only. A setup executable does not identify an installed
/// app. Recheck all bytes and platform trust at the actual placement boundary.
#[derive(Debug)]
pub struct Staged {
    pub installers: BTreeMap<Product, PathBuf>,
    pub runtime: Option<backline::Release>,
}

pub(crate) fn match_runtime(row: &release::Release, result: &backline::Release) -> Result<()> {
    if result.layout() != Some(RuntimeLayout::Standalone) || result.version() != row.version {
        return Err(Error::Stale);
    }
    for file in result.artifacts() {
        // Backline pins the extracted compiler independently of the signed rows.
        if file.size.is_none() && file.name == "dxcompiler.dll" {
            continue;
        }
        if !row.files.iter().any(|a| {
            a.name == file.name
                && a.url == file.url
                && Some(a.size) == file.size
                && a.sha256.eq_ignore_ascii_case(&file.sha256)
                && a.machine.as_deref().is_none_or(|m| m == MACHINE)
        }) {
            return Err(Error::Stale);
        }
    }
    Ok(())
}

pub(super) fn stamp(catalog: &backline::AcceptedCatalog) -> Stamp {
    Stamp {
        sequence: catalog.sequence(),
        digest: catalog.digest().to_owned(),
    }
}

impl State {
    pub(super) fn constrain_products(
        &self,
        request: &Request,
        index: &Catalog,
        installed: &mut BTreeMap<Product, Installed>,
        pinned: &mut Contracts,
    ) -> Result<()> {
        if let Some(suite) = &self.suite {
            suite.current.constrain(request, index, installed, pinned)?;
        }
        if let Some(active) = &self.active {
            if request.priority.contains(&Product::Mcp) {
                if let Some(existing) = installed.get(&Product::Mcp)
                    && !matches!(existing, Installed::Release { version } if version == &active.version)
                {
                    return Err(Error::Stale);
                }
                installed.insert(
                    Product::Mcp,
                    Installed::Release {
                        version: active.version.clone(),
                    },
                );
            } else {
                let active_row = index
                    .releases()
                    .find(|row| {
                        row.product == Product::Mcp
                            && row.version == active.version
                            && row.agrees(pinned)
                            && row.installer(MACHINE).is_some_and(|f| {
                                f.size == active.size
                                    && f.sha256.eq_ignore_ascii_case(&active.sha256)
                            })
                    })
                    .ok_or(release::Error::Incompatible)?;
                pinned.extend(active_row.contracts.clone());
            }
        }
        Ok(())
    }
}

impl Bin {
    // Even a refused resolve can advance Backline's floor. Never substitute
    // an empty snapshot for a read failure or ignore conflicting older floors.
    pub(super) fn observe_locked(
        &self,
        store: &Deployment,
        floors: &[Stamp],
    ) -> Result<Option<backline::AcceptedCatalog>> {
        let observed = store.accepted_catalog()?;
        if let Some(remote) = &observed {
            let other = stamp(remote);
            let local = self.state()?.floor;
            let highest = Stamp::reconcile(floors.iter().chain(&local).chain([&other]))?;
            if highest == Some(&other) && local.as_ref() != Some(&other) {
                let (bytes, signature) = remote.signed();
                if self.accept_locked(bytes, signature, floors)? != other {
                    return Err(Error::Stale);
                }
            }
        }
        Ok(observed)
    }

    /// Resolve under the updater lock. Backline independently verifies the
    /// exact accepted bytes in an empty private folder. No network or game IO
    /// from a caller-selected download path is required for resolution.
    pub fn resolve_set(
        &self,
        request: &Request,
        store: Option<&Deployment>,
    ) -> Result<Acquisition> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        self.resolve_locked(request, store)
    }

    // Backline verifies the same signed catalog and can advance to it here.
    pub(super) fn signed_runtime(
        &self,
        request: &Request,
        store: Option<&Deployment>,
        index: &Catalog,
        row: &release::Release,
    ) -> Result<(backline::Release, backline::AcceptedCatalog)> {
        let target = request.runtime.as_ref().ok_or(Error::Conflict)?;
        let store = store.ok_or(Error::Conflict)?;
        let source = store.source(target.game);
        let temp = tempfile::tempdir_in(&self.root)?;
        let (bytes, signature) = index.signed();
        fs::write(temp.path().join("index.toml"), bytes)?;
        fs::write(temp.path().join("index.toml.sig"), signature)?;
        let resolved = source.resolve(&row.version, temp.path());
        let observed = self.observe_locked(store, &request.floors)?;
        let resolved = resolved?;
        let observed = observed.ok_or(Error::Stale)?;
        if stamp(&observed) != *index.stamp()
            || observed.signed().0 != bytes
            || resolved.sequence() != observed.sequence()
        {
            return Err(Error::Stale);
        }
        match_runtime(row, &resolved)?;
        Ok((resolved, observed))
    }

    pub(super) fn resolve_locked(
        &self,
        request: &Request,
        store: Option<&Deployment>,
    ) -> Result<Acquisition> {
        if let Some(store) = store {
            self.observe_locked(store, &request.floors)?;
        }
        let state = self.idle()?;
        let index = self.catalog(&state, &request.floors)?;
        let mut installed = request.installed.clone();
        let mut pinned = request.pinned.clone();
        state.constrain_products(request, &index, &mut installed, &mut pinned)?;
        let rows = request.choose(&index, &installed, &pinned)?;
        let mut plan = Acquisition {
            stamp: index.stamp().clone(),
            revision: String::new(),
            installers: vec![],
            runtime: None,
            missing_runtime: vec![],
            missing_installers: vec![],
        };
        for row in rows {
            if row.product == Product::Runtime {
                let (resolved, observed) = self.signed_runtime(request, store, &index, row)?;
                let (store, target) = store.zip(request.runtime.as_ref()).ok_or(Error::Conflict)?;
                let source = store.source(target.game).at_catalog(&observed);
                plan.missing_runtime = source.missing(&row.version)?;
                let known = |f| resolved.artifacts().contains(f);
                if !plan.missing_runtime.iter().all(known) {
                    return Err(Error::Stale);
                }
                plan.runtime = Some(resolved);
            } else {
                let file = row.installer(MACHINE).ok_or(release::Error::Incompatible)?;
                if file.size > MAX_ARTIFACT_BYTES {
                    return Err(Error::Conflict);
                }
                let cached = self.package(&file.sha256);
                if regular(&cached)? {
                    file.check(&read(&cached, file.size)?)?;
                } else {
                    plan.missing_installers.push(row.product);
                }
                plan.installers.push(Installer {
                    product: row.product,
                    version: row.version.clone(),
                    file: file.clone(),
                });
            }
        }
        if plan.runtime.is_some() != request.runtime.is_some() {
            return Err(Error::Conflict);
        }
        // Include provider-owned dependencies but exclude cache hits. Another
        // attempt can supply missing files without changing the approved set.
        plan.revision = crate::revision(&(
            "products/acquire/1",
            &self.root,
            &state,
            request,
            &plan.installers,
            &plan.runtime,
        ))?;
        Ok(plan)
    }

    /// Turn a staged runtime-only selection into the exact review the host
    /// should present. Never switch an existing layout or split an installer set.
    pub fn review_runtime(
        &self,
        request: &Request,
        store: &Deployment,
        approved: &str,
        current: &game::Selection,
    ) -> Result<game::Review> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        self.signed_review(request, store, approved, current, false)
    }

    pub(super) fn signed_review(
        &self,
        request: &Request,
        store: &Deployment,
        approved: &str,
        current: &game::Selection,
        returning: bool,
    ) -> Result<game::Review> {
        let plan = self.resolve_locked(request, Some(store))?;
        let target = request.runtime.as_ref().ok_or(Error::Conflict)?;
        let runtime = plan.runtime.ok_or(Error::Conflict)?;
        if plan.revision != approved
            || !plan.installers.is_empty()
            || !plan.missing_runtime.is_empty()
            || current.target.game != target.game
            || current.target.placement != backline::Placement::GameLocal
        {
            return Err(Error::Stale);
        }
        let release = runtime.version().to_owned();
        let state = self.idle()?;
        if let Some(selected) = state
            .suite
            .as_ref()
            .and_then(|s| s.current.runtime.as_ref())
            && *selected
                != RuntimeBuild::selected(&self.catalog(&state, &request.floors)?, &release)?
        {
            return Err(Error::Stale);
        }
        let (operation, previous) = match request.installed.get(&Product::Runtime) {
            None if returning => (Operation::ReturnToSigned { release }, None),
            None => (Operation::install(release), None),
            Some(Installed::Release { version }) => {
                (Operation::Ensure { release }, Some(version.as_str()))
            }
            Some(Installed::Development { .. }) => return Err(Error::Conflict),
        };
        let review = game::plan(store, current, operation)?;
        if review.status.release.as_deref() != previous
            || review.status.development.is_some() != returning
            || review.status.layout
                != (returning || previous.is_some()).then_some(RuntimeLayout::Standalone)
            || self
                .observe_locked(store, &request.floors)?
                .as_ref()
                .map(stamp)
                != Some(plan.stamp)
        {
            return Err(Error::Stale);
        }
        Ok(review)
    }

    pub(super) fn package(&self, sha256: &str) -> PathBuf {
        self.root.join(format!(
            ".stagehand-{}.package",
            sha256.to_ascii_lowercase()
        ))
    }

    /// Install only MCP against the contracts actually in place. Requires
    /// a separate placement plan. Never execute a staged Timbre installer here.
    pub fn apply_cached_mcp(
        &self,
        context: &Context,
        approved: &str,
        trusted: impl FnOnce(&Path) -> bool,
    ) -> Result<Outcome> {
        let action = Action::InstallOrUpdate;
        let plan = self.plan(action, context)?;
        if plan.revision != approved {
            return Err(Error::Stale);
        }
        let build = plan.after.as_ref().ok_or(Error::Conflict)?;
        let bytes = if plan.before == plan.after {
            Vec::new()
        } else {
            read(&self.package(&build.sha256), build.size)?
        };
        self.apply(action, context, approved, &bytes, trusted)
    }

    pub(super) fn cache_installer(
        &self,
        product: Product,
        file: &Artifact,
        download: Option<&[u8]>,
        mut trusted: impl FnMut(Product, &Path) -> bool,
    ) -> Result<PathBuf> {
        let path = self.package(&file.sha256);
        let staged = if regular(&path)? {
            None
        } else {
            let bytes = download.ok_or(Error::Conflict)?;
            file.check(bytes)?;
            Some(staged(&self.root, bytes)?)
        };
        let candidate = staged.as_ref().map_or(path.as_path(), |t| t.path());
        file.check(&read(candidate, file.size)?)?;
        if !trusted(product, candidate) {
            return Err(Error::Untrusted);
        }
        file.check(&read(candidate, file.size)?)?;
        if let Some(temp) = staged {
            temp.persist_noclobber(&path).map_err(|e| e.error)?;
        }

        Ok(path)
    }

    /// Download outside the lock. Supply the returned missing installer
    /// bytes by product, and Backline's named files in a private import.
    /// No partial set is returned. Verified cache entries survive a retry.
    pub fn stage_set(
        &self,
        request: &Request,
        store: Option<&Deployment>,
        approved: &str,
        import: &Path,
        downloads: &BTreeMap<Product, Vec<u8>>,
        mut trusted: impl FnMut(Product, &Path) -> bool,
    ) -> Result<Staged> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        let plan = self.resolve_locked(request, store)?;
        if plan.revision != approved {
            return Err(Error::Stale);
        }
        let mut paths = BTreeMap::new();
        for entry in &plan.installers {
            let file = &entry.file;
            let path = self.cache_installer(
                entry.product,
                file,
                downloads.get(&entry.product).map(Vec::as_slice),
                &mut trusted,
            )?;
            paths.insert(entry.product, path);
        }
        if let (Some(target), Some(expected)) = (&request.runtime, &plan.runtime) {
            let store = store.ok_or(Error::Conflict)?;
            let observed = self
                .observe_locked(store, &request.floors)?
                .ok_or(Error::Stale)?;
            if stamp(&observed) != plan.stamp {
                return Err(Error::Stale);
            }
            let source = store.source(target.game).at_catalog(&observed);
            if source.stage(expected.version(), import)? != *expected {
                return Err(Error::Stale);
            }
        }
        let after = self.resolve_locked(request, store)?;
        if after.revision != approved
            || after.runtime != plan.runtime
            || !after.missing_installers.is_empty()
            || !after.missing_runtime.is_empty()
        {
            return Err(Error::Stale);
        }
        Ok(Staged {
            installers: paths,
            runtime: after.runtime,
        })
    }
}
