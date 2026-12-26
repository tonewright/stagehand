//! Only the v1 JSON program is an interface. No dependency on Overtone crates.
use super::{Error, Files, Result, valid};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::path::Path;

/// One invocation of a trusted, fixed helper in the same isolated user store.
/// Implementations must bound stdout and keep stdin, stdout and exit status
/// together. A lost answer is an error, never a reason to run another owner.
pub trait Helper {
    fn exchange(&self, input: &[u8]) -> std::io::Result<(i32, Vec<u8>)>;
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Untouched,
    Releasing,
    Released,
    Taken,
    Returning,
    Returned,
    Replaced,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Registration {
    Selected,
    Delegated {
        owner: String,
    },
    Holds {
        release: String,
        layout: Option<String>,
    },
    Unfinished,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone)]
pub struct Status {
    pub identity: [u64; 2],
    pub key: String,
    pub phase: Phase,
    pub revision: Option<String>,
    pub backline: Registration,
    pub writable: bool,
    pub refused: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct File {
    pub name: String,
    pub sha256: String,
    pub size: u64,
    pub what: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Inspection {
    pub status: Status,
    pub files: Vec<File>,
    pub links: Vec<String>,
    pub compiler: String,
    pub tools: Vec<Value>,
    pub config_lines: bool,
    pub saved: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Copy, Clone)]
#[serde(rename_all = "snake_case")]
pub enum Back {
    Saved,
    AsItIs,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Restore { leave: Vec<String> },
    Adopt { release: String, files: Files },
    TakeBack { back: Back },
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Reason {
    pub code: String,
    pub file: Option<String>,
    pub said: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Step {
    pub name: String,
    pub action: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Plan {
    pub request: Request,
    pub identity: [u64; 2],
    pub ready: bool,
    pub blocks: Vec<Reason>,
    pub notes: Vec<Reason>,
    pub steps: Vec<Step>,
    pub recoverable: bool,
    pub config_lines: bool,
    pub revision: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Report {
    pub status: Status,
    pub already: bool,
}

pub(super) fn call<T: DeserializeOwned>(
    helper: &dyn Helper,
    root: &Path,
    mut op: Value,
) -> Result<T> {
    op["game"] = json!("wuwa");
    op["root"] = json!(root.to_str().ok_or(Error::Protocol)?);
    let id = crate::revision(&op)?;
    let input = serde_json::to_vec(&json!({"v":1, "id":id, "request":op}))?;
    if input.len() > 1 << 20 {
        return Err(Error::Protocol);
    }
    let (exit, bytes) = helper.exchange(&input)?;
    if exit != 0 {
        return Err(Error::Helper(exit));
    }
    if bytes.len() > 1 << 20 {
        return Err(Error::Protocol);
    }
    let mut reply: Value = serde_json::from_slice(&bytes)?;
    if reply["v"] != 1 || reply["id"] != id {
        return Err(Error::Protocol);
    }
    match reply["status"].as_str() {
        Some("ok") if reply.get("code").is_none() => {
            Ok(serde_json::from_value(reply["result"].take())?)
        }
        Some("refused") => Err(Error::Refused(reply)),
        _ => Err(Error::Protocol),
    }
}

impl Plan {
    pub(super) fn validate(&self, request: &Request, identity: [u64; 2]) -> Result<()> {
        if self.identity != identity
            || self.request != *request
            || !valid(&self.revision)
            || self.ready != self.blocks.is_empty()
            || self.steps.iter().any(|s| {
                !matches!(s.action.as_str(), "remove" | "restore" | "place" | "leave")
                    || s.before.iter().chain(&s.after).any(|h| !valid(h))
            })
            || self.notes.iter().any(|r| {
                !matches!(
                    r.code.as_str(),
                    "compiler_origin_unproven" | "nothing_placed" | "not_recoverable"
                )
            })
        {
            return Err(Error::Protocol);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Reply(i32, Value);
    impl Helper for Reply {
        fn exchange(&self, input: &[u8]) -> std::io::Result<(i32, Vec<u8>)> {
            let asked: Value = serde_json::from_slice(input)?;
            let mut answer = self.1.clone();
            if answer["id"].is_null() {
                answer["id"] = asked["id"].clone();
            }
            Ok((self.0, answer.to_string().into_bytes()))
        }
    }

    #[test]
    fn refuses_wrong_envelopes_exit_codes_and_refusals_even_at_exit_zero() {
        for (exit, reply) in [
            (0, json!({"v":2,"status":"ok","result":true})),
            (0, json!({"v":1,"id":"another","status":"ok","result":true})),
            (0, json!({"v":1,"status":"refused","code":"game_active"})),
            (0, json!({"v":1,"status":"refused","code":"future_reason"})),
            (1, json!({"v":1,"status":"ok","result":true})),
            (2, json!({"v":1,"status":"error","code":"invalid_request"})),
        ] {
            assert!(
                call::<bool>(
                    &Reply(exit, reply),
                    Path::new("fixture"),
                    json!({"op":"inspect"})
                )
                .is_err()
            );
        }
    }
}
