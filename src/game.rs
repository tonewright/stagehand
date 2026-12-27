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

// Product policy only. Backline validates support and interprets legacy receipts
// using its original defaults. Never use this choice for an update or handoff.
pub(crate) fn install_layout() -> RuntimeLayout {
    RuntimeLayout::Standalone
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Inspect,
    Install {
        release: String,
        #[serde(default = "install_layout")]
        layout: RuntimeLayout,
    },
    MigrateLayout {
        layout: RuntimeLayout,
    },
    RollbackLayout,
    Ensure {
        release: String,
    },
    Migrate {
        release: String,
        addons: Vec<Addon>,
    },
    Repair,
    Retire {
        product: String,
    },
}

impl Operation {
    /// ONE-WAY-IN for a fresh game-local install. The review always includes
    /// the concrete layout. Unsupported targets fail without trying Proxy.
    pub fn install(release: impl Into<String>) -> Self {
        Self::Install {
            release: release.into(),
            layout: install_layout(),
        }
    }

    pub(crate) fn intent(&self) -> Option<Intent> {
        Some(match self {
            Self::Inspect => return None,
            Self::Install { release, layout } => Intent::Install {
                release: release.clone(),
                layout: *layout,
            },
            Self::MigrateLayout { layout } => Intent::MigrateLayout { layout: *layout },
            Self::RollbackLayout => Intent::RollbackLayout,
            Self::Ensure { release } => Intent::Ensure {
                release: release.clone(),
            },
            Self::Migrate { release, addons } => Intent::Migrate {
                release: release.clone(),
                addons: addons.clone(),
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
    pub directory_identity: [u64; 2],
    pub supported_layouts: &'static [RuntimeLayout],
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
    pub local: Option<LayoutPreview>,
    pub steps: Vec<Step>,
    pub original_compiler: Option<String>,
    pub revision: String,
}

pub fn inspect(store: &Deployment, selection: &Selection) -> Result<Review> {
    plan(store, selection, Operation::Inspect)
}

/// Guidance for custody refusals. None of these responses permits an
/// automatic retry, a new registration or switching to the other writer.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NextStep {
    CheckRegistration,
    ReviewRetirement,
    CheckSharedStore,
    RequestOvertoneRelease,
    RecoverOvertone,
    VerifyOwnership,
    ConsultCurrentOwner,
    InspectReleasedFiles,
    ReconcileBackline,
}

pub fn next_step(error: &Error) -> Option<NextStep> {
    use NextStep::*;
    Some(match error {
        Error::RegistrationUncertain => CheckRegistration,
        Error::Replacement | Error::Quarantined => ReviewRetirement,
        Error::SharedStoreRequired => CheckSharedStore,
        Error::HandoffRequired => RequestOvertoneRelease,
        Error::HandoffUnfinished => RecoverOvertone,
        Error::OwnershipUnknown => VerifyOwnership,
        Error::OwnedElsewhere => ConsultCurrentOwner,
        Error::InventoryChanged => InspectReleasedFiles,
        Error::RecoveryRequired => ReconcileBackline,
        _ => return None,
    })
}

/// Inspect the old binding even when the path no longer resolves. This is
/// separate from retiring a product and never registers a replacement.
pub fn retirement(store: &Deployment, id: &str) -> Result<Retirement> {
    store.target(id)?.retirement()
}

pub fn plan(store: &Deployment, selection: &Selection, operation: Operation) -> Result<Review> {
    let install = store.target(&selection.id)?;
    let mut guard = install.read_guard()?;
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
    let mut blockers = Vec::new();
    if selection.owner != Owner::Backline {
        blockers.push(Blocker::OwnerUnconfirmed)
    }
    if status.external_owner.is_some() {
        blockers.push(Blocker::ExternalOwner)
    }
    if status.release.is_none() && !matches!(operation, Operation::Install { .. }) {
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
    // A remove preview is informative even on a new registration. A plan never transfers ownership.
    let preview = if let Some(intent) = intent.filter(|_| status.external_owner.is_none()) {
        guard.check()?;
        // Custody-aware plans take Overtone's lock before Backline's
        // registry locks. Avoid holding our reader lease in the opposite order.
        if registered.target.game.uses_overtone_custody() {
            drop(guard);
            let preview = install.plan(intent)?;
            guard = install.read_guard()?;
            if revision(&guard.registration()?)? != revision(&registered)?
                || revision(&install.status(&Snapshot::capture())?)? != revision(&status)?
            {
                return Err(Error::Stale);
            }
            Some(preview)
        } else {
            Some(install.plan(intent)?)
        }
    } else {
        None
    };
    let inspection = install.inspect()?;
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
        supported_layouts: registered
            .target
            .game
            .runtime_layouts(registered.target.placement),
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
