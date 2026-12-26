//! Opt-in Windows acceptance test. Inputs are detached, slot-only directories.
//! No path from a game profile, system discovery or settings is accepted here.
#![cfg(windows)]

#[path = "fixtures/home.rs"]
mod home;
use stagehand::{
    backline::*,
    game::{self, Blocker, Operation, Owner, Selection},
    release::{Catalog, Product},
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const COMPILER: &str = "dxcompiler.dll";
const SCHEMA: &str = "overtone.settings.json";
type Hashes = BTreeMap<String, String>;

fn hashes(dir: &Path) -> Hashes {
    assert!(!dir.symlink_metadata().unwrap().file_type().is_symlink());
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            assert!(entry.file_type().unwrap().is_file());
            let hash =
                ring::digest::digest(&ring::digest::SHA256, &fs::read(entry.path()).unwrap());
            (entry.file_name().into_string().unwrap(), hex::encode(hash))
        })
        .collect()
}

fn migration(release: &str) -> Intent {
    Intent::Migrate {
        release: release.into(),
        addons: vec![],
    }
}

struct Case {
    _root: tempfile::TempDir,
    bin: PathBuf,
    selection: Selection,
    install: Installation,
    store: Deployment,
}

impl Case {
    fn new(game: Game, lab: &Path, source: &Path, version: &str) -> Self {
        let root = tempfile::tempdir_in(lab).unwrap();
        let target = Target {
            game,
            root: root.path().join("game"),
            library: root.path().join("library"),
            placement: Placement::GameLocal,
            environment: Environment::Windows,
        };
        let layout = game.description().unwrap();
        let client = target.root.join(layout.path(prelude::Entry::Client));
        let bin = client.parent().unwrap().to_owned();
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir(&target.library).unwrap();
        fs::write(target.library.join("archive"), b"fixture").unwrap();
        fs::write(
            target.root.join(layout.path(prelude::Entry::Starter)),
            b"inert",
        )
        .unwrap();
        fs::write(&client, b"inert").unwrap();
        for name in hashes(source).keys() {
            assert!(matches!(
                name.as_str(),
                COMPILER | SCHEMA | "d3d12.dll" | "dxgi.dll" | "version.dll"
            ));
            fs::copy(source.join(name), bin.join(name)).unwrap();
        }
        let store = home::store();
        let signed = lab.join("signed");
        let resolved = store.resolve(game, version, &signed).unwrap();
        assert_eq!(store.stage(game, version, &signed).unwrap(), resolved);
        let install = store.register(target.clone()).unwrap();
        let id = install.id().to_owned();
        let selection = Selection {
            users: [(id.clone(), ["fixture".into()].into())].into(),
            id,
            target,
            owner: Owner::PendingTransfer,
        };
        Self {
            _root: root,
            bin,
            selection,
            install,
            store,
        }
    }

    fn preview(&self, version: &str) -> Plan {
        let operation = Operation::Migrate {
            release: version.into(),
            addons: vec![],
        };
        let reviewed = game::plan(&self.store, &self.selection, operation.clone()).unwrap();
        assert!(reviewed.blockers.contains(&Blocker::OwnerUnconfirmed));
        assert!(reviewed.blockers.contains(&Blocker::RegistrationOnly));
        let checked =
            game::recheck(&self.store, &self.selection, operation, &reviewed.revision).unwrap();
        let plan = self.install.plan(migration(version)).unwrap();
        assert_eq!(plan.revision, checked.deployment.unwrap().revision);
        eprintln!("{:?} {:?}", self.selection.target.game, plan.steps);
        plan
    }

    fn refuse(&self, version: &str, reason: &str) {
        let before = hashes(&self.bin);
        let plan = self.preview(version);
        assert!(
            plan.steps
                .iter()
                .any(|s| s.action == Action::Block && s.reason == Some(reason))
        );
        assert!(matches!(plan.apply(&self.install), Err(Error::Blocked)));
        assert_eq!(hashes(&self.bin), before);
        assert_eq!(
            self.install
                .status(&Snapshot::capture())
                .unwrap()
                .generation,
            0
        );
        self.install.unregister().unwrap();
    }

    fn remove(mut self, handback: Option<&Path>) -> Hashes {
        self.selection.owner = Owner::Backline;
        let before = hashes(&self.bin);
        let operation = Operation::Retire {
            product: "fixture".into(),
        };
        let review = game::plan(&self.store, &self.selection, operation.clone()).unwrap();
        assert!(review.blockers.is_empty());
        let revision = review.deployment.unwrap().revision;
        // Interrupt immediately before the final slot. A multi-slot layout
        // must undo earlier changes. A single-slot one never starts the write.
        assert!(matches!(
            self.install
                .apply_with_progress(Intent::Remove, &revision, |p| p.completed + 1 < p.total),
            Err(Error::Cancelled)
        ));
        let reopened = home::store();
        let install = reopened.target(&self.selection.id).unwrap();
        assert!(install.pending_deployment().unwrap().is_none());
        assert_eq!(hashes(&self.bin), before);
        game::recheck(&reopened, &self.selection, operation, &review.revision).unwrap();
        let report = install.apply(Intent::Remove, &revision).unwrap();
        eprintln!("removed {:?}", report.changed);
        assert!(!install.plan(Intent::Remove).unwrap().changed());
        install.unregister().unwrap();
        assert_eq!(
            fs::read(self.selection.target.library.join("archive")).unwrap(),
            b"fixture"
        );
        let mut left = hashes(&self.bin);
        let client = self.selection.target.game.description().unwrap();
        let name = client
            .path(prelude::Entry::Client)
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(left.remove(name), before.get(name).cloned());
        if let Some(out) = handback {
            fs::create_dir(out).unwrap();
            for name in left.keys() {
                assert!(matches!(name.as_str(), COMPILER | SCHEMA));
                fs::copy(self.bin.join(name), out.join(name)).unwrap();
            }
            assert_eq!(hashes(out), left);
        }
        left
    }
}

