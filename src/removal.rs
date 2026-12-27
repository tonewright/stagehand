//! Aggregate read-only preflight for a product leaving its game bindings.
//! The host supplies a fresh, complete inventory on every call. This report
//! grants no write authority. Re-plan after every change to a shared binding.
use crate::{
    backline::{Deployment, Error, Result},
    game::{self, Disposition, Operation, Selection},
    native, revision,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    Ready,
    Absent,
    Busy,
    Unknown,
}

impl Check {
    fn clear(self) -> bool {
        matches!(self, Self::Ready | Self::Absent)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Scope {
    Games,
    Everything { blender: Check, clients: Check },
}

/// Evidence from the inner cleanup step. An outer installer exit code cannot
/// attest to cleanup. Leftovers are display text, never instructions to delete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cleanup {
    Complete,
    GamesOnly,
    Leftovers(Vec<String>),
    GameBusy,
    BlenderBusy,
    Usage,
    ReportUnavailable,
    Failed(Option<i32>),
}

impl Cleanup {
    /// Interpret Timbre's own exit and fresh UTF-16LE report. Never invoke
    /// the legacy uninstaller from a managed product transaction.
    pub fn from_timbre(scope: &Scope, exit: Option<i32>, report: Option<&[u8]>) -> Self {
        match exit {
            Some(0) => (),
            Some(2) => return Self::Usage,
            Some(3) => return Self::GameBusy,
            Some(4) => return Self::BlenderBusy,
            Some(5) => return Self::ReportUnavailable,
            other => return Self::Failed(other),
        }
        let Some(bytes) = report.filter(|b| b.len() % 2 == 0) else {
            return Self::ReportUnavailable;
        };
        if bytes.is_empty() {
            return match scope {
                Scope::Games => Self::GamesOnly,
                Scope::Everything { blender, clients } if blender.clear() && clients.clear() => {
                    Self::Complete
                }
                _ => Self::ReportUnavailable,
            };
        }
        let units: Vec<_> = bytes
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        let Ok(text) = String::from_utf16(&units) else {
            return Self::ReportUnavailable;
        };
        let Some(text) = text.strip_suffix("\r\n") else {
            return Self::ReportUnavailable;
        };
        let lines: Vec<_> = text.split("\r\n").map(String::from).collect();
        if lines
            .iter()
            .any(|s| s.is_empty() || s.contains(['\r', '\n', '\0']))
        {
            return Self::ReportUnavailable;
        }
        Self::Leftovers(lines)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub product: String,
    pub scope: Scope,
    pub games: Vec<Selection>,
}

impl Request {
    /// Derive the remaining work from a fresh inventory that still lists
    /// the retired binding. Only use a privately saved native checkpoint.
    /// This does not detach references, unregister, or approve another write.
    pub fn after_retirement(
        &self,
        store: &Deployment,
        id: &str,
        saved: &native::Checkpoint,
    ) -> Result<Self> {
        if !matches!(&saved.operation, Operation::Retire { product } if product == &self.product) {
            return Err(Error::Stale);
        }
        let mut remaining = self.clone();
        let index = remaining
            .games
            .iter()
            .position(|g| g.id == id)
            .ok_or(Error::Stale)?;
        let completed = remaining.games.remove(index);
        if remaining
            .games
            .iter()
            .any(|g| g.id == id || g.users.contains_key(id))
        {
            return Err(Error::Record);
        }
        match native::reconcile(store, &completed, saved)? {
            native::Outcome::Committed => Ok(remaining),
            native::Outcome::Unchanged => Err(Error::Stale),
            native::Outcome::RecoveryRequired => Err(Error::RecoveryRequired),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Target {
    Reviewed {
        review: Box<game::Review>,
    },
    Failed {
        selection: Box<Selection>,
        code: &'static str,
        message: String,
        next_step: Option<game::NextStep>,
    },
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub product: String,
    pub scope: Scope,
    pub targets: Vec<Target>,
    /// A blocked inventory has no approvable revision.
    pub revision: Option<String>,
}

impl Report {
    /// Reuse the exact game review from a clear aggregate preflight.
    /// Recheck the aggregate revision after consent before using its results.
    pub fn reviewed(&self, id: &str) -> Result<&game::Review> {
        self.revision.as_ref().ok_or(Error::Blocked)?;
        self.targets
            .iter()
            .find_map(|target| match target {
                Target::Reviewed { review } if review.selection.id == id => Some(review.as_ref()),
                _ => None,
            })
            .ok_or(Error::Stale)
    }
}

pub fn review(store: &Deployment, request: &Request) -> Result<Report> {
    let mut clear = match request.scope {
        Scope::Games => true,
        Scope::Everything { blender, clients } => blender.clear() && clients.clear(),
    };
    let mut inventory = BTreeMap::new();
    if request.product.trim().is_empty() {
        return Err(Error::Record);
    }
    for game in &request.games {
        if inventory.insert(&game.id, game).is_some() {
            return Err(Error::Record);
        }
    }
    let mut targets = Vec::new();
    for selection in &request.games {
        // Every binding naming this product must be included. Prefixes of
        // the same install must agree on who else uses each binding.
        for (id, users) in &selection.users {
            match inventory.get(id) {
                Some(other) if other.users != selection.users => return Err(Error::Record),
                None if users.contains(&request.product) => return Err(Error::Record),
                _ => {}
            }
        }
        let operation = Operation::Retire {
            product: request.product.clone(),
        };
        targets.push(match game::plan(store, selection, operation) {
            Ok(review) => {
                clear &= !matches!(review.disposition, Disposition::Blocked);
                Target::Reviewed {
                    review: Box::new(review),
                }
            }
            Err(error) => {
                clear = false;
                Target::Failed {
                    selection: Box::new(selection.clone()),
                    code: error.code(),
                    message: error.to_string(),
                    next_step: game::next_step(&error),
                }
            }
        });
    }
    let mut report = Report {
        product: request.product.clone(),
        scope: request.scope.clone(),
        targets,
        revision: None,
    };
    if clear {
        report.revision = Some(revision(&("removal/1", &report))?);
    }
    Ok(report)
}

pub fn recheck(store: &Deployment, current: &Request, approved: &str) -> Result<Report> {
    let report = review(store, current)?;
    if report.revision.as_deref() != Some(approved) {
        return Err(Error::Stale);
    }
    Ok(report)
}
