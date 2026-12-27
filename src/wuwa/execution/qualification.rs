//! Custody v1. Only protected enrollments and an authenticated catalog
//! can establish provenance. See docs/QUALIFICATION.md.
mod dev;
mod enrollment;
pub use enrollment::FirstEnrollment;
mod trust;
use super::{Error, Program, Result, Writer, Writers};
use crate::revision;
use cap_fs_ext::MetadataExt as _;
use serde::{Deserialize, Serialize};
use stagehand_index::{Artifact, Contracts, Product, Stamp};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use trust::Trust;

const HELPER: &str = "overtone-handoff.exe";
const REPARSE_POINT: u32 = 0x400;

/// Additional product directories and required executables come from the
/// coordinating product's locked installation inventory. No caller-supplied
/// digests. Check the per-user shared bin even when the caller omits it.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub helper: PathBuf,
    pub directories: BTreeSet<PathBuf>,
    pub required: BTreeSet<PathBuf>,
    /// Cargo targets, including not-yet-built worktrees. Rescan at every boundary.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub development: BTreeSet<PathBuf>,
    /// Snapshot from the coordinator under its inventory lock.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub running: BTreeSet<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Qualification {
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_revision: Option<u64>,
    pub directories: BTreeSet<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<(PathBuf, Option<[u64; 2]>)>,
    pub helper: Evidence,
    pub candidates: Vec<Evidence>,
    pub eligible: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical: Option<(PathBuf, [u64; 2])>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Output>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub running: bool,
    pub role: Role,
    pub sha256: Option<String>,
    pub verdict: Verdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<Proof>,
}

/// Origin is a diagnostic hint only. Even a test-looking name can be a writer.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    Cargo,
    Example,
    Cache,
    Ready,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Helper,
    Overtone,
    Timbre,
    Companion,
    Unknown,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Qualified,
    Missing,
    Unreadable,
    Unrecognized,
    ActiveWriter,
    Replacement,
}

fn name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn role(path: &Path) -> Role {
    match name(path).as_str() {
        HELPER => Role::Helper,
        "overtone.exe" | "overtone-elevated.exe" | "overtone-sound.exe" | "spike_d3d12.exe" => {
            Role::Overtone
        }
        "timbre.exe" => Role::Timbre,
        "overtone-mcp.exe" | "timbre-mcp.exe" => Role::Companion,
        _ => Role::Unknown,
    }
}

// Cargo's unpromoted artifacts can use rustc's underscore spelling.
// Classify them for review only. observe still requires the exact product name.
fn candidate_role(path: &Path) -> Role {
    match name(path).as_str() {
        "overtone_handoff.exe" => Role::Helper,
        "overtone_elevated.exe" | "overtone_sound.exe" => Role::Overtone,
        "overtone_mcp.exe" | "timbre_mcp.exe" => Role::Companion,
        _ => role(path),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Proof {
    Dev {
        publication: Box<dev::Publication>,
        receipt: String,
        signer: String,
    },
    Release {
        index: Stamp,
        product: Product,
        version: String,
        commit: String,
        contracts: Contracts,
        file: Box<Artifact>,
    },
}

impl Proof {
    fn expected(&self) -> String {
        match self {
            Self::Dev { publication, .. } => publication.sha256.clone(),
            Self::Release { file, .. } => file.sha256.to_ascii_lowercase(),
        }
    }
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, bytes))
}

fn local() -> Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or(Error::Writers)
}

fn directory(path: &Path, required: bool) -> Result<bool> {
    if !path.is_absolute() {
        return Err(Error::Writers);
    }
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound && !required => Ok(false),
        Ok(info) if info.is_dir() && info.file_attributes() & REPARSE_POINT == 0 => Ok(true),
        _ => Err(Error::Writers),
    }
}

fn pinned(path: &Path) -> io::Result<File> {
    // FILE_SHARE_READ denies replacement until the owner finishes.
    open_image(path, 1)
}

fn open_image(path: &Path, sharing: u32) -> io::Result<File> {
    let f = File::options()
        .read(true)
        .share_mode(sharing)
        .custom_flags(0x00200000)
        .open(path)?;
    let info = f.metadata()?;
    if !info.is_file() || info.file_attributes() & REPARSE_POINT != 0 {
        return Err(io::Error::other("expected regular file"));
    }
    Ok(f)
}

fn limited(path: &Path, limit: u64) -> io::Result<(File, Vec<u8>)> {
    let mut f = pinned(path)?;
    let mut bytes = Vec::new();
    (&mut f).take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("oversized evidence"));
    }
    Ok((f, bytes))
}

