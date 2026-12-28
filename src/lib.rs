//! Shared product lifecycle with Backline as the sole game deployment writer.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}

use cap_fs_ext::MetadataExt;
use std::{io, path::Path};

pub use backline_deploy as backline;
mod bindings;
pub mod discovery;
pub mod game;
pub mod manager;
pub mod native;

fn identity(dir: &Path) -> io::Result<[u64; 2]> {
    let dir = cap_std::fs::Dir::open_ambient_dir(dir, cap_std::ambient_authority())?;
    let info = dir.dir_metadata()?;
    Ok([info.dev(), info.ino()])
}

mod revision;
use revision::{digest, revision};
pub use stagehand_index as release;
pub mod products;
pub mod removal;
/// Compatibility for callers of the original standalone MCP transactions.
pub mod mcp {
    pub use crate::products::{Action, Bin, Build, Context, Error, Outcome, Plan};
}
pub mod pilot;
