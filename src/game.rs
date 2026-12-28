//! Review a registered game without changing its files, profile or receipt.
use crate::{
    backline::{self, *},
    revision,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    Unknown,
    Legacy,
    Backline,
}

/// Input from the coordinating product. Never grants write permission.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub id: String,
    pub target: Target,
    pub owner: Owner,
    /// All product IDs known for each Backline binding.
    pub users: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Inspect,
    Install {
        release: String,
    },
    Ensure {
        release: String,
    },
    /// Native only. The ID is a selector, never authority.
    SelectDevelopment {
        build: DevelopmentId,
    },
    /// Leave a development receipt only by explicit signed selection.
    ReturnToSigned {
        release: String,
    },
    Repair,
    Retire {
        product: String,
    },
}

impl Operation {
    /// ONE-WAY-IN for a fresh game-local install. The review always includes
    /// the concrete layout. Unsupported targets fail without fallback.
    pub fn install(release: impl Into<String>) -> Self {
        Self::Install {
            release: release.into(),
        }
    }

    pub(crate) fn intent(&self) -> Option<Intent> {
        Some(match self {
            Self::Inspect => return None,
            Self::Install { release } => Intent::Install {
                release: release.clone(),
            },
            Self::Ensure { release } => Intent::Ensure {
                release: release.clone(),
            },
            Self::SelectDevelopment { build } => Intent::SelectDevelopment {
                build: build.clone(),
            },
            Self::ReturnToSigned { release } => Intent::ReturnToSigned {
                release: release.clone(),
            },
            Self::Repair => Intent::Repair,
            Self::Retire { .. } => Intent::Remove,
        })
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    OwnerUnconfirmed,
    RegistrationOnly,
    IncompleteReferences,
    Conflict,
    SharedBinding,
    OtherBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Inspect,
    DetachProduct,
    UnregisterBinding,
    ReviewDeployment,
    Blocked,
}

#[derive(Debug, Serialize)]
pub struct Review {
    pub selection: Selection,
    pub directory_identity: [u64; 2],
    pub supports_standalone: bool,
    pub operation: Operation,
    pub status: Status,
    pub inspection: Inspection,
    pub blockers: Vec<Blocker>,
    pub disposition: Disposition,
    pub deployment: Option<Preview>,
    pub revision: String,
}

/// Deliberately omit the executable Backline plan from the public review.
#[derive(Debug, Serialize)]
pub struct Preview {
    pub bindings: Vec<String>,
    pub changed: bool,
    pub layout: Option<RuntimeLayout>,
    pub local: Option<DeploymentPreview>,
    pub steps: Vec<Step>,
    pub original_compiler: Option<String>,
    pub revision: String,
}

pub fn inspect(store: &Deployment, selection: &Selection) -> Result<Review> {
    plan(store, selection, Operation::Inspect)
}

/// Recovery guidance only. Never retry a write on a lost reply.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NextStep {
    CheckRegistration,
    ReviewRetirement,
    CheckSharedStore,
    ReconcileBackline,
}

pub fn next_step(error: &Error) -> Option<NextStep> {
    use NextStep::*;
    Some(match error {
        Error::RegistrationUncertain => CheckRegistration,
        Error::Replacement | Error::Quarantined => ReviewRetirement,
        Error::SharedStoreRequired => CheckSharedStore,
        Error::RecoveryRequired => ReconcileBackline,
        _ => return None,
    })
}

/// Inspect the old binding even when the path no longer resolves. This is
/// separate from retiring a product and never registers a replacement.
pub fn retirement(store: &Deployment, id: &str) -> Result<Retirement> {
    store.target(id)?.retirement()
}

pub(crate) fn checked_registration(
    install: &Installation,
    selection: &Selection,
) -> Result<(ReadGuard, Status, Registration)> {
    let guard = install.read_guard()?;
    let status = install.status(&Snapshot::capture())?;
    let registered = match guard.registration() {
        Err(Error::Stale) if selection.target.supports_replacement_review() => {
            drop(guard);
            let old = install.retirement()?;
            return Err(
                if old.root == selection.target.root && old.state == DirectoryState::Replaced {
                    Error::Replacement
                } else {
                    Error::Stale
                },
            );
        }
        result => result?,
    };
    verify_registration(&registered, selection, &status)?;
    if guard.origin() != status.origin() {
        return Err(Error::Stale);
    }
    if status.activity != Activity::Idle {
        return Err(Error::Held(status.activity));
    }

    guard.check()?;
    Ok((guard, status, registered))
}

pub(crate) fn verify_registration(
    registered: &Registration,
    selection: &Selection,
    status: &Status,
) -> Result<()> {
    if registered.id != selection.id
        || status.id != selection.id
        || registered.target != selection.target
        || registered.view != status.view
        || registered.bindings != status.bindings
    {
        return Err(Error::Stale);
    }
    Ok(())
}

