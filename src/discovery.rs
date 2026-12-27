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
    /// Paths from Prelude's HoYoPlay reader for the catalog's hoyoplay_id.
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

    fn add(&mut self, source: Source, path: &Path, result: io::Result<prelude::GameFiles>) {
        if let Err(error) = result.and_then(|files| self.record(source, &files, None)) {
            self.problem(source, path, &error);
        }
    }

    fn record(
        &mut self,
        source: Source,
        files: &prelude::GameFiles,
        manifest: Option<&prelude::Candidate>,
    ) -> io::Result<()> {
        let client = files.executable(Entry::Client);
        let directory_id = identity(client.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let route = manifest
            .map(|m| SteamRoute::new(m, directory_id))
            .transpose()?;
        let hint = source == Source::Steam && manifest.is_none();
        if let Some(old) = self
            .candidates
            .iter_mut()
            .find(|c| c.directory_id == directory_id)
        {
            if !old.sources.contains(&source) {
                old.sources.push(source);
            }
            old.steam_folder_hint |= hint;
            old.steam.extend(route);
        } else {
            self.candidates.push(Candidate {
                root: files.root().into(),
                starter: files.executable(Entry::Starter),
                client,
                directory_id,
                sources: vec![source],
                bindings: None,
                steam: route.into_iter().collect(),
                steam_folder_hint: hint,
            });
        }
        Ok(())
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
    Ok(scan(game, &description, sources, |_| Ok(())))
}

struct Leases<'a> {
    store: &'a backline::Deployment,
    pass: backline::DiscoveryGuard,
    bindings: std::collections::BTreeMap<String, backline::ReadGuard>,
}

impl Leases<'_> {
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
    let mut leases = Leases {
        store,
        pass: store.discovery_guard(game)?,
        bindings: Default::default(),
    };
    let mut survey = scan(game, &game.description()?, sources, |root| {
        leases.acquire(root)
    });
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

fn scan(
    game: Game,
    description: &prelude::Game,
    sources: &Sources,
    mut acquire: impl FnMut(&Path) -> io::Result<()>,
) -> Survey {
    use Source::*;
    let mut out = Survey::default();
    if let Some(path) = &sources.recorded {
        out.add(Recorded, path, description.at_guarded(path, &mut acquire));
    }
    for path in &sources.manual {
        out.add(Manual, path, description.locate_guarded(path, &mut acquire));
    }
    let hints = game.discovery_hints();
    #[cfg(windows)]
    if hints.is_some_and(|h| h.kuro) {
        for file in &sources.kuro {
            out.add(
                Kuro,
                file,
                prelude::records::kuro(file)
                    .and_then(|p| description.locate_guarded(p, &mut acquire)),
            );
        }
    }
    if hints.and_then(|h| h.hoyoplay_id).is_some() {
        for path in &sources.hoyoplay {
            out.add(
                Hoyoplay,
                path,
                description.locate_guarded(path, &mut acquire),
            );
        }
    }
    #[cfg(windows)]
    for file in &sources.epic {
        out.add(
            Epic,
            file,
            prelude::records::epic(file).and_then(|p| description.locate_guarded(p, &mut acquire)),
        );
    }
    if let Some(folder) = hints.and_then(|h| h.steam_folder) {
        let survey =
            prelude::Steam::roots(&sources.steam).discover_guarded(description, &mut acquire);
        for p in survey.problems() {
            out.problem(Steam, &p.path, &p.error);
        }
        for found in survey.games() {
            if let Err(error) = out.record(Steam, found.install(), Some(found)) {
                out.problem(Steam, found.install().root(), &error);
            }
        }
        for library in &sources.steam {
            let root = library.join("steamapps/common").join(folder);
            let canonical = match root.canonicalize() {
                Ok(path) => path,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => {
                    out.problem(Steam, &root, &e);
                    continue;
                }
            };
            // Only reuse a successful manifest check from this survey.
            if let Some(found) = out
                .candidates
                .iter_mut()
                .find(|c| c.steam.iter().any(|route| route.identity.root == canonical))
            {
                found.steam_folder_hint = true;
            } else {
                out.add(
                    Steam,
                    &root,
                    description.locate_guarded(&root, &mut acquire),
                );
            }
        }
    }
    let Some(hints) = hints else { return out };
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
                Ok(e) if hints.matches_folder_name(e.file_name()) => paths.push(e.path()),
                Err(e) => out.problem(Named, dir, &e),
                _ => (),
            }
        }
        paths.sort();
        for path in paths {
            out.add(
                Named,
                &path,
                description.locate_guarded(&path, &mut acquire),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn refusing_a_recorded_root_cannot_fall_back_to_an_unguarded_read() {
        let root = tempfile::tempdir().unwrap();
        let game = Game::Example;
        let description = game.description().unwrap();
        fs::write(root.path().join(description.path(Entry::Starter)), []).unwrap();
        let sources = Sources {
            recorded: Some(root.path().into()),
            ..Default::default()
        };
        let result = scan(game, &description, &sources, |_| {
            Err(io::Error::other("lease refused"))
        });
        assert!(result.candidates.is_empty());
        assert_eq!(result.problems.len(), 1);
        assert_eq!(result.problems[0].source, Source::Recorded);
        assert_eq!(result.problems[0].reason, "lease refused");
    }

    #[test]
    fn a_matching_steam_hint_does_not_repeat_the_manifest_read_lease() {
        let game = Game::Wuwa;
        let description = game.description().unwrap();
        let library = tempfile::tempdir().unwrap();
        let apps = library.path().join("steamapps");
        let folder = game.discovery_hints().unwrap().steam_folder.unwrap();
        let root = apps.join("common").join(folder);
        for entry in [Entry::Starter, Entry::Client] {
            let path = root.join(description.path(entry));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        fs::write(
            apps.join("appmanifest_42.acf"),
            format!(r#""AppState" {{ "appid" "42" "installdir" "{folder}" }}"#),
        )
        .unwrap();
        let sources = Sources {
            steam: vec![library.path().into()],
            ..Default::default()
        };
        let mut visits = Vec::new();
        let result = scan(game, &description, &sources, |path| {
            visits.push(path.to_owned());
            Ok(())
        });
        assert_eq!(visits, [root.canonicalize().unwrap()]);
        assert!(result.problems.is_empty());
        assert_eq!(result.candidates.len(), 1);
        assert!(result.candidates[0].steam_folder_hint);
        assert_eq!(result.candidates[0].steam.len(), 1);
    }
}
