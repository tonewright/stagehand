//! Local custody-v1 evidence. No request can add an accepted build.
//! See docs/QUALIFICATION.md for the source, tests and scope of each pin.
use super::{Error, Program, Result, Writer, Writers};
use crate::revision;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const SOURCE: &str = "22a3abe75dcc1cb79d57202651851e3500ce0b7e";
const HANDOFF: &str = "bcd5bd0e293e4136d481c93e5241c79acdc18fbbccaa69ce370664cce2298f84";
const CLI: &str = "72692cd32b542aac135898c6c536736cfd14b1c19d86edb636af968b7fca1085";
const HELPER: &str = "overtone-handoff.exe";
const REPARSE_POINT: u32 = 0x400;

/// Additional product directories and required executables come from the
/// coordinating product's locked installation inventory. No caller-supplied
/// digests. Check the per-user shared bin even when the caller omits it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub helper: PathBuf,
    pub directories: BTreeSet<PathBuf>,
    pub required: BTreeSet<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Qualification {
    pub source: String,
    pub directories: BTreeSet<PathBuf>,
    pub helper: Evidence,
    pub candidates: Vec<Evidence>,
    pub eligible: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub path: PathBuf,
    pub role: Role,
    pub sha256: Option<String>,
    pub verdict: Verdict,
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
        "overtone.exe" | "overtone-elevated.exe" | "overtone-sound.exe" => Role::Overtone,
        "timbre.exe" | "timbre-uninstall.exe" | "timbre-simulate.exe" => Role::Timbre,
        "overtone-mcp.exe" | "timbre-mcp.exe" => Role::Companion,
        _ => Role::Unknown,
    }
}

fn read(path: &Path) -> io::Result<(File, String)> {
    let info = path.symlink_metadata()?;
    if !info.is_file() || info.file_attributes() & REPARSE_POINT != 0 {
        return Err(io::Error::other("expected regular executable"));
    }
    // FILE_SHARE_READ denies replacement until the owner finishes.
    let mut file = File::options().read(true).share_mode(1).open(path)?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok((file, hex::encode(hash.finish())))
}

fn observe(path: PathBuf, expected: Role, pins: &mut Vec<File>) -> Result<Evidence> {
    if !path.is_absolute() {
        return Err(Error::Writers);
    }
    let mut evidence = Evidence {
        path,
        role: expected,
        sha256: None,
        verdict: Verdict::Unrecognized,
    };
    match read(&evidence.path) {
        Ok((file, digest)) => {
            if matches!(
                (expected, name(&evidence.path).as_str(), digest.as_str()),
                (Role::Helper, HELPER, HANDOFF) | (Role::Overtone, "overtone.exe", CLI)
            ) {
                evidence.verdict = Verdict::Qualified;
                pins.push(file);
            }
            evidence.sha256 = Some(digest);
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => evidence.verdict = Verdict::Missing,
        Err(_) => evidence.verdict = Verdict::Unreadable,
    }
    Ok(evidence)
}

impl Inventory {
    /// Diagnostic only. Neither executes the files nor opens a product store.
    pub fn inspect(&self) -> Result<Qualification> {
        Ok(self.scan()?.0)
    }

    pub fn verify(&self) -> Result<()> {
        self.pin().map(drop)
    }

    fn scan(&self) -> Result<(Qualification, Vec<File>)> {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or(Error::Writers)?;
        let mut directories = self.directories.clone();
        let bin = local.join("Overtone/bin");
        directories.extend([
            bin.clone(),
            local.join("Timbre"),
            local.join("Programs/Timbre"),
            local.join("Programs/Overtone"),
        ]);
        let mut paths = self.required.clone();
        // Also check for a writer appearing beside a registered executable.
        // The helper may be outside the product's installation altogether.
        for path in &self.required {
            if let Some(parent) = path.parent()
                && parent.try_exists()?
            {
                directories.insert(parent.to_owned());
            }
        }
        for dir in &directories {
            if !dir.is_absolute() {
                return Err(Error::Writers);
            }
            match dir.symlink_metadata() {
                Err(e)
                    if e.kind() == io::ErrorKind::NotFound && !self.directories.contains(dir) =>
                {
                    continue;
                }
                Ok(info) if info.is_dir() && info.file_attributes() & REPARSE_POINT == 0 => (),
                _ => return Err(Error::Writers),
            }
            for entry in dir.read_dir()? {
                let path = entry?.path();
                let file = name(&path);
                if file.is_empty() {
                    return Err(Error::Writers);
                }
                if path != self.helper
                    && (role(&path) != Role::Unknown
                        || (file.ends_with(".exe")
                            && (dir == &bin
                                || file.starts_with("overtone")
                                || file.starts_with("timbre"))))
                {
                    paths.insert(path);
                }
            }
        }
        let mut pins = Vec::new();
        let helper = observe(self.helper.clone(), Role::Helper, &mut pins)?;
        let candidates = paths
            .into_iter()
            .map(|path| {
                let kind = role(&path);
                observe(path, kind, &mut pins)
            })
            .collect::<Result<Vec<_>>>()?;
        let eligible = helper.verdict == Verdict::Qualified
            && candidates.iter().all(|e| e.verdict == Verdict::Qualified);
        Ok((
            Qualification {
                source: SOURCE.into(),
                directories,
                helper,
                candidates,
                eligible,
            },
            pins,
        ))
    }

    pub(super) fn pin(&self) -> Result<(Program, Writers, Qualification)> {
        let path = self.helper.canonicalize()?;
        let (report, pins) = self.scan()?;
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
            // The only reviewed writer today is the local Overtone CLI.
            if role != Role::Overtone {
                return Err(Error::Writers);
            }
            let observed = builds
                .iter()
                .map(|e| (&e.path, e.sha256.as_deref()))
                .collect::<Vec<_>>();
            let qualified = builds
                .iter()
                .map(|e| (&e.path, Some(CLI)))
                .collect::<Vec<_>>();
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
