//! Windows package identity and setup handoff. No process is started here.
use super::*;
use crate::backline;
use transaction::{build, live};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppImage {
    /// Absolute installed executable, supplied by a trusted platform adapter.
    pub executable: PathBuf,
    pub build: Build,
}

impl AppImage {
    /// The signed installed image and the platform proof must agree. Each
    /// release has exactly one Windows setup, checked separately by the bin.
    pub(super) fn verify_writer(&self, index: &Catalog) -> Result<()> {
        let name = self.executable.file_name().and_then(|s| s.to_str());
        if name != Some("timbre.exe") {
            return Err(Error::Untrusted);
        }
        let (row, _) = index.windows_writer(
            "timbre.exe",
            self.build.size,
            &self.build.sha256,
            &Contracts::new(),
        )?;
        if row.version != self.build.version {
            return Err(Error::Untrusted);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum AppOperation {
    Adopt,
    Fresh,
    Update,
    Rollback,
    RemoveApp,
}

#[derive(Debug, Serialize)]
pub struct SetupReview {
    pub operation: AppOperation,
    pub filename: Option<String>,
    /// Windows raw command tail, only for an ordinary NSIS update.
    pub raw_arguments: Option<String>,
}

/// The adapter implements platform execution and must independently confirm
/// settlement. App-only removal must never invoke legacy product cleanup.
pub enum AppTask<'a> {
    Setup {
        review: &'a SetupReview,
        package: &'a Build,
        file: &'a Path,
        cwd: &'a Path,
        expected: &'a AppImage,
    },
    RemoveApp(&'a AppImage),
}

fn installer<'a>(index: &'a Catalog, version: &str) -> Result<&'a release::Artifact> {
    let file = live(index, Product::Timbre, version)?
        .installer(MACHINE)
        .ok_or(release::Error::Incompatible)?;
    // A Windows basename even when the policy is exercised on Linux.
    let name = &file.name;
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if !name.to_ascii_lowercase().ends_with(".exe")
        || name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        || matches!(stem.as_str(), "" | "CON" | "NUL" | "PRN" | "AUX")
        || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem[3..].chars().count() == 1
            && stem[3..].chars().all(char::is_numeric)
    {
        return Err(Error::Conflict);
    }
    Ok(file)
}

pub(super) fn check_image(actual: Option<&AppImage>, destination: Option<&AppImage>) -> Result<()> {
    if let Some(app) = actual {
        if !app.executable.is_absolute() {
            return Err(Error::Conflict);
        }
        app.build
            .check(&read(&app.executable, MAX_ARTIFACT_BYTES)?)?;
    } else if let Some(expected) = destination
        && regular(&expected.executable)?
    {
        return Err(Error::Conflict);
    }
    Ok(())
}

impl Bin {
    /// Cache the observed app's exact installer from the signed catalog, even when the
    /// newest eligible version differs. This does not enroll or run the app.
    pub fn stage_adoption(
        &self,
        request: &Request,
        store: Option<&backline::Deployment>,
        bytes: &[u8],
        host: &mut impl Platform,
    ) -> Result<Build> {
        let _writer = self.writer.try_lock().map_err(|_| Error::Busy)?;
        if let Some(store) = store {
            self.observe_locked(store, &request.floors)?;
        }
        let state = self.idle()?;
        if state
            .suite
            .as_ref()
            .is_some_and(|s| s.current.timbre.is_some())
        {
            return Err(Error::Conflict);
        }
        let app = host.inspect()?.timbre.ok_or(Error::Stale)?;
        check_image(Some(&app), None)?;
        let index = self.catalog(&state, &request.floors)?;
        app.verify_writer(&index)?;
        let file = installer(&index, &app.build.version)?;
        let package = build(&app.build.version, file);
        if host.qualify_timbre(AppOperation::Adopt, &package)? != app {
            return Err(Error::Untrusted);
        }
        self.cache_installer(Product::Timbre, file, Some(bytes), |p, path| {
            host.trusted(p, path)
        })?;
        Ok(package)
    }

    pub(super) fn review_setup(
        &self,
        action: &SetAction,
        before: &ProductSet,
        after: &mut ProductSet,
        index: Option<&Catalog>,
        host: &mut impl Platform,
    ) -> Result<Option<SetupReview>> {
        use AppOperation::*;
        if before.timbre == after.timbre {
            return if before.image == after.image {
                Ok(None)
            } else {
                Err(Error::Conflict)
            };
        }
        let operation = match action {
            SetAction::AdoptTimbre => Adopt,
            SetAction::Activate { .. } if before.timbre.is_none() => Fresh,
            SetAction::Activate { .. } => Update,
            SetAction::Rollback => Rollback,
            SetAction::Remove => RemoveApp,
        };
        let package = after
            .timbre
            .as_ref()
            .or(before.timbre.as_ref())
            .ok_or(Error::Conflict)?;
        let image = host.qualify_timbre(operation, package)?;
        if image.build.version != package.version
            || !image.executable.is_absolute()
            || image.executable.starts_with(&self.root)
            || before
                .image
                .as_ref()
                .is_some_and(|old| old.executable != image.executable)
            || matches!(operation, Rollback | Adopt) && after.image.as_ref() != Some(&image)
            || operation == RemoveApp && before.image.as_ref() != Some(&image)
        {
            return Err(Error::Untrusted);
        }
        let raw_arguments = if operation == Update {
            let folder = image
                .executable
                .parent()
                .and_then(Path::to_str)
                .ok_or(Error::Conflict)?;
            if folder.contains(['"', '\r', '\n', '\0']) {
                return Err(Error::Conflict);
            }
            Some(format!("/P /UPDATE /R /HERE /D={folder}"))
        } else {
            None
        };
        let filename = if operation == RemoveApp {
            None
        } else {
            let file = installer(index.ok_or(Error::Conflict)?, &package.version)?;
            if build(&package.version, file) != *package {
                return Err(Error::Stale);
            }
            after.image = Some(image);
            Some(file.name.clone())
        };
        Ok(Some(SetupReview {
            operation,
            filename,
            raw_arguments,
        }))
    }

    pub(super) fn setup_copy(
        &self,
        name: &str,
        package: &Build,
        bytes: &[u8],
        host: &mut impl Platform,
    ) -> Result<tempfile::TempDir> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Error::Conflict)?
            .as_nanos();
        let dir = tempfile::Builder::new()
            .prefix(&format!("installing-{}-{nanos}", std::process::id()))
            .rand_bytes(0)
            .tempdir_in(&self.root)?;
        let path = dir.path().join(name);
        staged(dir.path(), bytes)?
            .persist_noclobber(&path)
            .map_err(|e| e.error)?;
        if !host.trusted(Product::Timbre, &path) {
            return Err(Error::Untrusted);
        }
        package.check(&read(&path, MAX_ARTIFACT_BYTES)?)?;
        Ok(dir)
    }
}
