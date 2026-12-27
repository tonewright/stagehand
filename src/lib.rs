//! Shared setup policy. Backline and delegated owners have separate write paths.
use cap_fs_ext::MetadataExt;
use serde::Serialize;
use std::{io, path::Path};

pub use backline_deploy as backline;
pub mod discovery;
pub mod game;
pub mod native;

fn identity(dir: &Path) -> io::Result<[u64; 2]> {
    let dir = cap_std::fs::Dir::open_ambient_dir(dir, cap_std::ambient_authority())?;
    let info = dir.dir_metadata()?;
    Ok([info.dev(), info.ino()])
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, bytes))
}

fn revision(data: &impl Serialize) -> backline::Result<String> {
    Ok(digest(
        &serde_json::to_vec(data).map_err(|_| backline::Error::Record)?,
    ))
}
pub use stagehand_index as release;
pub mod products;
pub mod removal;
/// Compatibility for callers of the original standalone MCP transactions.
pub mod mcp {
    pub use crate::products::{Action, Bin, Build, Context, Error, Outcome, Plan};
}
pub mod pilot;
pub mod wuwa;
