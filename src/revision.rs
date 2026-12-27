use backline_deploy as backline;
use serde::Serialize;

pub(crate) fn digest(bytes: &[u8]) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, bytes))
}

pub(crate) fn revision(data: &impl Serialize) -> backline::Result<String> {
    Ok(digest(
        &serde_json::to_vec(data).map_err(|_| backline::Error::Record)?,
    ))
}
