//! Signed local acquisition. Preview can populate the verified object cache.
use crate::{
    backline::*,
    products::{MACHINE, match_runtime},
    release::{Catalog, Error as IndexError, Stamp},
};
use std::{io::Read, path::Path};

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
    let bytes = read(&dir.join("index.toml"), 16 * 1024 * 1024)?;
    let signature = read(&dir.join("index.toml.sig"), 512)?;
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

pub(super) fn select(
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

pub(super) fn stage(
    store: &Deployment,
    game: Game,
    dir: &Path,
    pin: Option<&str>,
    installed: Option<&str>,
) -> Result<Release> {
    let (release, catalog) = select(store, game, dir, pin, installed)?;
    let source = store.source(game);
    let source = source.at_catalog(&catalog);
    if source.stage(release.version(), dir)? != release
        || !source.missing(release.version())?.is_empty()
    {
        return Err(Error::Stale);
    }
    Ok(release)
}
