//! Reviewed Backline-owned game-local changes. The caller must hold its product
//! reference lock and supply a fresh authoritative selection for each call.
//! The host must also exclude independent writers throughout registration,
//! changes and recovery. A Backline lease only protects cooperating writers.
//! In particular, legacy ZZZ deployments do not participate in WuWa custody.
//! Never accept a checkpoint or an ownership claim from an untrusted request.
use crate::{
    backline::{
        Activity, Deployment, Error, Game, Installation, LayoutImage, Placement, Progress, Result,
        RuntimeLayout, Snapshot, Status,
    },
    game::{self, Operation, Owner, Review, Selection},
    revision,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// Installed basenames mapped to lowercase SHA-256 digests, never paths to execute.
pub type Files = BTreeMap<String, String>;

pub const PROVIDER: &str = "overtone";

/// Keep both sides of a layout change on the same verified catalog. Backline
/// advances its floor even if the requested release is no longer available.
pub(crate) fn stage_signed(
    store: &Deployment,
    game: Game,
    layout: RuntimeLayout,
    version: &str,
    import: &Path,
    prior: Option<&crate::backline::AcceptedCatalog>,
) -> Result<(crate::backline::AcceptedCatalog, crate::backline::Release)> {
    let source = store.source(game, Some(layout))?;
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
pub(crate) fn require_pending(
    install: &Installation,
    directory: [u64; 2],
    revision: &str,
) -> Result<()> {
    let pending = install.pending_deployment()?.ok_or(Error::Stale)?;
    if pending.target.as_deref() != Some(install.id())
        || pending.directory_identity != directory
        || pending.revision.as_deref() != Some(revision)
    {
        return Err(Error::Stale);
    }
    Ok(())
}

fn exclusive(selection: &Selection, status: &Status) -> Result<()> {
    if status.activity != Activity::Idle {
        return Err(Error::Held(status.activity));
    }
    if selection.target.placement != Placement::GameLocal
        || selection
            .target
            .game
            .runtime_layouts(selection.target.placement)
            .is_empty()
        || status.placement != Placement::GameLocal
        || selection.owner != Owner::Backline
        || status.external_owner.is_some()
        || !status.addons.is_empty()
        || status.id != selection.id
        || status.bindings != std::slice::from_ref(&selection.id)
        || selection.users.len() != 1
        || !selection
            .users
            .get(&selection.id)
            .is_some_and(|u| u.len() == 1 && u.contains(PROVIDER))
    {
        return Err(Error::Blocked);
    }
    Ok(())
}

type Choice<'a> = (RuntimeLayout, &'a str);

/// The requested result, independent of the deployment preview. An absent
/// result means removal. Legacy file adoption is never a layout migration.
fn desired<'a>(status: &'a Status, operation: &'a Operation) -> Result<Option<Choice<'a>>> {
    use RuntimeLayout::{Proxy, Standalone};
    let current = status.layout.zip(status.release.as_deref());
    Ok(match (operation, current) {
        (Operation::Install { layout, release }, None) if status.release.is_none() => {
            Some((*layout, release))
        }
        (Operation::MigrateLayout { layout: Standalone }, Some((Proxy, version))) => {
            Some((Standalone, version))
        }
        (Operation::RollbackLayout, Some((Standalone, _))) => Some((
            Proxy,
            status.rollback_release.as_deref().ok_or(Error::Blocked)?,
        )),
        (Operation::Ensure { release }, Some((layout, _))) => Some((layout, release)),
        (Operation::Repair, Some(_)) => current,
        (Operation::Retire { product }, Some(_)) if product == PROVIDER => None,
        _ => return Err(Error::Blocked),
    })
}

/// Populate Backline's private cache from a signed local import. Resolution
/// advances its catalog floor even if the requested release is unavailable.
/// No read lease is held during acquisition. Always review again afterward.
pub fn stage(
    store: &Deployment,
    current: &Selection,
    operation: &Operation,
    import: &Path,
) -> Result<()> {
    let review = game::inspect(store, current)?;
    let status = &review.status;
    exclusive(current, status)?;
    let Some(next) = desired(status, operation)? else {
        return Err(Error::Setup("removal requires no package"));
    };
    let previous = match operation {
        Operation::MigrateLayout { .. } | Operation::RollbackLayout => {
            status.layout.zip(status.release.as_deref())
        }
        _ => None,
    };
    let mut catalog = None;
    for (layout, version) in previous.into_iter().chain([next]) {
        let (observed, _) = stage_signed(
            store,
            current.target.game,
            layout,
            version,
            import,
            catalog.as_ref(),
        )?;
        catalog = Some(observed);
    }
    Ok(())
}

/// Persist alongside the product's approval before invoking apply. This is
/// evidence for readback, never a replacement receipt or an undo journal.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    operation: Operation,
    review: String,
    deployment: String,
    binding: String,
    directory: [u64; 2],
    prior_status: String,
    prior_inspection: String,
    generation: u64,
    changed: bool,
    layout: Option<RuntimeLayout>,
    release: Option<String>,
    rollback_release: Option<String>,
    files: Files,
    borrowed: BTreeSet<String>,
}

pub(crate) fn observed(review: &Review) -> Files {
    review
        .inspection
        .slots
        .iter()
        .filter_map(|s| Some((s.name.to_owned(), s.sha256.clone()?)))
        .collect()
}

fn inventory(image: &LayoutImage) -> Files {
    image
        .files
        .iter()
        .map(|(&name, hash)| (name.to_owned(), hash.clone()))
        .collect()
}

