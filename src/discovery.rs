//! Explicit sources only. No user-store registration or system-wide search.
use crate::{
    backline::{
        self, Game, Snapshot,
        prelude::{self, Entry},
    },
    identity,
};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Default, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sources {
    pub recorded: Option<PathBuf>,
    pub manual: Vec<PathBuf>,
    #[cfg(windows)]
    pub kuro: Vec<PathBuf>,
    /// Paths supplied by the caller from Prelude's HoYoPlay reader for nap_global.
    pub hoyoplay: Vec<PathBuf>,
    #[cfg(windows)]
    pub epic: Vec<PathBuf>,
    pub steam: Vec<PathBuf>,
    /// Search only immediate entries of these containers.
    pub named: Vec<PathBuf>,
}

#[derive(Debug, Copy, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Recorded,
    Manual,
    Kuro,
    Hoyoplay,
    Epic,
    Steam,
    Named,
}

#[derive(Debug, Serialize)]
pub struct Candidate {
    pub root: PathBuf,
    pub starter: PathBuf,
    pub client: PathBuf,
    pub directory_id: [u64; 2],
    /// None means no deployment store was consulted. Empty never grants ownership.
    pub bindings: Option<Vec<String>>,
    pub sources: Vec<Source>,
    /// Only verified manifests are launch candidates. A named folder can have none.
    pub steam: Vec<SteamRoute>,
    pub steam_folder_hint: bool,
}

#[derive(Debug, Serialize)]
pub struct SteamRoute {
    pub identity: SteamIdentity,
    #[serde(skip)]
    candidate: prelude::Candidate,
}

/// Rediscovery key, never an authorization to launch or register a prefix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteamIdentity {
    pub app_id: std::num::NonZeroU32,
    pub library: PathBuf,
    pub library_id: [u64; 2],
    pub root: PathBuf,
    pub directory_id: [u64; 2],
    pub default_prefix: PathBuf,
    pub prefix_id: Option<[u64; 2]>,
}