#[test]
#[ignore = "requires private detached snapshots and verified release artifacts under target/copy-review"]
fn copied_slots_transfer_and_restore() {
    if home::spawned() {
        return;
    }
    let lab = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/copy-review");
    assert_eq!(
        lab.canonicalize().unwrap(),
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .canonicalize()
            .unwrap()
            .join("target/copy-review")
    );
    let signed = lab.join("signed");
    for folder in ["signed", "baseline", "clean", "removed", "mixed"] {
        let path = lab.join(folder);
        assert_eq!(
            path.canonicalize().unwrap(),
            lab.canonicalize().unwrap().join(folder)
        );
    }
    let handback = tempfile::Builder::new()
        .prefix("handback-")
        .tempdir_in(&lab)
        .unwrap();
    let index = Catalog::verify(
        &fs::read(signed.join("index.toml")).unwrap(),
        &fs::read_to_string(signed.join("index.toml.sig")).unwrap(),
        &[],
    )
    .unwrap();
    let row = index
        .select(&[Product::Runtime], "windows-x86_64", &Default::default())
        .unwrap()[0];
    let version = &row.version;
    eprintln!("catalog {} runtime {version}", index.stamp().sequence);
    for (game, key) in [(Game::Wuwa, "wuwa"), (Game::Zzz, "zzz")] {
        let baseline = lab.join("baseline").join(key);
        let captured = hashes(&baseline);
        let clean = lab.join("clean").join(key);
        if game == Game::Wuwa {
            // Even five exact signed files require the owner's durable release.
            // transfer::ownership_roundtrip and detached_copy cover real v1 releases.
            for source in [&baseline, &clean] {
                let case = Case::new(game, &lab, source, version);
                let before = hashes(&case.bin);
                assert!(matches!(
                    case.install.plan(migration(version)),
                    Err(Error::HandoffRequired)
                ));
                assert_eq!(hashes(&case.bin), before);
                case.install.unregister().unwrap();
            }
        } else {
            Case::new(game, &lab, &baseline, version).refuse(version, "foreign_occupant");
            Case::new(game, &lab, &lab.join("mixed/zzz"), version)
                .refuse(version, "incompatible_dxgi");
            let expected = hashes(&clean);
            // The legacy owner has already removed its private build and placed
            // the signed runtime in this separate input. Only this fixture owns it.
            let case = Case::new(game, &lab, &clean, version);
            let plan = case.preview(version);
            assert!(plan.ready());
            let modules = ["d3d12.dll"];
            for name in &modules {
                assert!(
                    plan.steps
                        .iter()
                        .any(|s| s.name == *name && s.action == Action::Adopt)
                );
            }
            for name in [COMPILER, SCHEMA] {
                assert!(
                    plan.steps
                        .iter()
                        .any(|s| s.name == name && s.action == Action::Borrow)
                );
            }
            assert_eq!(plan.steps.len(), modules.len() + 2);
            let before = hashes(&case.bin);
            assert!(plan.apply(&case.install).unwrap().changed.is_empty());
            assert_eq!(hashes(&case.bin), before);
            assert!(matches!(plan.apply(&case.install), Err(Error::Stale)));
            let earlier = index
                .releases()
                .filter(|r| r.product == Product::Runtime && r.version != *version)
                .max_by_key(|r| &r.published)
                .unwrap();
            let refused = case.install.plan(Intent::Ensure {
                release: earlier.version.clone(),
            });
            assert!(matches!(refused, Err(Error::Release(_))));
            eprintln!("refused incompatible {}", earlier.version);
            assert_eq!(hashes(&case.bin), before);
            let borrowed = case.remove(Some(&handback.path().join(key)));
            assert_eq!(
                borrowed,
                expected
                    .into_iter()
                    .filter(|(k, _)| [COMPILER, SCHEMA].contains(&k.as_str()))
                    .collect()
            );
        }
        // A fresh install after legacy removal owns all the files it creates.
        let removed = lab.join("removed").join(key);
        assert!(hashes(&removed).is_empty());
        let fresh = Case::new(game, &lab, &removed, version);
        let ensure = fresh
            .install
            .plan(Intent::Ensure {
                release: version.clone(),
            })
            .unwrap();
        assert!(ensure.ready());
        ensure.apply(&fresh.install).unwrap();
        let installed = hashes(&fresh.bin);
        for (name, digest) in hashes(&clean) {
            assert_eq!(installed.get(&name), Some(&digest));
        }
        assert!(fresh.remove(None).is_empty());
        assert_eq!(hashes(&baseline), captured);
    }
    if std::env::var_os("STAGEHAND_EXPORT_HANDBACK").as_deref() == Some(std::ffi::OsStr::new("1")) {
        eprintln!("detached handback: {}", handback.keep().display());
    }
}
