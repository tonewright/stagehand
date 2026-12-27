//! Windows product adapter for WuWa. Call under the product inventory lock
//! with a complete installed writer inventory and the authoritative current selection.
//! No untrusted request can supply an executable, qualification or approval.
mod qualification;
use qualification::Publications;
pub use qualification::{
    Evidence, FirstEnrollment, Inventory, Output, Proof, Qualification, Role, Verdict,
};
mod storage;
use super::{
    handoff::{
        Back, Claim, Error, Helper, Phase, Proxy, Request, Result, Review, Transfer, Writer,
        Writers,
    },
    native::{self, Checkpoint, Outcome},
};
use crate::{
    backline::{self, Deployment, Game, Progress, Snapshot, prelude},
    game::{self, Operation, Owner, Selection},
    revision,
};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};
use storage::{Ledger, Store};

fn idle() -> Result<()> {
    let game = Game::Wuwa.description()?;
    let held = match Snapshot::capture().activity(&game) {
        prelude::Activity::Idle => return Ok(()),
        prelude::Activity::Running => backline::Activity::Running,
        _ => backline::Activity::Unknown,
    };
    Err(backline::Error::Held(held).into())
}

struct Program {
    path: PathBuf,
    _pins: Vec<File>,
}

impl Helper for Program {
    fn exchange(&self, input: &[u8]) -> io::Result<(i32, Vec<u8>)> {
        let mut child = Command::new(&self.path)
            .current_dir(
                self.path
                    .parent()
                    .ok_or_else(|| io::Error::other("invalid helper"))?,
            )
            .env_remove("OVERTONE_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut bytes = vec![];
        let mut exchange = || -> io::Result<()> {
            child.stdin.take().unwrap().write_all(input)?;
            child
                .stdout
                .take()
                .unwrap()
                .take((1 << 20) + 1)
                .read_to_end(&mut bytes)?;
            Ok(())
        };
        if let Err(e) = exchange() {
            let _ = child.wait();
            return Err(e);
        }
        let exit = child
            .wait()?
            .code()
            .ok_or_else(|| io::Error::other("handoff stopped"))?;
        Ok((exit, bytes))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Overtone(Box<Review>),
    Claim(Box<Claim>),
    Native {
        review: serde_json::Value,
        checkpoint: Box<Checkpoint>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    nonce: String,
    selection: Selection,
    inventory: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    qualification: Option<Qualification>,
    change: Change,
}

/// Present the full serialized proposal. Its digest must be approved separately.
#[derive(Serialize)]
pub struct Proposal(Data);

impl Proposal {
    pub fn revision(&self) -> Result<String> {
        Ok(revision(&self.0)?)
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Approved,
    Started,
    Cancelled,
    Completed,
    Unchanged,
    Undone,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    revision: String,
    state: State,
    proposal: Data,
}

impl Record {
    pub fn revision(&self) -> &str {
        &self.revision
    }
    pub fn state(&self) -> State {
        self.state
    }
}

/// Exclusive per-user session. Reopen with fresh inventory and selection
/// after restart. Backline and Overtone retain their own independent locks.
pub struct Executor {
    store: Deployment,
    helper: Program,
    approvals: Store,
    publications: Publications,
    current: Selection,
    pending: Selection,
    inventory: String,
    sources: Inventory,
    refresh: Option<Box<dyn Fn() -> Result<Inventory> + Send + Sync>>,
    qualification: Qualification,
    writers: Writers,
}

impl Executor {
    /// For hosts with dynamic worktrees and processes. Collect paths only,
    /// including the selected helper. Stagehand already holds publication
    /// locks during rechecks. The host still controls concurrent launches.
    pub fn open_observed(
        current: &Selection,
        collect: impl Fn() -> Result<Inventory> + Send + Sync + 'static,
    ) -> Result<Self> {
        let mut executor = Self::open(current, &collect()?)?;
        executor.refresh = Some(Box::new(collect));
        executor.recheck_writers()?;
        Ok(executor)
    }

    pub fn open(current: &Selection, builds: &Inventory) -> Result<Self> {
        if current.target.game != Game::Wuwa
            || current.target.environment != backline::Environment::Windows
            || current.target.placement != backline::Placement::GameLocal
            || !current.target.root.is_absolute()
            || !current.target.library.is_absolute()
        {
            return Err(Error::Stale);
        }
        idle()?;
        builds.verify()?;
        let publications = Publications::acquire(current)?;
        let approvals = Store::open(current)?;
        let (helper, writers, qualification) = builds.pin(Some(&publications))?;
        let store = Deployment::open_user()?;
        Ok(Self {
            inventory: revision(&("wuwa/execute/3", builds, &qualification, &approvals.root))?,
            publications,
            sources: builds.clone(),
            refresh: None,
            qualification,
            store,
            approvals,
            current: current.clone(),
            pending: Selection {
                owner: Owner::PendingTransfer,
                ..current.clone()
            },
            writers,
            helper,
        })
    }

    fn tx(&self) -> Transfer<'_> {
        Transfer {
            store: &self.store,
            selection: &self.pending,
            writers: &self.writers,
            helper: &self.helper,
        }
    }

    /// The latest approval and full review survive process restarts.
    pub fn latest(&self) -> Result<Option<Record>> {
        Ok(self.approvals.load()?.latest)
    }

    fn propose(&self, change: Change) -> Result<Proposal> {
        self.recheck_writers()?;
        self.approvals.load()?.available()?;
        let mut nonce = [0; 16];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| Error::Stale)?;
        Ok(Proposal(Data {
            nonce: hex::encode(nonce),
            selection: self.current.clone(),
            inventory: self.inventory.clone(),
            qualification: Some(self.qualification.clone()),
            change,
        }))
    }

    fn owner(&self, review: Review) -> Result<Proposal> {
        if self.current.owner != Owner::PendingTransfer
            || !review.plan.ready
            || !review.plan.recoverable
        {
            return Err(Error::Stale);
        }
        self.propose(Change::Overtone(Box::new(review)))
    }

    /// Always preserve a compiler whose origin cannot be proved.
    pub fn release(&self, proxy: &Proxy) -> Result<Proposal> {
        idle()?;
        self.recheck_writers()?;
        let tx = self.tx();
        let mut review = tx.release(proxy, vec![])?;
        if review.inspection.compiler == "unproven"
            && matches!(review.plan.request, Request::Restore { .. })
        {
            review = tx.release(proxy, vec!["dxcompiler.dll".into()])?;
            if !review
                .plan
                .steps
                .iter()
                .any(|s| s.name == "dxcompiler.dll" && s.action == "leave")
            {
                return Err(Error::Stale);
            }
        }
        self.owner(review)
    }

    pub fn return_saved(&self) -> Result<Proposal> {
        idle()?;
        self.recheck_writers()?;
        self.owner(self.tx().take_back(Back::Saved)?)
    }

    pub fn claim(&self, proxy: &Proxy) -> Result<Proposal> {
        idle()?;
        self.recheck_writers()?;
        if self.current.owner != Owner::PendingTransfer {
            return Err(Error::Stale);
        }
        let saved = self.approvals.load()?;
        let claim = self.tx().claim(saved.release()?, proxy)?;
        self.propose(Change::Claim(Box::new(claim)))
    }

    fn taken(&self) -> Result<()> {
        let s = self.tx().inspect()?.status;
        if s.phase != Phase::Taken || s.writable || self.current.owner != Owner::Backline {
            return Err(Error::Stale);
        }
        Ok(())
    }

    pub fn native(&self, operation: Operation) -> Result<Proposal> {
        idle()?;
        self.recheck_writers()?;
        self.taken()?;
        let review = game::plan(&self.store, &self.current, operation)?;
        self.propose(Change::Native {
            checkpoint: Box::new(native::checkpoint(&review)?),
            review: serde_json::to_value(review)?,
        })
    }

    fn recheck_writers(&self) -> Result<()> {
        if let Some(collect) = &self.refresh
            && collect()? != self.sources
        {
            return Err(Error::Writers);
        }
        if self.sources.recheck(&self.publications)? != self.qualification {
            return Err(Error::Writers);
        }
        Ok(())
    }

    /// Authorize one external Kuro start after an explicitly approved
    /// Standalone migration. Never spawns a process. Hand the returned
    /// session to Backline's observe_with_snapshot before asking for Play.
    /// A missed or failed start requires explicit hold reconciliation.
    pub fn begin_standalone_test(
        &self,
        committed: &str,
        arguments: &[String],
    ) -> Result<backline::Dispatch> {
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
        if native::reconcile(&self.store, &self.current, checkpoint)? != Outcome::Committed {
            return Err(Error::Stale);
        }
        // Check the rollback is plannable *before* reserving. Fresh installs
        // have no saved Proxy. A preview grants no permission to roll back.
        let undo = game::plan(&self.store, &self.current, Operation::RollbackLayout)?;
        native::checkpoint(&undo)?;
        let release = undo.status.release.as_deref().ok_or(Error::Stale)?;
        if let Ok(review) = ledger.release()
            && let Some(next) = &review.standalone
        {
            next.check_start(release, arguments)?;
            let installed = undo
                .inspection
                .slots
                .iter()
                .filter_map(|s| Some((s.name.to_owned(), s.sha256.clone()?)))
                .collect::<super::Files>();
            if installed != next.files {
                return Err(Error::Stale);
            }
        }
        let binding = self.store.target(&self.current.id)?;
        let reservation = self.tx().prepare_current(release, arguments)?;
        if let Err(error) = self.recheck_writers() {
            binding.cancel(&reservation.token)?;
            return Err(error);
        }
        // A lost dispatch reply may already have consumed the token.
        // Never retry or clear that hold automatically.
        Ok(binding.begin_dispatch(&reservation.token)?)
    }

    fn check(&self, data: &Data) -> Result<()> {
        self.recheck_writers()?;
        if self.inventory != data.inventory
            || data.qualification.as_ref() != Some(&self.qualification)
            || revision(&self.current)? != revision(&data.selection)?
        {
            return Err(Error::Stale);
        }
        Ok(())
    }

    /// Consume a reviewed proposal. This never starts a deployment.
    pub fn approve(&mut self, proposal: Proposal, approved: &str) -> Result<()> {
        let mut ledger = self.approvals.load()?;
        ledger.available()?;
        self.check(&proposal.0)?;
        if proposal.revision()? != approved {
            return Err(Error::Stale);
        }
        ledger.latest = Some(Record {
            proposal: proposal.0,
            revision: approved.into(),
            state: State::Approved,
        });
        self.approvals.save(&ledger)
    }

    pub fn cancel(&mut self, approved: &str) -> Result<()> {
        let mut ledger = self.approvals.load()?;
        ledger.require(approved, State::Approved)?;
        ledger.set(State::Cancelled)?;
        self.approvals.save(&ledger)
    }

    /// Dispatch at most once. On error read latest and resolve Started,
    /// never replay it. Proxy is needed only for a release or claim.
    pub fn apply(
        &mut self,
        approved: &str,
        proxy: Option<&Proxy>,
        proceed: impl FnMut(Progress<'_>) -> bool,
    ) -> Result<State> {
        idle()?;
        let mut ledger = self.approvals.load()?;
        let data = ledger.require(approved, State::Approved)?;
        self.check(data)?;
        let tx = self.tx();
        let package = || proxy.ok_or(Error::Stale);
        // Keep a stale proposal cancellable if no dispatch was attempted.
        match &data.change {
            Change::Overtone(review) => {
                let fresh = match &review.plan.request {
                    Request::TakeBack { back: Back::Saved } if proxy.is_none() => {
                        tx.take_back(Back::Saved)?
                    }
                    Request::Restore { leave } => tx.release(package()?, leave.clone())?,
                    Request::Adopt { .. } => tx.release(package()?, vec![])?,
                    _ => return Err(Error::Stale),
                };
                if fresh.revision()? != review.revision()? {
                    return Err(Error::Stale);
                }
            }
            Change::Claim(claim) => {
                if tx.claim(ledger.release()?, package()?)?.revision()? != claim.revision()? {
                    return Err(Error::Stale);
                }
            }
            Change::Native { checkpoint, .. } if proxy.is_none() => {
                self.taken()?;
                checkpoint.recheck(&self.store, &self.current)?;
            }
            _ => return Err(Error::Stale),
        }
        self.recheck_writers()?;
        ledger.set(State::Started)?;
        self.approvals.save(&ledger)?;
        let data = ledger.require(approved, State::Started)?;
        let state = match &data.change {
            Change::Overtone(review) => {
                tx.apply(review, &review.revision()?, proxy)?;
                State::Completed
            }
            Change::Claim(claim) => {
                tx.apply_claim(ledger.release()?, package()?, &claim.revision()?, proceed)?;
                State::Completed
            }
            Change::Native { checkpoint, .. } => {
                match native::apply(&self.store, &self.current, checkpoint, proceed)? {
                    Outcome::Committed => State::Completed,
                    Outcome::Unchanged => State::Unchanged,
                    Outcome::RecoveryRequired => return Err(Error::Stale),
                }
            }
        };
        self.finish(ledger, state)
    }

    fn finish(&self, mut ledger: Ledger, state: State) -> Result<State> {
        ledger.set(state)?;
        self.approvals.save(&ledger)?;
        Ok(state)
    }

    /// Check a lost reply. Only an explicit recovery may finish an in-flight
    /// Overtone operation or undo a matching pending Backline transaction.
    pub fn resolve(&mut self, approved: &str, recover: bool) -> Result<State> {
        idle()?;
        let ledger = self.approvals.load()?;
        let data = ledger.require(approved, State::Started)?;
        self.check(data)?;
        let tx = self.tx();
        let state = match &data.change {
            Change::Overtone(review) => {
                let inspection = tx.inspect()?;
                let status = &inspection.status;
                if revision(&inspection)? == revision(&review.inspection)? {
                    State::Unchanged
                } else if status.revision.as_ref() != Some(&review.plan.revision) {
                    return Err(Error::Stale);
                } else {
                    if matches!(status.phase, Phase::Releasing | Phase::Returning) {
                        if !recover {
                            return Err(crate::backline::Error::RecoveryRequired.into());
                        }
                        tx.recover(review, &review.revision()?)?;
                    } else {
                        tx.confirm(review, status)?;
                    }
                    State::Completed
                }
            }
            Change::Claim(claim) => {
                let id = claim.revision()?;
                if self
                    .store
                    .target(&self.current.id)?
                    .pending_deployment()?
                    .is_some()
                {
                    if !recover {
                        return Err(crate::backline::Error::RecoveryRequired.into());
                    }
                    tx.recover_claim(claim, &id)?;
                    State::Undone
                } else if tx.unchanged(claim)? {
                    State::Unchanged
                } else {
                    tx.reconcile(claim, &id)?;
                    State::Completed
                }
            }
            Change::Native { checkpoint, .. } => {
                match native::reconcile(&self.store, &self.current, checkpoint)? {
                    Outcome::Committed => State::Completed,
                    Outcome::Unchanged => State::Unchanged,
                    Outcome::RecoveryRequired if recover => {
                        native::recover(&self.store, &self.current, checkpoint)?;
                        State::Undone
                    }
                    Outcome::RecoveryRequired => {
                        return Err(crate::backline::Error::RecoveryRequired.into());
                    }
                }
            }
        };
        self.finish(ledger, state)
    }
}