impl SteamRoute {
    fn new(candidate: &prelude::Candidate, directory_id: [u64; 2]) -> io::Result<Self> {
        let default_prefix = candidate.prefix_path();
        let prefix_id = match default_prefix.symlink_metadata() {
            Ok(_) => Some(identity(&default_prefix)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok(Self {
            identity: SteamIdentity {
                app_id: candidate.app_id(),
                library: candidate.library().into(),
                library_id: identity(candidate.library())?,
                root: candidate.install().root().into(),
                directory_id,
                default_prefix,
                prefix_id,
            },
            candidate: candidate.clone(),
        })
    }

    pub fn candidate(&self) -> &prelude::Candidate {
        &self.candidate
    }
}

impl Survey {
    /// Resolve a saved key against a fresh survey from trusted sources. Never scan
    /// a library path supplied by the serialized key itself.
    pub fn steam_route(&self, key: &SteamIdentity) -> backline::Result<&prelude::Candidate> {
        self.candidates
            .iter()
            .flat_map(|c| &c.steam)
            .find(|route| &route.identity == key)
            .map(SteamRoute::candidate)
            .ok_or(backline::Error::Stale)
    }
}

#[derive(Debug, Serialize)]
pub struct Problem {
    pub source: Source,
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Survey {
    pub candidates: Vec<Candidate>,
    pub problems: Vec<Problem>,
}

impl Survey {
    fn problem(&mut self, source: Source, path: &Path, e: &io::Error) {
        self.problems.push(Problem {
            source,
            path: path.into(),
            reason: e.to_string(),
        });
    }

    fn add(&mut self, source: Source, path: &Path, result: io::Result<prelude::Install>) {
        self.record(source, path, result, None);
    }

    fn record(
        &mut self,
        source: Source,
        path: &Path,
        result: io::Result<prelude::Install>,
        manifest: Option<&prelude::Candidate>,
    ) {
        let candidate = result.and_then(|install| {
            let client = install.executable(Entry::Client);
            let directory_id = identity(client.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            Ok(Candidate {
                root: install.root().into(),
                starter: install.executable(Entry::Starter),
                client,
                directory_id,
                sources: vec![source],
                bindings: None,
                steam: manifest
                    .map(|m| SteamRoute::new(m, directory_id))
                    .transpose()?
                    .into_iter()
                    .collect(),
                steam_folder_hint: source == Source::Steam && manifest.is_none(),
            })
        });
        match candidate {
            Ok(c) => match self
                .candidates
                .iter_mut()
                .find(|old| old.directory_id == c.directory_id)
            {
                Some(old) => {
                    if !old.sources.contains(&source) {
                        old.sources.push(source);
                    }
                    old.steam_folder_hint |= c.steam_folder_hint;
                    old.steam.extend(c.steam);
                }
                None => self.candidates.push(c),
            },
            Err(e) => self.problem(source, path, &e),
        }
    }
}

/// For unregistered candidates. Hold the owner's read lease for registered paths.
pub fn discover(game: Game, sources: &Sources, processes: &Snapshot) -> backline::Result<Survey> {
    let description = game.description()?;
    match processes.activity(&description) {
        prelude::Activity::Idle => (),
        prelude::Activity::Running => {
            return Err(backline::Error::Held(backline::Activity::Running));
        }
        _ => return Err(backline::Error::Held(backline::Activity::Unknown)),
    }
    scan(
        game,
        sources,
        &mut Search {
            description,
            leases: None,
        },
    )
}

struct Search {
    description: prelude::Game,
    leases: Option<Leases>,
}

impl Search {
    fn at(&mut self, root: &Path) -> io::Result<prelude::Install> {
        if let Some(leases) = &mut self.leases {
            let root = root.canonicalize()?;
            leases.acquire(&root)?;
            return self.description.at(root);
        }
        self.description.at(root)
    }

    fn locate(&mut self, path: impl AsRef<Path>) -> io::Result<prelude::Install> {
        if let Some(leases) = &mut self.leases {
            return self
                .description
                .locate_guarded(path, |root| leases.acquire(root));
        }
        self.description.locate(path)
    }

    fn steam(&mut self, steam: prelude::Steam) -> prelude::Survey {
        if let Some(leases) = &mut self.leases {
            return steam.discover_guarded(&self.description, |root| leases.acquire(root));
        }
        steam.discover(&self.description)
    }
}

struct Leases {
    store: backline::Deployment,
    pass: backline::DiscoveryGuard,
    bindings: std::collections::BTreeMap<String, backline::ReadGuard>,
}

impl Leases {
    fn acquire(&mut self, root: &Path) -> io::Result<()> {
        let lookup = self.pass.lookup(root).map_err(io::Error::other)?;
        // Keep registered destinations and prefixes leased through grouping.
        // The pass itself prevents registrations and starts for unbound roots.
        for id in lookup.bindings() {
            if !self.bindings.contains_key(id) {
                let guard = self
                    .store
                    .target(id)
                    .and_then(|i| i.read_guard())
                    .map_err(io::Error::other)?;
                self.bindings.insert(id.clone(), guard);
            }
        }
        Ok(())
    }
}

/// Hold leases throughout validation and grouping.
pub fn discover_guarded(
    store: &backline::Deployment,
    game: Game,
    sources: &Sources,
) -> backline::Result<Survey> {
    let leases = Leases {
        store: store.clone(),
        pass: store.discovery_guard(game)?,
        bindings: Default::default(),
    };
    let mut search = Search {
        description: game.description()?,
        leases: Some(leases),
    };
    let mut survey = scan(game, sources, &mut search)?;
    let leases = search.leases.ok_or(backline::Error::Record)?;
    for candidate in &mut survey.candidates {
        let current = leases.pass.lookup(&candidate.root)?;
        if current.directory_identity() != Some(candidate.directory_id)
            || current
                .bindings()
                .iter()
                .any(|id| !leases.bindings.contains_key(id))
        {
            return Err(backline::Error::Stale);
        }
        candidate.bindings = Some(current.bindings().to_vec());
    }
    leases.pass.check()?;
    Ok(survey)
}

fn scan(game: Game, sources: &Sources, description: &mut Search) -> backline::Result<Survey> {
    use Source::*;
    let mut out = Survey::default();
    if let Some(path) = &sources.recorded {
        out.add(Recorded, path, description.at(path));
    }
    for path in &sources.manual {
        out.add(Manual, path, description.locate(path));
    }
    #[cfg(windows)]
    if game == Game::Wuwa {
        for file in &sources.kuro {
            out.add(
                Kuro,
                file,
                prelude::records::kuro(file).and_then(|p| description.locate(p)),
            );
        }
    }
    if game == Game::Zzz {
        for path in &sources.hoyoplay {
            out.add(Hoyoplay, path, description.locate(path));
        }
    }
    #[cfg(windows)]
    for file in &sources.epic {
        out.add(
            Epic,
            file,
            prelude::records::epic(file).and_then(|p| description.locate(p)),
        );
    }
    if game == Game::Wuwa {
        let survey = description.steam(prelude::Steam::roots(&sources.steam));
        for p in survey.problems() {
            out.problem(Steam, &p.path, &p.error);
        }
        for found in survey.games() {
            let root = found.install().root();
            out.record(Steam, root, Ok(found.install().clone()), Some(found));
        }
        // The current picker also accepts a known folder without an appmanifest.
        for library in &sources.steam {
            let root = library.join("steamapps/common/Wuthering Waves");
            match root.try_exists() {
                Ok(true) => out.add(Steam, &root, description.locate(&root)),
                Err(e) => out.problem(Steam, &root, &e),
                _ => (),
            }
        }
    }
    let word = match game {
        Game::Wuwa => "wuthering",
        Game::Zzz => "zenless",
        Game::Example => return Ok(out),
    };
    for dir in &sources.named {
        let entries = match dir.read_dir() {
            Ok(entries) => entries,
            Err(e) => {
                out.problem(Named, dir, &e);
                continue;
            }
        };
        let mut paths = Vec::new();
        for entry in entries {
            match entry {
                Ok(e)
                    if e.file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .contains(word) =>
                {
                    paths.push(e.path())
                }
                Err(e) => out.problem(Named, dir, &e),
                _ => (),
            }
        }
        paths.sort();
        for path in paths {
            out.add(Named, &path, description.locate(&path));
        }
    }
    Ok(out)
}
