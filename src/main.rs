use serde::Deserialize;
use serde_json::{Value, json};
use stagehand::{
    backline::{self, Deployment, Game, Snapshot},
    discovery::{self, Sources},
    game::{self, Operation, Selection},
    release::{Catalog, Contracts, Error as IndexError, Installed, Product, Stamp},
};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    #[cfg(windows)]
    Qualify {
        version: u32,
        inventory: stagehand::wuwa::execution::Inventory,
    },
    Select {
        version: u32,
        directory: PathBuf,
        priority: Vec<Product>,
        machine: String,
        pinned: Contracts,
        #[serde(default)]
        installed: BTreeMap<Product, Installed>,
        floors: Vec<Stamp>,
    },
    Discover {
        version: u32,
        game: Game,
        sources: Sources,
        store: Option<PathBuf>,
    },
    Review {
        version: u32,
        store: PathBuf,
        selection: Box<Selection>,
        operation: Operation,
        revision: Option<String>,
    },
    ReviewRemoval {
        version: u32,
        store: PathBuf,
        request: stagehand::removal::Request,
        revision: Option<String>,
    },
    Retirement {
        version: u32,
        store: PathBuf,
        id: String,
    },
}

fn bounded(path: PathBuf, limit: u64) -> backline::Result<Vec<u8>> {
    if !path.symlink_metadata()?.is_file() {
        return Err(backline::Error::Record);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(backline::Error::Record);
    }
    Ok(bytes)
}

fn rejected(error: IndexError) -> backline::Error {
    backline::Error::Release(match error {
        IndexError::Expired => "expired index",
        IndexError::Replay => "older or conflicting index",
        IndexError::Format => "invalid release format",
        IndexError::Signature => "invalid index signature",
        IndexError::Artifact => "invalid artifact",
        IndexError::Incompatible => "no compatible set",
    })
}

fn existing_store(path: PathBuf) -> backline::Result<Deployment> {
    if !path.is_absolute() || !path.join("objects").is_dir() {
        return Err(backline::Error::Setup(
            "existing absolute fixture store required",
        ));
    }
    Deployment::open(path)
}

fn run() -> backline::Result<Value> {
    use backline::Error;
    let mut bytes = Vec::new();
    io::stdin().take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err(Error::Record);
    }
    match serde_json::from_slice(&bytes).map_err(|_| Error::Record)? {
        #[cfg(windows)]
        Request::Qualify {
            version: 1,
            inventory,
        } => {
            let report = inventory.inspect().map_err(|_| Error::OwnershipUnknown)?;
            Ok(json!(report))
        }
        Request::Select {
            version: 1,
            directory,
            priority,
            machine,
            pinned,
            installed,
            floors,
        } => {
            let bytes = bounded(directory.join("index.toml"), 16 * 1024 * 1024)?;
            let signature = bounded(directory.join("index.toml.sig"), 512)?;
            let catalog = Catalog::verify(
                &bytes,
                std::str::from_utf8(&signature).map_err(|_| Error::Record)?,
                &floors,
            )
            .map_err(rejected)?;
            // Return the authenticated floor even when no product set is eligible.
            let set = match catalog.select_update(&priority, &machine, &pinned, &installed) {
                Ok(set) => Some(set),
                Err(IndexError::Incompatible) => None,
                Err(e) => return Err(rejected(e)),
            };
            Ok(json!({"stamp":catalog.stamp(),"machine":machine,"releases":set}))
        }
        Request::Discover {
            version: 1,
            game,
            sources,
            store,
        } => {
            let survey = match store {
                Some(path) => discovery::discover_guarded(&existing_store(path)?, game, &sources)?,
                None => discovery::discover(game, &sources, &Snapshot::capture())?,
            };
            Ok(json!(survey))
        }
        Request::Review {
            version: 1,
            store,
            selection,
            operation,
            revision,
        } => {
            let store = existing_store(store)?;
            let review = match revision {
                Some(r) => game::recheck(&store, &selection, operation, &r)?,
                None => game::plan(&store, &selection, operation)?,
            };
            Ok(json!(review))
        }
        Request::ReviewRemoval {
            version: 1,
            store,
            request,
            revision,
        } => {
            let store = existing_store(store)?;
            let report = match revision {
                Some(r) => stagehand::removal::recheck(&store, &request, &r)?,
                None => stagehand::removal::review(&store, &request)?,
            };
            Ok(json!(report))
        }
        Request::Retirement {
            version: 1,
            store,
            id,
        } => Ok(json!(game::retirement(&existing_store(store)?, &id)?)),
        _ => Err(Error::Record),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(result) => {
            println!("{}", json!({"version":1,"result":result}));
            ExitCode::SUCCESS
        }
        Err(error) => {
            let mut reply = json!({"version":1,"error":error.code(),"message":error.to_string()});
            if let Some(step) = game::next_step(&error) {
                reply["next_step"] = json!(step);
            }
            println!("{reply}");
            ExitCode::FAILURE
        }
    }
}