pub(super) fn read(path: &Path, diagnostic_only: bool) -> io::Result<(File, u64, String)> {
    // Let Cargo replace untrusted build outputs during a diagnostic. These
    // observations can only block, never establish a writer identity.
    let mut file = if diagnostic_only {
        open_image(path, 7)?
    } else {
        pinned(path)?
    };
    let size = file.metadata()?.len();
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok((file, size, hex::encode(hash.finish())))
}

fn observe(
    path: PathBuf,
    expected: Role,
    pins: &mut Vec<File>,
    trust: &mut Trust,
    inventory: &Inventory,
) -> Result<Evidence> {
    if !path.is_absolute() {
        return Err(Error::Writers);
    }
    let running = inventory.running.contains(&path);
    let output = inventory.development.iter().find_map(|root| {
        let rel = path.strip_prefix(root).ok()?;
        Some(if rel.starts_with("ready") {
            Output::Ready
        } else if rel.iter().any(|part| part == "deps" || part == "build") {
            Output::Cache
        } else if rel.iter().any(|part| part == "examples") {
            Output::Example
        } else {
            Output::Cargo
        })
    });
    let mut e = Evidence {
        path,
        physical: None,
        output,
        running,
        role: expected,
        sha256: None,
        verdict: Verdict::Unrecognized,
        proof: None,
    };
    let diagnostic_only = output.is_some() && (expected == Role::Unknown || trust.revision == 0);
    match read(&e.path, diagnostic_only) {
        Ok((file, size, digest)) => {
            let info = cap_std::fs::Metadata::from_file(&file)?;
            e.physical = Some((e.path.canonicalize()?, [info.dev(), info.ino()]));
            if !diagnostic_only
                && role(&e.path) == expected
                && expected != Role::Unknown
                && let Some(proof) = trust.qualify(&e.path, size, &digest, pins)
            {
                e.verdict = Verdict::Qualified;
                e.proof = Some(proof);
                pins.push(file);
            }
            e.sha256 = Some(digest);
            if name(&e.path).contains(".exe.") {
                e.verdict = Verdict::Replacement;
            } else if running && expected != Role::Companion {
                e.verdict = Verdict::ActiveWriter;
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => e.verdict = Verdict::Missing,
        Err(_) => e.verdict = Verdict::Unreadable,
    }
    Ok(e)
}

// Cargo leaves runnable copies beside harnesses, even after retiring a
// profile. Never follow a junction out of the selected target tree.
fn development_files(root: &Path, paths: &mut BTreeSet<PathBuf>) -> Result<()> {
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        directory(&dir, true)?;
        for item in dir.read_dir()? {
            let item = item?;
            let path = item.path();
            let info = item.metadata()?;
            if info.file_attributes() & REPARSE_POINT != 0 {
                return Err(Error::Writers);
            }
            if info.is_dir() {
                pending.push(path);
            } else {
                let file = name(&path);
                if file.is_empty() {
                    return Err(Error::Writers);
                }
                if file.ends_with(".exe") || file.contains(".exe.") {
                    paths.insert(path);
                }
            }
        }
    }
    Ok(())
}

/// Exclusive create matches the builder. Delete-on-close also releases
/// our locks after an interrupted process. Never remove an existing lock.
pub(super) struct Publications {
    digest: String,
    locks: Vec<File>,
}
impl Drop for Publications {
    fn drop(&mut self) {
        while self.locks.pop().is_some() {}
    }
}
impl Publications {
    pub fn acquire(selection: &super::Selection) -> Result<Self> {
        let trust = Trust::load(&local()?)?;
        Self::lock(&trust, &[&selection.target.root, &selection.target.library])
    }

    fn lock(trust: &Trust, excluded: &[&Path]) -> Result<Self> {
        let mut guards = Self {
            digest: trust.digest.clone(),
            locks: vec![],
        };
        for dev in &trust.developers {
            let home = dev.home.canonicalize()?;
            for dir in excluded {
                let target = dir.canonicalize()?;
                if target.starts_with(&home) || home.starts_with(target) {
                    return Err(Error::Stale);
                }
            }
            guards.locks.push(
                File::options()
                    .write(true)
                    .create_new(true)
                    .share_mode(0)
                    .custom_flags(0x04000000)
                    .open(home.join("inventory.lock"))?,
            );
        }
        Ok(guards)
    }
}

impl Inventory {
    /// Diagnostic only. Neither executes the files nor opens a product store.
    pub fn inspect(&self) -> Result<Qualification> {
        Ok(self.scan(None)?.0)
    }

    pub fn verify(&self) -> Result<()> {
        self.pin(None).map(drop)
    }

    pub(super) fn recheck(&self, held: &Publications) -> Result<Qualification> {
        Ok(self.scan(Some(held))?.0)
    }

    fn scan(&self, held: Option<&Publications>) -> Result<(Qualification, Vec<File>)> {
        let local = local()?;
        self.scan_with(held, Trust::load(&local)?, local)
    }

    fn scan_with(
        &self,
        held: Option<&Publications>,
        mut trust: Trust,
        local: PathBuf,
    ) -> Result<(Qualification, Vec<File>)> {
        if held.is_some_and(|h| h.digest != trust.digest) {
            return Err(Error::Writers);
        }
        let mut directories = self.directories.clone();
        let roaming = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or(Error::Writers)?;
        directories.extend([
            local.join("Overtone").join("bin"),
            roaming.join("Overtone").join("payload"),
            local.join("Timbre"),
            local.join("Programs").join("Timbre"),
            local.join("Programs").join("Overtone"),
        ]);
        let mut paths = self.required.clone();
        paths.extend(self.running.iter().cloned());
        let mut targets = Vec::new();
        for root in &self.development {
            let id = if directory(root, false)? {
                let id = crate::identity(root)?;
                development_files(root, &mut paths)?;
                if crate::identity(root)? != id {
                    return Err(Error::Writers);
                }
                Some(id)
            } else {
                None
            };
            targets.push((root.clone(), id));
        }
        for dev in &trust.developers {
            if held.is_none() && dev.home.join("inventory.lock").try_exists()? {
                return Err(Error::Writers);
            }
            dev.discover(&mut directories, &mut paths)?;
        }
        for path in self
            .required
            .iter()
            .chain(&self.running)
            .chain([&self.helper])
        {
            if !path.is_absolute() {
                return Err(Error::Writers);
            }
            if let Some(parent) = path.parent()
                && parent.try_exists()?
            {
                directories.insert(parent.to_owned());
            }
        }
        // Cargo examples can deploy even if no main binary is present.
        for dir in directories.clone() {
            if directory(&dir, self.directories.contains(&dir))?
                && directory(&dir.join("examples"), false)?
            {
                directories.insert(dir.join("examples"));
            }
        }
        for dir in &directories {
            if !directory(dir, self.directories.contains(dir))? {
                continue;
            }
            for entry in dir.read_dir()? {
                let path = entry?.path();
                let file = name(&path);
                if file.is_empty() {
                    return Err(Error::Writers);
                }
                // Overtone's updater may keep a running old image beside
                // its replacement. A pending swap needs an inventory review.
                if path != self.helper && (file.ends_with(".exe") || file.contains(".exe.")) {
                    paths.insert(path);
                }
            }
        }
        paths.remove(&self.helper);
        let mut pins = Vec::new();
        let helper = observe(
            self.helper.clone(),
            Role::Helper,
            &mut pins,
            &mut trust,
            self,
        )?;
        let candidates = paths
            .into_iter()
            .map(|path| {
                let kind = candidate_role(&path);
                observe(path, kind, &mut pins, &mut trust, self)
            })
            .collect::<Result<Vec<_>>>()?;
        let eligible = helper.verdict == Verdict::Qualified
            && candidates.iter().all(|e| e.verdict == Verdict::Qualified);
        Ok((
            Qualification {
                source: trust.digest,
                policy_revision: Some(trust.revision),
                directories,
                targets,
                helper,
                candidates,
                eligible,
            },
            pins,
        ))
    }

    pub(super) fn pin(
        &self,
        held: Option<&Publications>,
    ) -> Result<(Program, Writers, Qualification)> {
        let path = self.helper.canonicalize()?;
        let (report, pins) = self.scan(held)?;
        if !report.eligible || self.helper.canonicalize()? != path {
            return Err(Error::Writers);
        }
        let writer = |role| -> Result<Writer> {
            let builds = report
                .candidates
                .iter()
                .filter(|e| e.role == role)
                .collect::<Vec<_>>();
            if builds.is_empty() {
                return Ok(Writer::Absent);
            }
            let observed = builds
                .iter()
                .map(|e| (&e.path, &e.sha256))
                .collect::<Vec<_>>();
            let qualified = builds
                .iter()
                .map(|e| Ok((&e.path, e.proof.as_ref().ok_or(Error::Writers)?.expected())))
                .collect::<Result<Vec<_>>>()?;
            Ok(Writer::Installed {
                observed: revision(&observed)?,
                qualified: revision(&qualified)?,
            })
        };
        let writers = Writers {
            overtone: writer(Role::Overtone)?,
            timbre: writer(Role::Timbre)?,
        };
        Ok((Program { path, _pins: pins }, writers, report))
    }
}
