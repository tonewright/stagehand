//! Transport only. Backline selects destinations, pins the extracted compiler
//! and checks every object before publishing it in its content cache.
use crate::{
    backline::*,
    release::{MAX_INDEX_BYTES, MAX_SIGNATURE_BYTES},
};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    time::Duration,
};
use tempfile::TempDir;

const INDEX: &str =
    "https://github.com/tonewright/overtone-releases/releases/latest/download/index.toml";
const MAX_REDIRECTS: u32 = 5;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const ZIP_LIMIT: u64 = 256 << 20;
const MEMBER_LIMIT: u64 = 128 << 20;

pub(super) fn https(url: &str) -> Result<Box<dyn Read>> {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(MAX_REDIRECTS)
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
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

pub(super) fn artifact(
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
        // Microsoft's archive uses Windows separators even on Linux.
        // Compare names only, never interpret a member as a filesystem path.
        let index = member_index(&archive, member)?;
        let entry = archive
            .by_index(index)
            .map_err(|_| Error::Release("unreadable compiler member"))?;
        if !entry.is_file() || entry.size() > MEMBER_LIMIT {
            return Err(Error::Release("invalid compiler member"));
        }
        copy(entry, &output, MEMBER_LIMIT)?;
    }
    Ok(())
}

fn member_index<R: Read + io::Seek>(archive: &zip::ZipArchive<R>, member: &str) -> Result<usize> {
    let mut found = None;
    for (i, name) in archive.file_names().enumerate() {
        let name = name.map_err(|_| Error::Release("invalid compiler archive name"))?;
        if name.replace('\\', "/") == member && found.replace(i).is_some() {
            return Err(Error::Release("ambiguous compiler member"));
        }
    }
    found.ok_or(Error::Release("missing compiler member"))
}

pub(super) fn index(fetch: &mut impl FnMut(&str) -> Result<Box<dyn Read>>) -> Result<TempDir> {
    let dir = tempfile::tempdir()?;
    for (suffix, limit) in [("", MAX_INDEX_BYTES), (".sig", MAX_SIGNATURE_BYTES)] {
        let file = File::create_new(dir.path().join(format!("index.toml{suffix}")))?;
        copy(fetch(&format!("{INDEX}{suffix}"))?, &file, limit as u64)?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiler_member_is_exact_and_unique() {
        let member = "bin/x64/dxcompiler.dll";
        let windows = r"bin\x64\dxcompiler.dll";
        for (names, expected) in [
            (vec![member], Some(0)),
            (vec![r"bin\arm64\dxcompiler.dll", windows], Some(1)),
            (vec![member, windows], None),
            (vec!["../bin/x64/dxcompiler.dll"], None),
        ] {
            let mut writer = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
            for name in names {
                writer
                    .start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
            }
            let archive = zip::ZipArchive::new(writer.finish().unwrap()).unwrap();
            assert_eq!(member_index(&archive, member).ok(), expected);
        }
    }
}