/// Build from the exact game review presented to the user. Apply will
/// reconstruct the entire checkpoint using a fresh guarded plan.
pub fn checkpoint(review: &Review) -> Result<Checkpoint> {
    let status = &review.status;
    exclusive(&review.selection, status)?;
    let preview = review.deployment.as_ref().ok_or(Error::Blocked)?;
    let local = preview.local.as_ref().ok_or(Error::Blocked)?;
    let after = &local.after;
    if !review.blockers.is_empty() || status.recovery_required {
        return Err(Error::Blocked);
    }
    if preview.bindings != status.bindings
        || status.layout != local.before.layout
        || review.inspection.layout != status.layout
        || status.release != local.before.release
        || observed(review) != inventory(&local.before)
        || preview.layout != after.layout
        || after.layout.zip(after.release.as_deref()) != desired(status, &review.operation)?
        || after.layout.is_some() != after.release.is_some()
    {
        return Err(Error::Stale);
    }
    let rollback_release = match review.operation {
        Operation::MigrateLayout { .. } => status.release.clone(),
        Operation::RollbackLayout | Operation::Retire { .. } => None,
        _ => status.rollback_release.clone(),
    };
    Ok(Checkpoint {
        operation: review.operation.clone(),
        review: review.revision.clone(),
        deployment: preview.revision.clone(),
        binding: revision(&(&review.selection, &status.view))?,
        directory: review.directory_identity,
        prior_status: revision(status)?,
        prior_inspection: revision(&review.inspection)?,
        generation: status.generation,
        changed: preview.changed,
        layout: after.layout,
        release: after.release.clone(),
        rollback_release,
        files: inventory(after),
        borrowed: after.borrowed.iter().map(|&name| name.to_owned()).collect(),
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Committed,
    Unchanged,
    RecoveryRequired,
}

/// No retries. A pending journal must be recovered by Backline. An unexpected
/// generation, owner, mapping, file or ownership bit invalidates the approval.
pub fn reconcile(store: &Deployment, current: &Selection, saved: &Checkpoint) -> Result<Outcome> {
    let install = store.target(&current.id)?;
    let mut status = install.status(&Snapshot::capture())?;
    exclusive(current, &status)?;
    if revision(&(current, &status.view))? != saved.binding {
        return Err(Error::Stale);
    }
    if status.recovery_required {
        // A pending journal excludes read guards. Check the last committed
        // state first. Backline reopens the physical target under its write lock.
        status.recovery_required = false;
        if revision(&status)? != saved.prior_status {
            return Err(Error::Stale);
        }
        require_pending(&install, saved.directory, &saved.deployment)?;
        return Ok(Outcome::RecoveryRequired);
    }
    let review = game::inspect(store, current)?;
    let s = &review.status;
    exclusive(current, s)?;
    if review.directory_identity != saved.directory
        || revision(&(current, &s.view))? != saved.binding
    {
        return Err(Error::Stale);
    }
    if revision(s)? == saved.prior_status && revision(&review.inspection)? == saved.prior_inspection
    {
        return Ok(Outcome::Unchanged);
    }
    if !saved.changed
        || saved.generation.checked_add(1) != Some(s.generation)
        || s.last_revision.as_ref() != Some(&saved.deployment)
        || s.layout != saved.layout
        || s.release != saved.release
        || s.rollback_release != saved.rollback_release
        || review.inspection.layout != s.layout
        || !review.inspection.conflicts.is_empty()
        || observed(&review) != saved.files
        || review.inspection.slots.iter().any(|slot| {
            let owned =
                s.release.is_some() && slot.sha256.is_some() && !saved.borrowed.contains(slot.name);
            slot.drifted || slot.owned != owned
        })
    {
        return Err(Error::Stale);
    }
    Ok(Outcome::Committed)
}

impl Checkpoint {
    #[cfg(windows)]
    pub(crate) fn migration(&self) -> Option<(&str, &Files)> {
        if matches!(
            self.operation,
            Operation::MigrateLayout {
                layout: RuntimeLayout::Standalone
            }
        ) {
            Some((self.release.as_deref()?, &self.files))
        } else {
            None
        }
    }

    pub(crate) fn recheck(&self, store: &Deployment, current: &Selection) -> Result<()> {
        let review = game::recheck(store, current, self.operation.clone(), &self.review)?;
        if revision(&checkpoint(&review)?)? != revision(self)? {
            return Err(Error::Stale);
        }
        Ok(())
    }
}

/// Invoke the sole writer once. On any ambiguous failure retain the checkpoint
/// and call reconcile, including when a process exits without receiving a reply.
pub fn apply(
    store: &Deployment,
    current: &Selection,
    saved: &Checkpoint,
    proceed: impl FnMut(Progress<'_>) -> bool,
) -> Result<Outcome> {
    saved.recheck(store, current)?;
    let intent = saved.operation.intent().ok_or(Error::Blocked)?;
    store
        .target(&current.id)?
        .apply_with_progress(intent, &saved.deployment, proceed)?;
    let outcome = reconcile(store, current, saved)?;
    match (saved.changed, outcome) {
        (true, Outcome::Committed) | (false, Outcome::Unchanged) => Ok(outcome),
        (_, Outcome::RecoveryRequired) => Err(Error::RecoveryRequired),
        _ => Err(Error::Stale),
    }
}

/// Explicitly undo an interrupted change. Never initiate a new deployment.
pub fn recover(store: &Deployment, current: &Selection, saved: &Checkpoint) -> Result<()> {
    if reconcile(store, current, saved)? != Outcome::RecoveryRequired {
        return Err(Error::Blocked);
    }
    store
        .target(&current.id)?
        .recover_revision(&saved.deployment)?;
    if reconcile(store, current, saved)? != Outcome::Unchanged {
        return Err(Error::Stale);
    }
    Ok(())
}
