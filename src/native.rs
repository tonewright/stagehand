//! Reviewed Backline-owned game-local changes. The caller must hold its product
//! reference lock and supply a fresh authoritative selection for each call.
//! Route every deployment through the same user store. Stop on competing
//! work or drift. A Backline lease only protects cooperating writers.
//! Never accept a checkpoint or an ownership claim from an untrusted request.
mod provider;
use crate::{
    backline::{
        Action, Activity, Deployment, Error, FileInventory, Installation, PendingOrigins,
        Placement, Progress, Result, RuntimeLayout, RuntimeOrigin, Snapshot, Status,
    },
    game::{self, Operation, Owner, Review, Selection},
    revision,
};
pub use provider::{Binding, Bindings, RegistrationRecovery, RegistrationReview};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// Installed basenames mapped to lowercase SHA-256 digests, never paths to execute.
pub type Files = BTreeMap<String, String>;

pub const PROVIDER: &str = "overtone";

/// Older journals carry no approval. Leave those for separate review.
fn require_pending(install: &Installation, saved: &Checkpoint, prior: &Status) -> Result<()> {
    let pending = install.pending_deployment()?.ok_or(Error::Stale)?;
    if pending.target.as_deref() != Some(install.id())
        || pending.directory_identity != saved.directory
        || pending.revision.as_deref() != Some(&saved.deployment)
    {
        return Err(Error::Stale);
    }
    let expected = saved.origins.clone().unwrap_or_else(|| PendingOrigins {
        before: prior.origin(),
        after: saved.release.clone().map(RuntimeOrigin::Signed),
    });
    check_pending_origins(&expected, pending.origins.as_ref())
}

fn check_pending_origins(expected: &PendingOrigins, actual: Option<&PendingOrigins>) -> Result<()> {
    // Only signed deployments predate journal origins. A missing pair
    // cannot identify a development build, even with identical file bytes.
    use RuntimeOrigin::Signed;
    match actual {
        Some(pair) if pair == expected => Ok(()),
        None => match (&expected.before, &expected.after) {
            (Some(Signed(_)), None | Some(Signed(_))) | (None, Some(Signed(_))) => Ok(()),
            _ => Err(Error::Stale),
        },
        _ => Err(Error::Stale),
    }
}

fn exclusive(selection: &Selection, status: &Status) -> Result<()> {
    if status.activity != Activity::Idle {
        return Err(Error::Held(status.activity));
    }
    sole_provider(selection, status)
}

