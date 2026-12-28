//! Signed acquisition. Only preview can use the network. Each path stages
//! through the same independent catalog and payload checks.
use super::download;
use crate::{
    backline::*,
    products::{MACHINE, match_runtime},
    release::{Catalog, Error as IndexError, MAX_INDEX_BYTES, MAX_SIGNATURE_BYTES, Stamp},
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::{
    io::Read,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

/// Only an explicit official request can use the network. A directory is offline.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    Official,
    #[serde(untagged)]
    Directory(PathBuf),
}

impl From<PathBuf> for Input {
    fn from(dir: PathBuf) -> Self {
        Self::Directory(dir)
    }
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    if !path.symlink_metadata()?.is_file() {
        return Err(Error::Record);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Record);
    }
    Ok(bytes)
}

/// Verify the detached index without accepting it into a deployment store.
pub fn catalog(dir: &Path, floors: &[Stamp]) -> Result<Catalog> {
    let bytes = read(&dir.join("index.toml"), MAX_INDEX_BYTES as u64)?;
    let signature = read(&dir.join("index.toml.sig"), MAX_SIGNATURE_BYTES as u64)?;
    Catalog::verify(
        &bytes,
        std::str::from_utf8(&signature).map_err(|_| Error::Record)?,
        floors,
    )
    .map_err(rejected)
}

pub fn rejected(error: IndexError) -> Error {
    Error::Release(match error {
        IndexError::Expired => "expired index",
        IndexError::Replay => "older or conflicting index",
        IndexError::Format => "invalid release format",
        IndexError::Signature => "invalid index signature",
        IndexError::Artifact => "invalid artifact",
        IndexError::Incompatible => "no compatible set",
    })
}

fn select(
    store: &Deployment,
    game: Game,
    dir: &Path,
    pin: Option<&str>,
    installed: Option<&str>,
) -> Result<(Release, AcceptedCatalog)> {
    if !dir.is_absolute() {
        return Err(Error::Setup("select an absolute release directory"));
    }
    let index = catalog(dir, &[])?;
    let source = store.source(game);
    // Even an incompatible or withdrawn pin must advance the shared floor.
    let row = index.runtime(MACHINE, pin, installed);
    let release = source.resolve(row.as_ref().map_or("", |r| r.version.as_str()), dir)?;
    let row = row.map_err(|_| Error::Release("no eligible runtime"))?;
    let catalog = store.accepted_catalog()?.ok_or(Error::Stale)?;
    if catalog.signed().0 != index.signed().0 || release.sequence() != catalog.sequence() {
        return Err(Error::Stale);
    }
    match_runtime(row, &release).map_err(|_| Error::Stale)?;
    Ok((release, catalog))
}

pub(super) fn obtain(
    game: Game,
    pin: Option<&str>,
    installed: Option<&str>,
    mut fetch: impl FnMut(&str) -> Result<Box<dyn Read>>,
) -> Result<TempDir> {
    let dir = download::index(&mut fetch)?;
    let store = Deployment::open_user()?;
    let (release, catalog) = select(&store, game, dir.path(), pin, installed)?;
    for item in store
        .source(game)
        .at_catalog(&catalog)
        .missing(release.version())?
    {
        download::artifact(dir.path(), &item, &mut fetch)?;
    }
    Ok(dir)
}

// Apply reopens the exact accepted index and verified cache offline. A newer
// catalog changes the revision, and an evicted object cannot be redownloaded.
fn cached_catalog(store: &Deployment) -> Result<TempDir> {
    let catalog = store.accepted_catalog()?.ok_or(Error::Stale)?;
    let dir = tempfile::tempdir()?;
    let (bytes, sig) = catalog.signed();
    fs::write(dir.path().join("index.toml"), bytes)?;
    fs::write(dir.path().join("index.toml.sig"), sig)?;
    Ok(dir)
}

impl Input {
    pub(super) fn stage(
        &self,
        store: &Deployment,
        game: Game,
        downloaded: Option<&Path>,
        pin: Option<&str>,
        installed: Option<&str>,
    ) -> Result<Release> {
        let cached;
        let dir = match (self, downloaded) {
            (Self::Directory(path), _) => path.as_path(),
            (Self::Official, Some(path)) => path,
            (Self::Official, None) => {
                cached = cached_catalog(store)?;
                cached.path()
            }
        };
        let (release, catalog) = select(store, game, dir, pin, installed)?;
        let source = store.source(game).at_catalog(&catalog);
        if source.stage(release.version(), dir)? != release
            || !source.missing(release.version())?.is_empty()
        {
            return Err(Error::Stale);
        }
        Ok(release)
    }
}
