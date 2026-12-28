use serde::Deserialize;
use serde_json::{Value, json};
use stagehand::{
    backline::{self, Deployment, Game, Snapshot},
    discovery::{self, Sources},
    game::{self, Operation, Selection},
    manager::source::{catalog, rejected},
    release::{Contracts, Error as IndexError, Installed, Product, Stamp},
};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    path::PathBuf,
    process::ExitCode,
};

const MAX_REQUEST_BYTES: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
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
    io::stdin()
        .take(MAX_REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(Error::Record);
    }
    let mut args = std::env::args_os().skip(1);
    if let Some(mode) = args.next() {
        if mode != "integration" || args.next().is_some() {
            return Err(Error::Record);
        }
        return stagehand::manager::run(&bytes);
    }
    match serde_json::from_slice(&bytes).map_err(|_| Error::Record)? {
        Request::Select {
            version: 1,
            directory,
            priority,
            machine,
            pinned,
            installed,
            floors,
        } => {
            let catalog = catalog(&directory, &floors)?;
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
            if matches!(
                operation,
                Operation::SelectDevelopment { .. } | Operation::ReturnToSigned { .. }
            ) {
                return Err(backline::Error::Blocked);
            }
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
    if std::env::args_os().skip(1).eq(["--version"]) {
        println!("stagehand {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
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
