//! Use [native] for Backline-owned layouts. The separate delegated pilot below
//! requires the existing owner's exclusive transaction. Windows handoff uses
//! Overtone's reviewed protocol before Backline can take ownership.
#[cfg(windows)]
pub mod execution;
#[cfg(windows)]
pub mod handoff;
pub mod native;
use crate::{
    backline::{
        Activity, Environment, Error, Game, Installation, Placement, Result, Snapshot, Target,
    },
    release::{Catalog, Contracts, Product, Stamp},
    revision,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub const PROVIDER: &str = "overtone";

/// Keep both sides of a layout change on the same verified catalog. Backline
/// advances its floor even if the requested release is no longer available.
fn stage_signed(
    store: &crate::backline::Deployment,
    layout: crate::backline::RuntimeLayout,
    version: &str,
    import: &std::path::Path,
    prior: Option<&crate::backline::AcceptedCatalog>,
) -> Result<(crate::backline::AcceptedCatalog, crate::backline::Release)> {
    let source = store.source(Game::Wuwa, Some(layout))?;
    let result = prior
        .map_or(source, |catalog| source.at_catalog(catalog))
        .resolve(version, import);
    let observed = store.accepted_catalog()?;
    let resolved = result?;
    let observed = observed.ok_or(Error::Stale)?;
    let source = source.at_catalog(&observed);
    if resolved.sequence() != observed.sequence()
        || resolved.layout() != Some(layout)
        || resolved.version() != version
        || source.stage(version, import)? != resolved
        || !source.missing(version)?.is_empty()
    {
        return Err(Error::Stale);
    }
    Ok((observed, resolved))
}

/// Older journals carry no approval. Leave those for separate review.
fn require_pending(install: &Installation, directory: [u64; 2], revision: &str) -> Result<()> {
    let pending = install.pending_deployment()?.ok_or(Error::Stale)?;
    if pending.target.as_deref() != Some(install.id())
        || pending.directory_identity != directory
        || pending.revision.as_deref() != Some(revision)
    {
        return Err(Error::Stale);
    }
    Ok(())
}
const MACHINE: &str = "windows-x86_64";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Migrate,
    Rollback,
    Remove,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Proxy,
    Standalone,
}

/// Installed basenames mapped to lowercase SHA-256 digests, never paths to execute.
pub type Files = BTreeMap<String, String>;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Installed {
    pub version: String,
    pub layout: Layout,
    pub files: Files,
    /// Exact pre-migration image retained by the owner until rollback or retirement.
    pub rollback: Option<Files>,
}

/// Read by the transaction from its authoritative inventory under lock.
/// A registration or marker alone must never produce this record.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Inventory {
    pub binding: String,
    pub target: Target,
    pub directory: [u64; 2],
    pub generation: u64,
    pub users: BTreeSet<String>,
    pub installed: Option<Installed>,
    /// Original compiler and/or borrowed support files due back on final removal.
    pub original: Files,
    /// Reconciled signed index, provider contract pins and trusted compiler pin.
    pub accepted: Stamp,
    pub contracts: Contracts,
    pub compiler: String,
}

pub struct Package<'a> {
    pub catalog: &'a Catalog,
    /// All five signed assets, including both D3D12 variants for rollback.
    /// The compiler stays in place and is verified against the provider pin.
    pub assets: BTreeMap<String, &'a [u8]>,
}

