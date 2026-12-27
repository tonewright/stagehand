//! Consent bounds before Backline has a registration. No settings or slot writes here.
use super::Location;
use crate::{backline::*, digest, game, identity, revision};
use serde::Serialize;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

fn optional(path: &Path, limit: u64) -> Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && m.len() <= limit => (),
        Ok(_) => return Err(Error::Record),
        Err(e) => return Err(e.into()),
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Record);
    }
    Ok(Some(bytes))
}

fn mapped(env: &Environment, path: &Path) -> Result<String> {
    let path = path.canonicalize()?;
    match env {
        Environment::Windows => Ok(path
            .to_str()
            .ok_or(Error::Record)?
            .trim_start_matches(r"\\?\")
            .to_owned()),
        Environment::Proton { prefix, .. } => {
            Ok(prelude::Prefix::open(prefix)?.guest(path)?.to_string())
        }
    }
}

fn roaming(env: &Environment) -> Result<PathBuf> {
    if let Environment::Proton { prefix, guest_user } = env {
        return Ok(prelude::Prefix::open(prefix)?.roaming(guest_user)?);
    }
    if let Some(home) = std::env::var_os("OVERTONE_HOME").filter(|h| !h.is_empty()) {
        return Ok(PathBuf::from(home).join("Roaming"));
    }
    #[cfg(windows)]
    return Ok(prelude::roaming()?);
    #[cfg(not(windows))]
    Err(Error::Setup("select a Proton prefix and guest user"))
}

/// Read only the two displayable preferences. Never return the document or unrelated keys.
#[derive(Serialize, Default, PartialEq)]
pub(super) struct Paths {
    pub before_install: Option<String>,
    pub before_library: Option<String>,
    pub install: String,
    pub library: String,
    pub reset_organize: bool,
    evidence: String,
}

impl Paths {
    pub fn read(location: &Location, library: Option<&Path>) -> Result<(Self, PathBuf)> {
        let base = roaming(&location.environment)?.canonicalize()?;
        let dir = base.join("Overtone");
        match dir.symlink_metadata() {
            Ok(meta) if !meta.is_dir() || dir.canonicalize()? != dir => return Err(Error::Record),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => (),
        }
        let bytes = optional(&dir.join("settings.ini"), 1024 * 1024)?;
        let mut paths = Self {
            evidence: revision(&(identity(&base)?, bytes.as_deref().map(digest)))?,
            install: mapped(&location.environment, &location.root)?,
            ..Default::default()
        };
        let section = format!(
            "[Game.{}]",
            serde_json::to_value(location.game)
                .map_err(|_| Error::Record)?
                .as_str()
                .ok_or(Error::Record)?
        );
        let mut inside = false;
        for line in std::str::from_utf8(bytes.as_deref().unwrap_or_default())
            .map_err(|_| Error::Record)?
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
        {
            if line.starts_with('[') {
                inside = line.eq_ignore_ascii_case(&section);
                continue;
            }
            if inside && let Some((key, value)) = line.split_once('=') {
                let field = match key.trim().to_ascii_lowercase().as_str() {
                    "install" => &mut paths.before_install,
                    "library" => &mut paths.before_library,
                    "organize" => {
                        paths.reset_organize = true;
                        continue;
                    }
                    _ => continue,
                };
                if field.replace(value.trim().to_owned()).is_some() {
                    return Err(Error::Setup("ambiguous profile paths"));
                }
            }
        }
        let folder = if let Some(path) = library {
            path.to_owned()
        } else {
            let value = paths
                .before_library
                .as_deref()
                .filter(|v| !v.is_empty())
                .ok_or(Error::Setup("select an existing mod library"))?;
            match &location.environment {
                Environment::Windows => PathBuf::from(value),
                Environment::Proton { prefix, .. } => {
                    prelude::Prefix::open(prefix)?.host(&prelude::GuestPath::parse(value)?)?
                }
            }
        };
        paths.library = mapped(&location.environment, &folder)?;
        if library.is_none()
            && (paths.before_install.as_ref() != Some(&paths.install)
                || paths.before_library.as_ref() != Some(&paths.library))
        {
            return Err(Error::Setup(
                "confirm the library explicitly to change paths",
            ));
        }
        paths.reset_organize &= paths.before_library.as_ref() != Some(&paths.library);
        Ok((paths, folder))
    }

    pub fn matches(&self, view: &View) -> bool {
        self.install == view.root && self.library == view.library
    }
}

#[derive(Serialize, PartialEq)]
pub(super) struct File {
    name: String,
    before: Option<String>,
    after: String,
    action: Action,
}

pub(super) fn binaries(location: &Location) -> Result<PathBuf> {
    let files = location.game.description()?.at(&location.root)?;
    let client = files.executable(prelude::Entry::Client);
    Ok(client.parent().ok_or(Error::Record)?.to_owned())
}

pub(super) fn occupied(bin: &Path) -> Result<bool> {
    for file in ["d3d12.dll", "dxgi.dll", "version.dll"] {
        match bin.join(file).symlink_metadata() {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}

/// Limit approval to signed destinations. Once registered, require Backline
/// to independently agree on every action and reject any other mutation.
pub(super) fn bounds(bin: &Path, release: &Release) -> Result<Vec<File>> {
    release
        .artifacts()
        .iter()
        .map(|file| {
            let name = file.destination.clone();
            let before = optional(&bin.join(&name), 512 * 1024 * 1024)?
                .as_deref()
                .map(digest);
            let action = match before.as_deref() {
                None => Action::Create,
                Some(hash)
                    if hash == file.sha256
                        && matches!(name.as_str(), "overtone.settings.json" | "dxcompiler.dll") =>
                {
                    Action::Borrow
                }
                Some(_) if name == "dxcompiler.dll" => Action::Preserve,
                _ => Action::Block,
            };
            Ok(File {
                name,
                before,
                after: file.sha256.clone(),
                action,
            })
        })
        .collect()
}

pub(super) fn blocked(files: &[File]) -> bool {
    files.iter().any(|f| f.action == Action::Block)
}

pub(super) fn verify(files: &[File], review: &game::Review) -> Result<()> {
    let plan = review.deployment.as_ref().ok_or(Error::Blocked)?;
    let inventory = plan.local.as_ref().ok_or(Error::Blocked)?;
    if plan.steps.len() != files.len()
        || !files.iter().all(|f| {
            inventory.before.files.get(f.name.as_str()) == f.before.as_ref()
                && inventory.after.files.get(f.name.as_str()) == Some(&f.after)
                && plan
                    .steps
                    .iter()
                    .any(|s| s.name == f.name && s.action == f.action)
        })
    {
        return Err(Error::Stale);
    }
    Ok(())
}
