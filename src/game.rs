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
    PendingTransfer,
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
    Ensure { release: String },
    Migrate { release: String, addons: Vec<Addon> },
    Repair,
    Retire { product: String },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    OwnerUnconfirmed,
    ExternalOwner,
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
    pub steps: Vec<Step>,
    pub original_compiler: Option<String>,
    pub revision: String,
}

pub fn inspect(store: &Deployment, selection: &Selection) -> Result<Review> {
    plan(store, selection, Operation::Inspect)
}

pub fn plan(store: &Deployment, selection: &Selection, operation: Operation) -> Result<Review> {
    let install = store.target(&selection.id)?;
    let guard = install.read_guard()?;
    let status = install.status(&Snapshot::capture())?;
    let registered = guard.registration()?;
    if registered.id != selection.id
        || registered.target != selection.target
        || registered.view != status.view
        || registered.bindings != status.bindings
    {
        return Err(Error::Stale);
    }
    if status.activity != Activity::Idle {
        return Err(Error::Held(status.activity));
    }

    guard.check()?;
    let inspection = install.inspect()?;
    let mut blockers = Vec::new();
    if selection.owner != Owner::Backline {
        blockers.push(Blocker::OwnerUnconfirmed)
    }
    if status.external_owner.is_some() {
        blockers.push(Blocker::ExternalOwner)
    }
    if status.release.is_none() {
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
        Operation::Inspect => None,
        Operation::Ensure { release } => Some(Intent::Ensure {
            release: release.clone(),
        }),
        Operation::Migrate { release, addons } => Some(Intent::Migrate {
            release: release.clone(),
            addons: addons.clone(),
        }),
        Operation::Repair => Some(Intent::Repair),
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
                Some(Intent::Remove)
            }
        }
    };
    if blockers
        .iter()
        .any(|b| !matches!(b, Blocker::SharedBinding | Blocker::OtherBindings))
    {
        disposition = Disposition::Blocked;
    }
    // A remove preview is informative even on a new registration. A plan never transfers ownership.
    let deployment = if let Some(intent) = intent.filter(|_| status.external_owner.is_none()) {
        guard.check()?;
        let preview = install.plan(intent)?;
        if !preview.ready()
            || !inspection.conflicts.is_empty()
            || inspection.slots.iter().any(|slot| slot.drifted)
        {
            blockers.push(Blocker::Conflict)
        }
        disposition = if blockers.is_empty() {
            Disposition::ReviewDeployment
        } else {
            Disposition::Blocked
        };
        Some(Preview {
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
