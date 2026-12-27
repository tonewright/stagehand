//! Product changes in a private, cooperatively locked bin. Game files stay
//! under Backline. A runtime selection references its verified cache.
use super::*;
use crate::{
    backline::Deployment,
    release::{Installed, Release},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeBuild {
    pub version: String,
    /// The product is one signed release. Backline selects its payload for
    /// each game independently, including any pinned external dependencies.
    pub manifest: String,
}

impl RuntimeBuild {
    pub(super) fn selected(index: &Catalog, version: &str) -> Result<Self> {
        let row = live(index, Product::Runtime, version)?;
        Ok(Self {
            version: version.into(),
            manifest: crate::revision(row)?,
        })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductSet {
    pub runtime: Option<RuntimeBuild>,
    pub mcp: Option<Build>,
    /// Identity of the signed setup package, never an extracted executable.
    pub timbre: Option<Build>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    /// Stable platform installation identity, including the destination.
    pub target: String,
    /// Host evidence for all other consumers, contracts and activity.
    pub revision: String,
    /// Independently observed installed version, not the setup filename.
    pub timbre: Option<String>,
    pub library: Contracts,
    pub remaining: BTreeSet<String>,
}

/// The host holds its inventory lease across the call. Inspect must refuse
/// unknown or busy writers, games and pending setup. A launch is not success.
/// Never run an uninstaller as an update. None means explicit final removal.
pub trait Platform {
    fn inspect(&mut self) -> Result<Inventory>;
    fn trusted(&mut self, product: Product, package: &Path) -> bool;
    fn timbre(&mut self, setup: Option<(&Build, &Path)>) -> Result<()>;
}

#[derive(Debug, Clone, Serialize)]
pub enum SetAction {
    Activate { acquisition: String },
    Rollback,
    Remove,
}

#[derive(Debug, Serialize)]
pub struct SetPlan {
    pub action: SetAction,
    pub before: ProductSet,
    pub after: ProductSet,
    pub inventory: Inventory,
    pub stamp: Option<Stamp>,
    #[serde(skip)]
    intent: String,
    pub revision: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    format: u32,
    target: String,
    pub(super) current: ProductSet,
    previous: Option<ProductSet>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub(super) pending: Option<Change>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    intent: String,
    inventory: Inventory,
    after: ProductSet,
    revision: String,
}

#[derive(Debug, Serialize)]
pub struct SetStatus {
    pub current: ProductSet,
    pub previous: Option<ProductSet>,
    pub pending_revision: Option<String>,
    pub target: String,
}

impl From<&Record> for SetStatus {
    fn from(record: &Record) -> Self {
        Self {
            current: record.current.clone(),
            previous: record.previous.clone(),
            pending_revision: record.pending.as_ref().map(|p| p.revision.clone()),
            target: record.target.clone(),
        }
    }
}

fn live<'a>(index: &'a Catalog, product: Product, version: &str) -> Result<&'a Release> {
    index
        .releases()
        .find(|row| row.product == product && row.version == version)
        .ok_or(release::Error::Incompatible.into())
}

fn build(version: &str, file: &release::Artifact) -> Build {
    Build {
        version: version.into(),
        sha256: file.sha256.to_ascii_lowercase(),
        size: file.size,
    }
}

fn valid_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

impl ProductSet {
    fn valid(&self) -> bool {
        self.mcp.iter().chain(&self.timbre).all(|b| {
            valid_digest(&b.sha256) && b.size > 0 && b.size <= LIMIT && !b.version.is_empty()
        }) && self
            .runtime
            .as_ref()
            .is_none_or(|r| valid_digest(&r.manifest) && !r.version.is_empty())
    }
    fn timbre_version(&self) -> Option<&str> {
        self.timbre.as_ref().map(|b| b.version.as_str())
    }
}

impl State {
    fn set_revision(
        &self,
        intent: &str,
        before: &ProductSet,
        inventory: &Inventory,
        after: &ProductSet,
    ) -> Result<String> {
        Ok(crate::revision(&(
            "products/set/1",
            self.directory,
            self.generation,
            &self.floor,
            intent,
            before,
            inventory,
            after,
        ))?)
    }
    pub(super) fn check_set(&self) -> Result<()> {
        if let Some(record) = &self.suite
            && (record.format != 1
                || self.pending.is_some()
                || self.active != record.current.mcp
                || record.target.trim().is_empty()
                || !record.current.valid()
                || record.previous.as_ref().is_some_and(|p| !p.valid())
                || record.pending.as_ref().is_some_and(|p| {
                    !p.after.valid()
                        || !valid_digest(&p.revision)
                        || p.inventory.target != record.target
                        || p.inventory.timbre.as_deref() != record.current.timbre_version()
                }))
        {
            return Err(Error::Conflict);
        }
        if let Some(record) = &self.suite
            && let Some(p) = &record.pending
            && self.set_revision(&p.intent, &record.current, &p.inventory, &p.after)? != p.revision
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    pub(super) fn recovery_required(&self) -> bool {
        self.pending.is_some() || self.suite.as_ref().is_some_and(|s| s.pending.is_some())
    }

    pub(super) fn constrain(
        &self,
        request: &Request,
        index: &Catalog,
        installed: &mut BTreeMap<Product, Installed>,
        pinned: &mut Contracts,
    ) -> Result<()> {
        let Some(set) = self.suite.as_ref().map(|s| &s.current) else {
            return Ok(());
        };
        for (product, version) in [
            (
                Product::Runtime,
                set.runtime.as_ref().map(|r| r.version.as_str()),
            ),
            (Product::Timbre, set.timbre_version()),
        ] {
            let Some(version) = version else { continue };
            if request.priority.contains(&product) {
                // A game receipt can lag the product selection. Keep the
                // game's minimum version for a standalone deployment review.
                // Product activation checks its own installed version separately.
                if product == Product::Runtime
                    && request.priority == [Product::Runtime]
                    && matches!(installed.get(&product), Some(Installed::Release { .. }))
                {
                    continue;
                }
                if installed
                    .get(&product)
                    .is_some_and(|v| !matches!(v,Installed::Release{version:v} if v==version))
                {
                    return Err(Error::Stale);
                }
                installed.insert(
                    product,
                    Installed::Release {
                        version: version.into(),
                    },
                );
            } else {
                let row = live(index, product, version)?;
                if !row.agrees(pinned) {
                    return Err(release::Error::Incompatible.into());
                }
                pinned.extend(row.contracts.clone());
            }
        }
        Ok(())
    }
}

impl Bin {
    /// Review only after staging. Refresh all host inputs before applying.
    pub fn plan_set(
        &self,
        action: SetAction,
        request: &Request,
        store: Option<&Deployment>,
        host: &mut impl Platform,
    ) -> Result<SetPlan> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        self.set_locked(action, request, store, host)
    }

    fn set_locked(
        &self,
        action: SetAction,
        request: &Request,
        store: Option<&Deployment>,
        host: &mut impl Platform,
    ) -> Result<SetPlan> {
        let inventory = host.inspect()?;
        if inventory.target.trim().is_empty() || inventory.revision.trim().is_empty() {
            return Err(Error::Conflict);
        }
        if !matches!(action, SetAction::Remove)
            && let Some(store) = store
        {
            self.observe_locked(store, &request.floors)?;
        }
        let state = self.idle()?;
        let before = match &state.suite {
            Some(s) if s.target == inventory.target => s.current.clone(),
            Some(_) => return Err(Error::Stale),
            None => ProductSet {
                mcp: state.active.clone(),
                ..Default::default()
            },
        };
        if request.installed.iter().any(|(product, installed)| {
            let tracked = match product {
                Product::Runtime => before.runtime.as_ref().map(|r| r.version.as_str()),
                Product::Mcp => before.mcp.as_ref().map(|b| b.version.as_str()),
                Product::Timbre => before.timbre_version(),
            };
            match installed {
                Installed::Development { .. } => tracked.is_some(),
                Installed::Release { version } => tracked != Some(version.as_str()),
            }
        }) {
            return Err(Error::Stale);
        }
        if before.timbre_version() != inventory.timbre.as_deref() {
            return Err(Error::Stale);
        }
        let after = match &action {
            SetAction::Remove => {
                if !inventory.remaining.is_empty() {
                    return Err(Error::Shared);
                }
                ProductSet::default()
            }
            SetAction::Rollback => state
                .suite
                .as_ref()
                .and_then(|s| s.previous.clone())
                .ok_or(Error::Conflict)?,
            SetAction::Activate { acquisition } => {
                let plan = self.resolve_locked(request, store)?;
                if plan.revision != *acquisition
                    || !plan.missing_installers.is_empty()
                    || !plan.missing_runtime.is_empty()
                {
                    return Err(Error::Stale);
                }
                let mut next = before.clone();
                for item in plan.installers {
                    let b = Some(build(&item.version, &item.file));
                    match item.product {
                        Product::Mcp => next.mcp = b,
                        Product::Timbre => next.timbre = b,
                        Product::Runtime => return Err(Error::Conflict),
                    }
                }
                if let Some(runtime) = plan.runtime {
                    let index = self.catalog(&state, &request.floors)?;
                    next.runtime = Some(RuntimeBuild::selected(&index, runtime.version())?);
                }
                next
            }
        };
        if !matches!(action, SetAction::Remove) {
            self.verify_set(&state, &after, request, store, &inventory.library)?;
        }
        if before.timbre_version() == after.timbre_version() && before.timbre != after.timbre {
            return Err(Error::Conflict);
        }
        let intent = crate::revision(&(&self.root, &state, &action, request))?;
        let revision = state.set_revision(&intent, &before, &inventory, &after)?;
        Ok(SetPlan {
            intent,
            action,
            before,
            after,
            inventory,
            stamp: state.floor,
            revision,
        })
    }
    fn verify_set(
        &self,
        state: &State,
        after: &ProductSet,
        request: &Request,
        store: Option<&Deployment>,
        library: &Contracts,
    ) -> Result<()> {
        let index = self.catalog(state, &request.floors)?;
        let mut contracts = request.pinned.clone();
        for installed in request.installed.values() {
            if let Installed::Development { contracts: dev } = installed {
                for (key, n) in dev {
                    if contracts.insert(key.clone(), *n).is_some_and(|v| v != *n) {
                        return Err(release::Error::Incompatible.into());
                    }
                }
            }
        }
        let mut agree = |row: &Release| -> Result<()> {
            if !row.agrees(&contracts)
                || row
                    .contracts
                    .iter()
                    .any(|(key, n)| library.get(key).is_some_and(|min| n < min))
            {
                return Err(release::Error::Incompatible.into());
            }
            contracts.extend(row.contracts.clone());
            Ok(())
        };
        for (product, package) in [(Product::Mcp, &after.mcp), (Product::Timbre, &after.timbre)] {
            if let Some(b) = package {
                let row = live(&index, product, &b.version)?;
                agree(row)?;
                let file = row.installer(MACHINE).ok_or(release::Error::Incompatible)?;
                if build(&row.version, file) != *b {
                    return Err(Error::Conflict);
                }
                let path = self.package(&b.sha256);
                if product == Product::Mcp && state.active.as_ref() == Some(b) && !regular(&path)? {
                    // A format 1 bin may have installed the verified file directly.
                    b.check(&read(&self.root.join(ACTIVE), LIMIT)?)?;
                } else {
                    b.check(&read(&path, LIMIT)?)?;
                }
            }
        }
        if let Some(rt) = &after.runtime {
            let row = live(&index, Product::Runtime, &rt.version)?;
            agree(row)?;
            if crate::revision(row)? != rt.manifest {
                return Err(Error::Stale);
            }
            let Some(target) = request.runtime else {
                // An installer-only change can leave the selected runtime in
                // place. A rollback to a different runtime must verify its cache.
                if state
                    .suite
                    .as_ref()
                    .and_then(|s| s.current.runtime.as_ref())
                    != Some(rt)
                {
                    return Err(Error::Conflict);
                }
                return Ok(());
            };
            let store = store.ok_or(Error::Conflict)?;
            let observed = store.accepted_catalog()?.ok_or(Error::Stale)?;
            if acquisition::stamp(&observed) != *index.stamp() {
                return Err(Error::Stale);
            }
            let source = store
                .source(target.game, Some(target.layout))?
                .at_catalog(&observed);
            if !source.missing(&rt.version)?.is_empty() {
                return Err(Error::Conflict);
            }
            let runtime = source.stage(&rt.version, Path::new(""))?;
            acquisition::match_runtime(row, target, &runtime)?;
        }
        Ok(())
    }

    /// Keep the updater lock over the entire switch. The platform callback
    /// runs last. On any uncertain answer reopen and call recover_set.
    pub fn apply_set(
        &self,
        action: SetAction,
        request: &Request,
        store: Option<&Deployment>,
        approved: &str,
        host: &mut impl Platform,
    ) -> Result<Outcome> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        let plan = self.set_locked(action, request, store, host)?;
        if plan.revision != approved {
            return Err(Error::Stale);
        }
        if plan.before == plan.after {
            return Ok(Outcome::Unchanged);
        }
        // A standalone server can predate package caching. Preserve its
        // exact bytes for a later reviewed rollback, never an unknown file.
        if !matches!(plan.action, SetAction::Remove)
            && let Some(old) = &plan.before.mcp
        {
            let cache = self.package(&old.sha256);
            if !regular(&cache)? {
                let bytes = read(&self.root.join(ACTIVE), LIMIT)?;
                old.check(&bytes)?;
                staged(&self.root, &bytes)?
                    .persist_noclobber(cache)
                    .map_err(|e| e.error)?;
            } else {
                old.check(&read(&cache, LIMIT)?)?;
            }
        }
        let mut server = None;
        for (product, before, after) in [
            (Product::Mcp, &plan.before.mcp, &plan.after.mcp),
            (Product::Timbre, &plan.before.timbre, &plan.after.timbre),
        ] {
            if before != after
                && let Some(b) = after
            {
                let path = self.package(&b.sha256);
                if !host.trusted(product, &path) {
                    return Err(Error::Untrusted);
                }
                let bytes = read(&path, LIMIT)?;
                b.check(&bytes)?;
                if product == Product::Mcp {
                    server = Some(staged(&self.root, &bytes)?);
                }
            }
        }
        // Platform trust can prompt. Refresh selection, inventory and all
        // hashes before the journal or any active file is touched.
        if self
            .set_locked(plan.action.clone(), request, store, host)?
            .revision
            != approved
        {
            return Err(Error::Stale);
        }
        let mut state = self.idle()?;
        let old = self.root.join(backup(state.generation));
        if regular(&old)? {
            return Err(Error::Conflict);
        }
        state.format = 2;
        let record = state.suite.get_or_insert_with(|| Record {
            format: 1,
            target: plan.inventory.target.clone(),
            current: plan.before.clone(),
            previous: None,
            pending: None,
        });
        record.pending = Some(Change {
            intent: plan.intent,
            inventory: plan.inventory.clone(),
            after: plan.after.clone(),
            revision: plan.revision,
        });
        self.save(&state)?;
        if plan.before.mcp != plan.after.mcp {
            let active = self.root.join(ACTIVE);
            if plan.before.mcp.is_some() {
                fs::rename(&active, &old)?;
            }
            if let Some(file) = server {
                file.persist_noclobber(active).map_err(|e| e.error)?;
            }
        }
        if plan.before.timbre != plan.after.timbre {
            let path = plan.after.timbre.as_ref().map(|b| self.package(&b.sha256));
            let setup = plan.after.timbre.as_ref().zip(path.as_deref());
            if let Some((b, path)) = setup {
                b.check(&read(path, LIMIT)?)?;
            }
            // The inspected destination and ownership must still match even
            // if replacing the server was slow or triggered a process start.
            if host.inspect()? != plan.inventory {
                return Err(Error::Stale);
            }
            host.timbre(setup)?;
        }
        self.settle(host, approved)
    }

    /// Reconcile only the recorded attempt. Never run setup again after
    /// losing a reply. An unsettled or unknown outcome retains the journal.
    pub fn recover_set(&self, approved: &str, host: &mut impl Platform) -> Result<Outcome> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        self.settle(host, approved)
    }

    fn settle(&self, host: &mut impl Platform, approved: &str) -> Result<Outcome> {
        let mut state = self.state()?;
        if state.pending.is_some() {
            return Err(Error::Recovery);
        }
        let Some(record) = state.suite.as_mut() else {
            return Ok(Outcome::Unchanged);
        };
        let Some(change) = record.pending.take() else {
            return Ok(Outcome::Unchanged);
        };
        if change.revision != approved {
            return Err(Error::Stale);
        }
        let inventory = host.inspect()?;
        let mut expected = change.inventory;
        expected.timbre.clone_from(&inventory.timbre);
        if expected != inventory {
            return Err(Error::Stale);
        }
        let before = &record.current;
        let after = &change.after;
        let active = self.root.join(ACTIVE);
        let old = self.root.join(backup(state.generation));
        let moved = regular(&old)?;
        let current = if regular(&active)? {
            Some(read(&active, LIMIT)?)
        } else {
            None
        };
        let matches = |b: &Option<Build>| match (b, &current) {
            (Some(build), Some(data)) => build.check(data).is_ok(),
            (None, None) => true,
            _ => false,
        };
        let swap = before.mcp != after.mcp;
        if moved {
            if !swap {
                return Err(Error::Conflict);
            }
            before
                .mcp
                .as_ref()
                .ok_or(Error::Conflict)?
                .check(&read(&old, LIMIT)?)?;
        }
        let landed = matches(&after.mcp) && moved == (swap && before.mcp.is_some());
        let installed = inventory.timbre.as_deref();
        let result = if landed && installed == after.timbre_version() {
            // No rollback may silently uninstall a newly added product.
            let same_members = before.runtime.is_some() == after.runtime.is_some()
                && before.mcp.is_some() == after.mcp.is_some()
                && before.timbre.is_some() == after.timbre.is_some();
            record.previous = same_members.then(|| before.clone());
            record.current = change.after;
            state.active = record.current.mcp.clone();
            state.previous = None;
            state.generation += 1;
            Outcome::Committed
        } else {
            if installed != before.timbre_version() {
                return Err(Error::Conflict);
            }
            // Undo only the exact attempted server, never a new occupant.
            if moved || before.mcp.is_none() {
                if current.is_some() {
                    if !landed {
                        return Err(Error::Conflict);
                    }
                    let aside = NamedTempFile::new_in(&self.root)?.into_temp_path();
                    fs::rename(&active, &aside)?;
                }
                if moved {
                    fs::rename(&old, &active)?;
                }
            } else if !matches(&before.mcp) {
                return Err(Error::Conflict);
            }
            Outcome::Restored
        };
        self.check_active(&state)?;
        self.save(&state)?;
        Ok(result)
    }
}
