use serde::Deserialize;
use serde_json::{Value, json};
use stagehand::{
    backline::{self, Deployment, Game, Snapshot},
    discovery::{self, Sources},
    game::{self, Operation, Selection},
};
use std::{
    io::{self, Read},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Discover {
        version: u32,
        game: Game,
        sources: Sources,
    },
    Review {
        version: u32,
        store: PathBuf,
        selection: Box<Selection>,
        operation: Operation,
        revision: Option<String>,
    },
}

fn run() -> backline::Result<Value> {
    use backline::Error;
    let mut bytes = Vec::new();
    io::stdin().take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err(Error::Record);
    }
    match serde_json::from_slice(&bytes).map_err(|_| Error::Record)? {
        Request::Discover {
            version: 1,
            game,
            sources,
        } => Ok(json!(discovery::discover(
            game,
            &sources,
            &Snapshot::capture()
        )?)),
        Request::Review {
            version: 1,
            store,
            selection,
            operation,
            revision,
        } => {
            if !store.join("objects").is_dir() {
                return Err(Error::Setup("existing fixture store required"));
            }
            let store = Deployment::open(store)?;
            let review = match revision {
                Some(r) => game::recheck(&store, &selection, operation, &r)?,
                None => game::plan(&store, &selection, operation)?,
            };
            Ok(json!(review))
        }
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
            println!(
                "{}",
                json!({"version":1,"error":error.code(),"message":error.to_string()})
            );
            ExitCode::FAILURE
        }
    }
}
