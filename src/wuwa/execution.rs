//! Windows product adapter for WuWa. Call under the product inventory lock
//! with trusted installed-build pins and the authoritative current selection.
//! No untrusted request can supply an executable, qualification or approval.
mod storage;
use super::{
    handoff::{
        Back, Claim, Error, Helper, Phase, Proxy, Request, Result, Review, Transfer, Writer,
        Writers,
    },
    native::{self, Checkpoint, Outcome},
    valid,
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
    os::windows::fs::OpenOptionsExt,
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

/// An absolute executable path and its independently qualified SHA-256.
#[derive(Serialize)]
pub struct Build {
    pub path: PathBuf,
    pub sha256: String,
}

impl Build {
    fn pin(&self) -> Result<(File, String)> {
        if !self.path.is_absolute()
            || !valid(&self.sha256)
            || !self.path.symlink_metadata()?.is_file()
        {
            return Err(Error::Writers);
        }
        // FILE_SHARE_READ only. Keep the handle until the session ends.
        let mut file = File::options().read(true).share_mode(1).open(&self.path)?;
        let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buf = [0; 65536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        let observed = hex::encode(hash.finish());
        if observed != self.sha256 {
            return Err(Error::Writers);
        }
        Ok((file, observed))
    }
}

/// A complete locked inventory. Empty lists mean confirmed absence.
/// An unknown inventory cannot be used to open a session.
#[derive(Serialize)]
pub struct Inventory {
    pub helper: Build,
    pub overtone: Vec<Build>,
    pub timbre: Vec<Build>,
}

impl Inventory {
    /// Hash the supplied builds without starting a process, opening a store
    /// or consulting a game. Execution always pins them again.
    pub fn verify(&self) -> Result<()> {
        self.pin().map(drop)
    }

    fn pin(&self) -> Result<(Program, Writers)> {
        let path = self.helper.path.canonicalize()?;
        let mut pins = vec![self.helper.pin()?.0];
        if path != self.helper.path.canonicalize()? {
            return Err(Error::Writers);
        }
        let mut qualify = |list: &[Build]| -> Result<Writer> {
            if list.is_empty() {
                return Ok(Writer::Absent);
            }
            let mut observed = vec![];
            for build in list {
                let (file, sha256) = build.pin()?;
                pins.push(file);
                observed.push(Build {
                    path: build.path.clone(),
                    sha256,
                });
            }
            // All members matched their qualified digests under open handles.
            Ok(Writer::Installed {
                observed: revision(&observed)?,
                qualified: revision(&list)?,
            })
        };
        let writers = Writers {
            overtone: qualify(&self.overtone)?,
            timbre: qualify(&self.timbre)?,
        };
        Ok((Program { path, _pins: pins }, writers))
    }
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
    approvals: Store,
    current: Selection,
    pending: Selection,
    inventory: String,
    writers: Writers,
    helper: Program,
}

impl Executor {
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
        let (helper, writers) = builds.pin()?;
        let approvals = Store::open(current)?;
        let store = Deployment::open_user()?;
        Ok(Self {
            inventory: revision(&("wuwa/execute/1", builds, &approvals.root))?,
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
        self.approvals.load()?.available()?;
        let mut nonce = [0; 16];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| Error::Stale)?;
        Ok(Proposal(Data {
            nonce: hex::encode(nonce),
            selection: self.current.clone(),
            inventory: self.inventory.clone(),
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
        self.owner(self.tx().take_back(Back::Saved)?)
    }

    pub fn claim(&self, proxy: &Proxy) -> Result<Proposal> {
        idle()?;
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
        self.taken()?;
        let review = game::plan(&self.store, &self.current, operation)?;
        self.propose(Change::Native {
            checkpoint: Box::new(native::checkpoint(&review)?),
            review: serde_json::to_value(review)?,
        })
    }

    fn check(&self, data: &Data) -> Result<()> {
        if self.inventory != data.inventory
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
