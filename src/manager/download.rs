//! Transport only. Backline selects destinations, pins the extracted compiler
//! and checks every object before publishing it in its content cache.
use super::source;
use crate::backline::*;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
    time::Duration,
};
use tempfile::TempDir;

const INDEX: &str =
    "https://github.com/tonewright/overtone-releases/releases/latest/download/index.toml";
const ZIP_LIMIT: u64 = 256 << 20;
const MEMBER_LIMIT: u64 = 128 << 20;

pub(super) fn https(url: &str) -> Result<Box<dyn Read>> {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(300)))
        .build();
    let response = ureq::Agent::new_with_config(config)
        .get(url)
        .call()
        .map_err(|_| Error::Release("official release download failed"))?;
    if response.status() != 200 {
        return Err(Error::Release("incomplete download"));
    }
    Ok(Box::new(response.into_body().into_reader()))
}

fn copy(input: impl Read, file: &File, limit: u64) -> Result<u64> {
    let size = io::copy(&mut input.take(limit + 1), &mut &*file)?;
    if size == 0 || size > limit {
        return Err(Error::Release("invalid download length"));
    }
    Ok(size)
}

fn artifact(
    dir: &Path,
    file: &Artifact,
    fetch: &mut impl FnMut(&str) -> Result<Box<dyn Read>>,
) -> Result<()> {
    // All import names are Backline slots. Never extract paths from a ZIP.
    let output = File::create_new(dir.join(&file.name))?;
    if let Some(size) = file.size {
        if !file
            .url
            .starts_with("https://github.com/tonewright/overtone-releases/releases/download/")
            || file.url.contains('#')
        {
            return Err(Error::Release("unexpected runtime URL"));
        }
        if copy(fetch(&file.url)?, &output, size)? != size {
            return Err(Error::Release("short runtime download"));
        }
    } else {
        let (url, member) = file.url.split_once('#').ok_or(Error::Record)?;
        if file.name != "dxcompiler.dll"
            || !url.starts_with(
                "https://github.com/microsoft/DirectXShaderCompiler/releases/download/",
            )
        {
            return Err(Error::Release("unexpected compiler source"));
        }
        let zip = tempfile::tempfile_in(dir)?;
        copy(fetch(url)?, &zip, ZIP_LIMIT)?;
        let mut archive =
            zip::ZipArchive::new(zip).map_err(|_| Error::Release("invalid compiler archive"))?;
        let entry = archive
            .by_name(member)
            .map_err(|_| Error::Release("missing compiler member"))?;
        if !entry.is_file() || entry.size() > MEMBER_LIMIT {
            return Err(Error::Release("invalid compiler member"));
        }
        copy(entry, &output, MEMBER_LIMIT)?;
    }
    Ok(())
}

pub(super) fn obtain(
    game: Game,
    pin: Option<&str>,
    installed: Option<&str>,
    mut fetch: impl FnMut(&str) -> Result<Box<dyn Read>>,
) -> Result<TempDir> {
    let dir = tempfile::tempdir()?;
    for (suffix, limit) in [("", 16 << 20), (".sig", 512)] {
        let file = File::create_new(dir.path().join(format!("index.toml{suffix}")))?;
        copy(fetch(&format!("{INDEX}{suffix}"))?, &file, limit)?;
    }
    let store = Deployment::open_user()?;
    let (release, catalog) = source::select(&store, game, dir.path(), pin, installed)?;
    for item in store
        .source(game)
        .at_catalog(&catalog)
        .missing(release.version())?
    {
        artifact(dir.path(), &item, &mut fetch)?;
    }
    Ok(dir)
}

// Apply reopens the exact accepted index and verified cache offline. A newer
// catalog changes the revision, and an evicted object cannot be redownloaded.
pub(super) fn cached(store: &Deployment) -> Result<TempDir> {
    let catalog = store.accepted_catalog()?.ok_or(Error::Stale)?;
    let dir = tempfile::tempdir()?;
    let (bytes, sig) = catalog.signed();
    fs::write(dir.path().join("index.toml"), bytes)?;
    fs::write(dir.path().join("index.toml.sig"), sig)?;
    Ok(dir)
}