/// Only an exclusive deployment owner may implement this interface. Hold the
/// directory and inventory locks from inspection through verified publication.
/// Refuse pending recovery, unsupported graphics tools, unsafe paths and
/// missing backups. Recheck the binding, revision and idle state at commit.
/// Journal the file changes and next inventory together. A lost response must
/// be reconciled by the owner before retrying. Never re-enter another writer.
pub trait Transaction {
    fn inventory(&self) -> Result<Inventory>;
    fn publish(&mut self, plan: &Plan, package: Option<&Package<'_>>) -> Result<()>;
}

#[derive(Debug, Serialize)]
pub struct Plan {
    action: Action,
    before: Inventory,
    after: Inventory,
    delegation: String,
    revision: String,
}

impl Plan {
    pub fn action(&self) -> Action {
        self.action
    }
    pub fn before(&self) -> &Inventory {
        &self.before
    }
    pub fn after(&self) -> &Inventory {
        &self.after
    }
    pub fn revision(&self) -> &str {
        &self.revision
    }
    pub fn destination(&self) -> &Files {
        expected(&self.after)
    }
}

fn expected(state: &Inventory) -> &Files {
    state
        .installed
        .as_ref()
        .map_or(&state.original, |i| &i.files)
}

fn valid(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

// The five-file and three-file layouts are deliberately exact. A missing
// startup module, a tool in its slot or an absent schema needs separate review.
fn check_image(layout: Layout, files: &Files, pin: &str) -> Result<()> {
    let names = [
        "dxcompiler.dll",
        "overtone.settings.json",
        "d3d12.dll",
        "dxgi.dll",
        "version.dll",
    ];
    let count = if layout == Layout::Proxy { 5 } else { 3 };
    if files.len() != count
        || names[..count]
            .iter()
            .any(|name| !files.get(*name).is_some_and(|s| valid(s)))
        || files["dxcompiler.dll"] != pin
    {
        return Err(Error::Blocked);
    }
    Ok(())
}

fn inspect(install: &Installation, state: &Inventory) -> Result<String> {
    let guard = install.read_guard()?;
    let registration = guard.registration()?;
    let status = install.status(&Snapshot::capture())?;
    if status.activity != Activity::Idle {
        return Err(Error::Held(status.activity));
    }
    if registration.id != state.binding
        || registration.target != state.target
        || registration.directory_identity != state.directory
        || registration.view != status.view
        || registration.bindings != status.bindings
    {
        return Err(Error::Stale);
    }
    if state.target.game != Game::Wuwa
        || state.target.environment != Environment::Windows
        || state.target.placement != Placement::GameLocal
        || status.external_owner.as_deref() != Some(PROVIDER)
        || status.release.is_some()
        || !status.addons.is_empty()
        || status.bindings.len() != 1
        || status.bindings[0] != state.binding
        || state.users.len() != 1
        || !state.users.contains(PROVIDER)
    {
        return Err(Error::Blocked);
    }
    guard.check()?;
    let inspection = install.inspect()?;
    if !inspection.conflicts.is_empty() || inspection.slots.iter().any(|s| s.drifted || s.owned) {
        return Err(Error::Blocked);
    }
    let found: Files = inspection
        .slots
        .into_iter()
        .filter_map(|s| s.sha256.map(|hash| (s.name.to_owned(), hash)))
        .collect();
    if &found != expected(state) {
        return Err(Error::Stale);
    }
    guard.check()?;
    revision(&(registration, status.generation, status.last_revision))
}

fn transition(
    state: &Inventory,
    action: Action,
    pkg: Option<&Package<'_>>,
) -> Result<Option<Installed>> {
    let old = state.installed.as_ref().ok_or(Error::Stale)?;
    check_image(old.layout, &old.files, &state.compiler)?;
    for (name, hash) in &state.original {
        match name.as_str() {
            "dxcompiler.dll" if valid(hash) => (),
            "overtone.settings.json" if old.files.get(name) == Some(hash) => (),
            _ => return Err(Error::MissingOriginal),
        }
    }
    if action == Action::Remove {
        if pkg.is_some() {
            return Err(Error::Setup("removal requires no package"));
        }
        return Ok(None);
    }
    let pkg = pkg.ok_or(Error::Release("both layouts must be staged"))?;
    pkg.catalog
        .current()
        .map_err(|_| Error::Release("expired catalog"))?;
    if pkg.catalog.stamp() != &state.accepted {
        return Err(Error::Stale);
    }
    let row = pkg
        .catalog
        .releases()
        .find(|r| {
            r.product == Product::Runtime
                && r.version == old.version
                && !state.contracts.is_empty()
                && r.agrees(&state.contracts)
        })
        .ok_or(Error::Release(
            "installed runtime unavailable or incompatible",
        ))?;
    let checked = |name: &str| -> Result<String> {
        let asset = row
            .files
            .iter()
            .find(|f| f.name == name && f.machine.as_deref().is_none_or(|m| m == MACHINE))
            .ok_or(Error::Release("missing compatible runtime asset"))?;
        let bytes = pkg
            .assets
            .get(name)
            .ok_or(Error::Release("unstaged asset"))?;
        asset
            .check(bytes)
            .map_err(|_| Error::Release("runtime digest or size mismatch"))?;
        Ok(asset.sha256.to_ascii_lowercase())
    };
    let schema = checked("overtone.settings.json")?;
    let proxy = Files::from([
        ("dxcompiler.dll".into(), state.compiler.clone()),
        ("overtone.settings.json".into(), schema),
        ("d3d12.dll".into(), checked("overtone-d3d12.dll")?),
        ("dxgi.dll".into(), checked("overtone-dxgi.dll")?),
        ("version.dll".into(), checked("overtone-start.dll")?),
    ]);
    let standalone = Files::from([
        ("dxcompiler.dll".into(), state.compiler.clone()),
        (
            "overtone.settings.json".into(),
            proxy["overtone.settings.json"].clone(),
        ),
        ("d3d12.dll".into(), checked("overtone-d3d12-runtime.dll")?),
    ]);
    if pkg.assets.len() != 5 || proxy["d3d12.dll"] == standalone["d3d12.dll"] {
        return Err(Error::Release("ambiguous runtime package"));
    }
    let (layout, files, rollback) = match (action, old.layout) {
        (Action::Migrate, Layout::Proxy) if old.files == proxy && old.rollback.is_none() => {
            (Layout::Standalone, standalone, Some(proxy))
        }
        (Action::Rollback, Layout::Standalone)
            if old.files == standalone && old.rollback.as_ref() == Some(&proxy) =>
        {
            (Layout::Proxy, proxy, None)
        }
        _ => return Err(Error::Blocked),
    };
    Ok(Some(Installed {
        version: old.version.clone(),
        layout,
        files,
        rollback,
    }))
}

/// Review only a sole, already delegated WuWa installation. Never delegate it here.
pub fn plan(
    install: &Installation,
    owner: &impl Transaction,
    action: Action,
    package: Option<&Package<'_>>,
) -> Result<Plan> {
    let before = owner.inventory()?;
    let mut after = before.clone();
    after.installed = transition(&before, action, package)?;
    after.generation = before.generation.checked_add(1).ok_or(Error::Record)?;
    // Hash the staged data before the final target, activity and slot checks.
    let delegation = inspect(install, &before)?;
    let revision = revision(&("wuwa/1", action, &delegation, &before, &after))?;
    Ok(Plan {
        action,
        before,
        after,
        delegation,
        revision,
    })
}

/// Reconstruct the approved change, hand it to the sole owner once, then check
/// both its receipt and the physical installation. Never retry a failed write.
pub fn apply(
    install: &Installation,
    owner: &mut impl Transaction,
    approved: &Plan,
    package: Option<&Package<'_>>,
) -> Result<Inventory> {
    let fresh = plan(install, owner, approved.action, package)?;
    if fresh.revision != approved.revision {
        return Err(Error::Stale);
    }
    if let Err(failure) = owner.publish(&fresh, package) {
        // A provider can lose its response after committing. Never tell a
        // caller that a cancelled or timed-out operation was a clean failure
        // unless both the inventory and the game still match the old state.
        if owner.inventory().as_ref().ok() != Some(&fresh.before)
            || inspect(install, &fresh.before).ok().as_ref() != Some(&fresh.delegation)
        {
            return Err(Error::RecoveryRequired);
        }
        return Err(failure);
    }
    let actual = owner.inventory().map_err(|_| Error::RecoveryRequired)?;
    if actual != fresh.after
        || inspect(install, &fresh.after).map_err(|_| Error::RecoveryRequired)? != fresh.delegation
    {
        return Err(Error::RecoveryRequired);
    }
    Ok(actual)
}