pub(crate) fn installed(target: &Target, status: &Status) -> bool {
    if target.game.supports_standalone(target.placement) {
        status.origin().is_some()
    } else {
        // Managed bundles and the inert Example have no game-local origin.
        status.release.is_some()
    }
}

pub fn plan(store: &Deployment, selection: &Selection, operation: Operation) -> Result<Review> {
    let install = store.target(&selection.id)?;
    let (guard, status, registered) = checked_registration(&install, selection)?;
    let mut blockers = Vec::new();
    if selection.owner != Owner::Backline {
        blockers.push(Blocker::OwnerUnconfirmed)
    }
    if !installed(&registered.target, &status)
        && !matches!(
            operation,
            Operation::Install { .. } | Operation::SelectDevelopment { .. }
        )
    {
        blockers.push(Blocker::RegistrationOnly)
    }
    if selection.users.len() != status.bindings.len()
        || status.bindings.iter().any(|id| {
            selection
                .users
                .get(id)
                .is_none_or(|users| users.is_empty() || users.iter().any(|p| p.trim().is_empty()))
        })
    {
        blockers.push(Blocker::IncompleteReferences)
    }
    let mut disposition = Disposition::Inspect;
    let intent = match &operation {
        Operation::Retire { product } => {
            let users = selection
                .users
                .get(&selection.id)
                .filter(|users| users.contains(product))
                .ok_or(Error::Stale)?;
            if users.len() > 1 {
                blockers.push(Blocker::SharedBinding);
                disposition = Disposition::DetachProduct;
                None
            } else if status.bindings.len() > 1 {
                blockers.push(Blocker::OtherBindings);
                disposition = Disposition::UnregisterBinding;
                None
            } else {
                operation.intent()
            }
        }
        _ => operation.intent(),
    };
    if blockers
        .iter()
        .any(|b| !matches!(b, Blocker::SharedBinding | Blocker::OtherBindings))
    {
        disposition = Disposition::Blocked;
    }
    // Keep game-local conflicts and the approved plan on the same file observation.
    let (preview, inspection) = match intent {
        Some(intent) if registered.target.placement == Placement::GameLocal => {
            let reviewed = install.review(intent)?;
            (Some(reviewed.plan), reviewed.inspection)
        }
        Some(intent) => (Some(install.plan(intent)?), install.inspect()?),
        None => (None, install.inspect()?),
    };
    let deployment = if let Some(preview) = preview {
        if preview.generation != status.generation || preview.bindings != status.bindings {
            return Err(Error::Stale);
        }
        if preview.local.is_some() {
            if status.bindings.len() > 1 {
                blockers.push(Blocker::OtherBindings);
            }
            if selection.users.values().any(|users| users.len() > 1) {
                blockers.push(Blocker::SharedBinding);
            }
        }
        // Repair may replace missing owned files. Final removal can leave
        // a missing borrowed dependency absent, but must never recreate it.
        let allowed_missing = |slot: &Occupant| {
            let Some(local) = &preview.local else {
                return false;
            };
            if slot.sha256.is_some() || local.before.files.contains_key(slot.name) {
                return false;
            }
            let borrowed = local.before.borrowed.contains(&slot.name);
            match operation {
                Operation::Repair => !borrowed,
                Operation::Retire { .. } => borrowed && !local.after.files.contains_key(slot.name),
                _ => false,
            }
        };
        if !preview.ready()
            || !inspection.conflicts.is_empty()
            || inspection
                .slots
                .iter()
                .any(|slot| slot.drifted && !allowed_missing(slot))
        {
            blockers.push(Blocker::Conflict)
        }
        disposition = if blockers.is_empty() {
            Disposition::ReviewDeployment
        } else {
            Disposition::Blocked
        };
        Some(Preview {
            changed: preview.changed(),
            bindings: preview.bindings,
            layout: preview.layout,
            local: preview.local,
            steps: preview.steps,
            revision: preview.revision,
            original_compiler: preview.original_compiler,
        })
    } else {
        None
    };
    guard.check()?;
    let mut review = Review {
        selection: selection.clone(),
        directory_identity: registered.directory_identity,
        supports_standalone: registered
            .target
            .game
            .supports_standalone(registered.target.placement),
        operation,
        status,
        inspection,
        blockers,
        disposition,
        deployment,
        revision: String::new(),
    };
    review.revision = revision(&review)?;
    Ok(review)
}

/// Recompute the review including ownership, all references, hashes and Backline's revision.
pub fn recheck(
    store: &Deployment,
    current: &Selection,
    operation: Operation,
    approved: &str,
) -> backline::Result<Review> {
    let fresh = plan(store, current, operation)?;
    if fresh.revision != approved {
        return Err(Error::Stale);
    }
    Ok(fresh)
}