fn sole_provider(selection: &Selection, status: &Status) -> Result<()> {
    if selection.target.placement != Placement::GameLocal
        || !selection
            .target
            .game
            .supports_standalone(selection.target.placement)
        || status.placement != Placement::GameLocal
        || selection.owner != Owner::Backline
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

/// Derive the requested result independently of Backline's preview.
fn desired(current: Option<RuntimeOrigin>, operation: &Operation) -> Result<Option<RuntimeOrigin>> {
    use RuntimeOrigin::{Development, Signed};
    Ok(match (operation, current) {
        (Operation::Install { release }, None)
        | (Operation::Ensure { release }, Some(Signed(_)))
        | (Operation::ReturnToSigned { release }, Some(Development(_))) => {
            Some(Signed(release.clone()))
        }
        (Operation::SelectDevelopment { build }, _) => Some(Development(build.clone())),
        (Operation::Repair, Some(active)) => Some(active),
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
    let Some(RuntimeOrigin::Signed(version)) = desired(status.origin(), operation)? else {
        return Err(Error::Setup("expected a signed runtime operation"));
    };
    let source = store.source(current.target.game);
    let resolved = source.resolve(&version, import)?;
    let catalog = store.accepted_catalog()?.ok_or(Error::Stale)?;
    let source = source.at_catalog(&catalog);
    if resolved.sequence() != catalog.sequence()
        || resolved.layout() != Some(RuntimeLayout::Standalone)
        || resolved.version() != version
        || source.stage(&version, import)? != resolved
        || !source.missing(&version)?.is_empty()
    {
        return Err(Error::Stale);
    }
    Ok(())
}

/// Persist alongside the product's approval before invoking apply. This is
/// evidence for readback, never a replacement receipt or an undo journal.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub(crate) operation: Operation,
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
    // Existing signed checkpoints lack this field. Do not invent a prior origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origins: Option<PendingOrigins>,
    files: Files,
    owned: BTreeSet<String>,
}

fn observed(review: &Review) -> Files {
    review
        .inspection
        .slots
        .iter()
        .filter_map(|s| Some((s.name.to_owned(), s.sha256.clone()?)))
        .collect()
}

fn valid_origin(image: &FileInventory) -> bool {
    matches!(
        (image.layout, &image.release, &image.development),
        (None, None, None)
            | (Some(RuntimeLayout::Standalone), Some(_), None)
            | (Some(RuntimeLayout::Standalone), None, Some(_))
    )
}

fn inventory(image: &FileInventory) -> Files {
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
    let before = status.origin();
    let expected = desired(before.clone(), &review.operation)?;
    if preview.bindings != status.bindings
        || status.layout != local.before.layout
        || review.inspection.layout != status.layout
        || status.release != local.before.release
        || status.development != local.before.development
        || !valid_origin(&local.before)
        || before != local.before.origin()
        || observed(review) != inventory(&local.before)
        || preview.layout != after.layout
        || after.origin() != expected
        || !valid_origin(after)
        || (before != expected && !preview.changed)
    {
        return Err(Error::Stale);
    }
    // Both inventories include untouched files such as disabled graphics tools.
    // Only a placement or an already owned Keep predicts ownership on readback.
    let owned = preview
        .steps
        .iter()
        .filter(|step| match step.action {
            Action::Create | Action::Preserve | Action::Update => true,
            Action::Keep => review
                .inspection
                .slots
                .iter()
                .any(|slot| slot.name == step.name && slot.owned),
            Action::Select | Action::Borrow | Action::Remove | Action::Restore | Action::Block => {
                false
            }
        })
        .map(|step| step.name.clone())
        .collect::<BTreeSet<_>>();
    if owned.iter().any(|name| {
        !after.files.contains_key(name.as_str()) || after.borrowed.contains(&name.as_str())
    }) {
        return Err(Error::Stale);
    }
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
        origins: Some(PendingOrigins {
            before,
            after: expected,
        }),
        files: inventory(after),
        owned,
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
    let expected = saved.origins.as_ref().map_or_else(
        || saved.release.clone().map(RuntimeOrigin::Signed),
        |origins| origins.after.clone(),
    );
    if let Some(origins) = &saved.origins {
        if desired(origins.before.clone(), &saved.operation)? != expected
            || (status.generation == saved.generation && status.origin() != origins.before)
        {
            return Err(Error::Stale);
        }
    } else if status.development.is_some()
        || matches!(
            saved.operation,
            Operation::SelectDevelopment { .. } | Operation::ReturnToSigned { .. }
        )
    {
        return Err(Error::Stale);
    }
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
        require_pending(&install, saved, &status)?;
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
        || s.origin() != expected
        || review.inspection.layout != s.layout
        || !review.inspection.conflicts.is_empty()
        || observed(&review) != saved.files
        || review
            .inspection
            .slots
            .iter()
            .any(|slot| slot.drifted || slot.owned != saved.owned.contains(slot.name))
    {
        return Err(Error::Stale);
    }
    Ok(Outcome::Committed)
}

/// Invoke the sole writer once. On any ambiguous failure retain the checkpoint
/// and call reconcile, including when a process exits without receiving a reply.
pub fn apply(
    store: &Deployment,
    current: &Selection,
    saved: &Checkpoint,
    proceed: impl FnMut(Progress<'_>) -> bool,
) -> Result<Outcome> {
    // Runtime selection involving local code requires a fresh bin review.
    // Removal remains available with only the proven receipt and checkpoint.
    if matches!(
        saved.operation,
        Operation::SelectDevelopment { .. } | Operation::ReturnToSigned { .. }
    ) || matches!(saved.operation, Operation::Repair)
        && saved
            .origins
            .as_ref()
            .is_some_and(|pair| matches!(pair.before, Some(RuntimeOrigin::Development(_))))
    {
        return Err(Error::Blocked);
    }
    let review = game::recheck(store, current, saved.operation.clone(), &saved.review)?;
    apply_reviewed(store, &review, saved, proceed)
}

/// The product bin also uses this after reconstructing the product-bound review.
pub(crate) fn apply_reviewed(
    store: &Deployment,
    review: &Review,
    saved: &Checkpoint,
    proceed: impl FnMut(Progress<'_>) -> bool,
) -> Result<Outcome> {
    if revision(&checkpoint(review)?)? != revision(saved)? {
        return Err(Error::Stale);
    }
    let current = &review.selection;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_signed_work_can_recover_without_journal_origins() {
        let signed = Some(RuntimeOrigin::Signed("26.1224.0".into()));
        let dev = |byte: &str| {
            Some(RuntimeOrigin::Development(
                serde_json::from_value(byte.repeat(64).into()).unwrap(),
            ))
        };
        let pair = |before, after| PendingOrigins { before, after };
        for legacy in [
            pair(None, signed.clone()),
            pair(signed.clone(), signed.clone()),
            pair(signed.clone(), None),
        ] {
            check_pending_origins(&legacy, None).unwrap();
        }
        let switch = pair(dev("a"), dev("b"));
        for expected in [
            pair(None, dev("a")),
            pair(dev("a"), None),
            pair(signed.clone(), dev("a")),
            pair(dev("a"), signed),
            switch.clone(),
        ] {
            check_pending_origins(&expected, Some(&expected)).unwrap();
            assert!(matches!(
                check_pending_origins(&expected, None),
                Err(Error::Stale)
            ));
        }
        for wrong in [pair(dev("b"), dev("b")), pair(dev("a"), dev("a"))] {
            assert!(matches!(
                check_pending_origins(&switch, Some(&wrong)),
                Err(Error::Stale)
            ));
        }
    }
}
