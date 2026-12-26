//! Windows owner contract tests. No real profiles, launch, modules or releases.
#![cfg(windows)]

use ring::{
    digest,
    signature::{Ed25519KeyPair, KeyPair},
};
#[path = "fixtures/home.rs"]
mod home;
use stagehand::{
    backline::{
        Environment, Error, Game, Installation, Intent, Placement, Result, Target, prelude,
    },
    discovery::{Sources, discover_guarded},
    release::{self, Catalog},
    wuwa::{self, Action, Files, Installed, Inventory, Layout, Package, Plan, Transaction},
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const VERSION: &str = "26.1224.0";
const COMPILER: &str = "dxcompiler.dll";
const SCHEMA: &str = "overtone.settings.json";
const STANDALONE: &str = "overtone-d3d12-runtime.dll";
const ASSETS: [(&str, &[u8]); 5] = [
    ("overtone-dxgi.dll", b"OvertoneNativeBackend"),
    ("overtone-d3d12.dll", b"OvertoneD3d12Stub"),
    ("overtone-start.dll", b"OvertoneStartStub"),
    (STANDALONE, b"OvertoneD3d12Runtime"),
    (SCHEMA, br#"{"version":1,"groups":[],"settings":[]}"#),
];

fn hash(bytes: &[u8]) -> String {
    hex::encode(digest::digest(&digest::SHA256, bytes))
}

fn catalog(withdrawn: bool, machine: &str) -> Catalog {
    let mut index = format!(
        r#"format=1
sequence=7
expires="9999-12-31"
[[release]]
product="runtime"
version="{VERSION}"
published="2026-12-24"
commit="fixture"
withdrawn={withdrawn}
[release.contracts]
description=98
"#
    );
    for (name, data) in ASSETS {
        index.push_str(&format!(
            r#"
[[release.file]]
name="{name}"
machine="{machine}"
url="fixture"
size={}
sha256="{}"
"#,
            data.len(),
            hash(data)
        ));
    }
    let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
    let sig = hex::encode(key.sign(index.as_bytes()));
    release::fixture(index.as_bytes(), &sig, &[], key.public_key().as_ref()).unwrap()
}

fn package(catalog: &Catalog) -> Package<'_> {
    Package {
        catalog,
        assets: ASSETS.iter().map(|(n, b)| (n.to_string(), *b)).collect(),
    }
}

type Image = BTreeMap<String, Vec<u8>>;

fn hashes(image: &Image) -> Files {
    image.iter().map(|(n, b)| (n.clone(), hash(b))).collect()
}

fn proxy() -> Image {
    [
        ("dxgi.dll", ASSETS[0].1),
        ("d3d12.dll", ASSETS[1].1),
        ("version.dll", ASSETS[2].1),
        (SCHEMA, ASSETS[4].1),
        (COMPILER, b"inert compiler".as_slice()),
    ]
    .into_iter()
    .map(|(n, b)| (n.to_string(), b.to_vec()))
    .collect()
}

// The opt-in oracle replays the exact same requests in Overtone's Io::memory.
fn overtone(history: &[&str]) -> Image {
    let exe = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/owner-wuwa.exe");
    let result = Command::new(exe).args(history).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|row| {
            let (name, text) = row.split_once('\t').unwrap();
            assert!(proxy().contains_key(name));
            (name.to_owned(), text.as_bytes().to_vec())
        })
        .collect()
}

struct Fixture {
    _scratch: tempfile::TempDir,
    bin: PathBuf,
    owner: Inventory,
    original: Image,
    history: Vec<&'static str>,
    oracle: bool,
    interrupt: bool,
    lost_reply: bool,
    pending: Option<Image>,
}

impl Fixture {
    fn new(index: &Catalog, original: Image) -> (Self, Installation) {
        let d = tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("target")).unwrap();
        let base = d.path();
        let root = base.join("Kuro/Wuthering Waves Game");
        let library = base.join("mods");
        let bin = root.join("Client/Binaries/Win64");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir(&library).unwrap();
        fs::write(library.join("archive.zip"), "archive").unwrap();
        fs::write(library.join("profile"), "profile").unwrap();
        fs::write(root.join("Wuthering Waves.exe"), "starter").unwrap();
        fs::write(bin.join("Client-Win64-Shipping.exe"), "client").unwrap();
        for (name, bytes) in &original {
            fs::write(bin.join(name), bytes).unwrap();
        }
        let record = base.join("kuro.json");
        fs::write(
            &record,
            serde_json::json!({"path":root.parent()}).to_string(),
        )
        .unwrap();
        let store = home::store();
        let sources = Sources {
            kuro: vec![record],
            ..Default::default()
        };
        let found = discover_guarded(&store, Game::Wuwa, &sources).unwrap();
        assert_eq!(found.candidates.len(), 1);
        let candidate = &found.candidates[0];
        assert_eq!(candidate.root, root.canonicalize().unwrap());
        assert_eq!(candidate.bindings.as_deref(), Some([].as_slice()));
        let target = Target {
            game: Game::Wuwa,
            root,
            library,
            environment: Environment::Windows,
            placement: Placement::GameLocal,
        };
        let install = store.register(target.clone()).unwrap();
        // Only this clean scratch target delegates. The pilot cannot do so.
        install
            .plan(Intent::Delegate {
                owner: wuwa::PROVIDER.into(),
            })
            .unwrap()
            .apply(&install)
            .unwrap();
        let files = proxy();
        for (name, bytes) in &files {
            fs::write(bin.join(name), bytes).unwrap();
        }
        let owner = Inventory {
            binding: install.id().to_owned(),
            target,
            directory: candidate.directory_id,
            generation: 1,
            users: [wuwa::PROVIDER.into()].into(),
            installed: Some(Installed {
                version: VERSION.into(),
                layout: Layout::Proxy,
                files: hashes(&files),
                rollback: None,
            }),
            original: hashes(&original),
            accepted: index.stamp().clone(),
            contracts: [("description".into(), 98)].into(),
            compiler: hash(b"inert compiler"),
        };
        (
            Self {
                _scratch: d,
                bin,
                owner,
                original,
                history: vec![],
                oracle: false,
                interrupt: false,
                lost_reply: false,
                pending: None,
            },
            install,
        )
    }

    fn image(&self) -> Image {
        proxy()
            .into_keys()
            .filter_map(|n| {
                let path = self.bin.join(&n);
                path.try_exists()
                    .unwrap()
                    .then(|| (n, fs::read(path).unwrap()))
            })
            .collect()
    }

    // Only the disposable transaction writes these five fixed marker slots.
    fn replace(&self, image: &Image) {
        for name in proxy().keys() {
            let dest = self.bin.join(name);
            if let Some(bytes) = image.get(name) {
                fs::write(dest, bytes).unwrap();
            } else if dest.try_exists().unwrap() {
                fs::remove_file(dest).unwrap();
            }
        }
    }

    fn verify_preserved(&self) {
        let t = &self.owner.target;
        assert_eq!(fs::read(t.library.join("archive.zip")).unwrap(), b"archive");
        assert_eq!(fs::read(t.library.join("profile")).unwrap(), b"profile");
        assert_eq!(
            fs::read(t.root.join("Wuthering Waves.exe")).unwrap(),
            b"starter"
        );
        assert_eq!(
            fs::read(self.bin.join("Client-Win64-Shipping.exe")).unwrap(),
            b"client"
        );
        assert_eq!(
            prelude::records::kuro(&self._scratch.path().join("kuro.json")).unwrap(),
            t.root.parent().unwrap()
        );
    }
}

impl Transaction for Fixture {
    fn inventory(&self) -> Result<Inventory> {
        if self.pending.is_some() {
            return Err(Error::RecoveryRequired);
        }
        if self.owner.original != hashes(&self.original) {
            return Err(Error::MissingOriginal);
        }
        Ok(self.owner.clone())
    }

    fn publish(&mut self, plan: &Plan, package: Option<&Package<'_>>) -> Result<()> {
        let old = self.image();
        if self.owner != *plan.before()
            || hashes(&old) != self.owner.installed.as_ref().unwrap().files
        {
            return Err(Error::Stale);
        }
        let mut history = self.history.clone();
        history.push(match plan.action() {
            Action::Migrate => "migrate",
            Action::Rollback => "rollback",
            Action::Remove => "remove",
        });
        let image = if self.oracle {
            overtone(&history)
        } else {
            match plan.action() {
                Action::Migrate => {
                    let mut files = old.clone();
                    files.remove("version.dll");
                    files.remove("dxgi.dll");
                    files.insert(
                        "d3d12.dll".into(),
                        package.unwrap().assets[STANDALONE].to_vec(),
                    );
                    files
                }
                Action::Rollback => proxy(),
                Action::Remove => self.original.clone(),
            }
        };
        assert_eq!(&hashes(&image), plan.destination());
        self.pending = Some(old);
        if self.interrupt {
            fs::remove_file(self.bin.join("version.dll")).unwrap();
            return Err(Error::RecoveryRequired);
        }
        self.replace(&image);
        self.history = history;
        self.owner = plan.after().clone();
        self.pending = None;
        if self.lost_reply {
            return Err(Error::Cancelled);
        }
        Ok(())
    }
}

fn run(f: &mut Fixture, i: &Installation, a: Action, p: Option<&Package<'_>>) {
    let review = wuwa::plan(i, f, a, p).unwrap();
    let result = wuwa::apply(i, f, &review, p).unwrap();
    assert_eq!(&result, review.after());
    assert_eq!(&hashes(&f.image()), review.destination());
    assert!(wuwa::apply(i, f, &review, p).is_err());
    f.verify_preserved();
}

fn lifecycle(oracle: bool) {
    let idx = catalog(false, "windows-x86_64");
    let pkg = package(&idx);
    let original = Image::from([(COMPILER.into(), b"inert compiler".to_vec())]);
    let (mut f, i) = Fixture::new(&idx, original.clone());
    f.oracle = oracle;
    if oracle {
        assert_eq!(overtone(&[]), f.image());
    }
    let baseline = f.image();
    run(&mut f, &i, Action::Migrate, Some(&pkg));
    assert_eq!(f.image().len(), 3);
    assert_eq!(f.image()["d3d12.dll"], ASSETS[3].1);
    assert!(i.plan(Intent::Remove).is_err());
    assert!(
        i.plan(Intent::Reclaim {
            owner: wuwa::PROVIDER.into()
        })
        .is_err()
    );
    run(&mut f, &i, Action::Rollback, Some(&pkg));
    assert_eq!(f.image(), baseline);
    run(&mut f, &i, Action::Migrate, Some(&pkg));
    run(&mut f, &i, Action::Remove, None);
    assert_eq!(f.image(), original);
    // The in-memory owner cannot issue Overtone's durable v1 release.
    assert!(matches!(
        i.plan(Intent::Reclaim {
            owner: wuwa::PROVIDER.into()
        }),
        Err(Error::HandoffRequired)
    ));
    f.verify_preserved();
}

#[test]
fn signed_migration_rollback_removal_requires_owner_release() {
    if home::spawned() {
        return;
    }
    lifecycle(false)
}

#[test]
#[ignore = "compile the detached Overtone in-memory adapter first, see docs/ONE-WAY-IN.md"]
fn overtone_owner_parity() {
    if home::spawned() {
        return;
    }
    lifecycle(true)
}

#[test]
fn refusal_before_writes_for_bad_release_or_missing_rollback_assets() {
    if home::spawned() {
        return;
    }
    let idx = catalog(false, "windows-x86_64");
    let (mut f, i) = Fixture::new(&idx, Image::new());
    let before = f.image();
    for (withdrawn, machine) in [(true, "windows-x86_64"), (false, "linux-x86_64")] {
        let bad = catalog(withdrawn, machine);
        f.owner.accepted = bad.stamp().clone();
        assert!(matches!(
            wuwa::plan(&i, &f, Action::Migrate, Some(&package(&bad))),
            Err(Error::Release(_))
        ));
    }
    let mut pkg = package(&idx);
    assert!(matches!(
        wuwa::plan(&i, &f, Action::Migrate, Some(&pkg)),
        Err(Error::Stale)
    ));
    f.owner.accepted = idx.stamp().clone();
    f.owner.contracts.insert("description".into(), 97);
    assert!(matches!(
        wuwa::plan(&i, &f, Action::Migrate, Some(&pkg)),
        Err(Error::Release(_))
    ));
    f.owner.contracts.insert("description".into(), 98);
    let review = wuwa::plan(&i, &f, Action::Migrate, Some(&pkg)).unwrap();
    for (name, bytes) in ASSETS {
        pkg.assets.remove(name);
        assert!(matches!(
            wuwa::apply(&i, &mut f, &review, Some(&pkg)),
            Err(Error::Release(_))
        ));
        pkg.assets.insert(name.into(), b"modified");
        assert!(matches!(
            wuwa::apply(&i, &mut f, &review, Some(&pkg)),
            Err(Error::Release(_))
        ));
        pkg.assets.insert(name.into(), bytes);
    }
    f.owner
        .installed
        .as_mut()
        .unwrap()
        .files
        .insert("dxgi.dll".into(), hash(b"foreign"));
    fs::write(f.bin.join("dxgi.dll"), "foreign").unwrap();
    assert!(matches!(
        wuwa::plan(&i, &f, Action::Migrate, Some(&pkg)),
        Err(Error::Blocked)
    ));
    assert_eq!(f.image()["version.dll"], before["version.dll"]);
    assert_eq!(f.image()["dxgi.dll"], b"foreign");
    assert!(f.history.is_empty());
}

#[test]
fn rechecks_owner_references_directory_revision_and_occupants() {
    if home::spawned() {
        return;
    }
    let idx = catalog(false, "windows-x86_64");
    let (mut f, i) = Fixture::new(&idx, Image::new());
    let pkg = package(&idx);
    let review = wuwa::plan(&i, &f, Action::Migrate, Some(&pkg)).unwrap();
    let before = f.image();
    let saved = f.owner.clone();
    for alter in [
        (|s: &mut Inventory| {
            s.users.insert("shared".into());
        }) as fn(&mut Inventory),
        |s| s.directory[1] ^= 1,
        |s| s.binding.push('x'),
        |s| s.generation += 1,
        |s| s.target.game = Game::Zzz,
        |s| s.target.library.push("other"),
        |s| s.compiler = hash(b"substitute"),
    ] {
        alter(&mut f.owner);
        assert!(wuwa::apply(&i, &mut f, &review, Some(&pkg)).is_err());
        f.owner = saved.clone();
    }
    fs::write(f.bin.join("dxgi.reshade.dll"), b"tool").unwrap();
    assert!(matches!(
        wuwa::apply(&i, &mut f, &review, Some(&pkg)),
        Err(Error::Blocked)
    ));
    assert_eq!(fs::read(f.bin.join("dxgi.reshade.dll")).unwrap(), b"tool");
    fs::remove_file(f.bin.join("dxgi.reshade.dll")).unwrap();
    assert_eq!(f.image(), before);
    fs::write(f.bin.join("version.dll"), b"foreign").unwrap();
    assert!(matches!(
        wuwa::apply(&i, &mut f, &review, Some(&pkg)),
        Err(Error::Stale)
    ));
    assert!(matches!(
        wuwa::plan(&i, &f, Action::Remove, None),
        Err(Error::Stale)
    ));
    assert_eq!(f.image()["version.dll"], b"foreign");
    assert!(f.history.is_empty());
    f.verify_preserved();
}

#[test]
fn interrupted_owner_blocks_reuse_and_lost_reply_is_not_replayed() {
    if home::spawned() {
        return;
    }
    let idx = catalog(false, "windows-x86_64");
    let pkg = package(&idx);
    let (mut f, i) = Fixture::new(&idx, Image::new());
    let before = f.image();
    let review = wuwa::plan(&i, &f, Action::Migrate, Some(&pkg)).unwrap();
    f.interrupt = true;
    assert!(matches!(
        wuwa::apply(&i, &mut f, &review, Some(&pkg)),
        Err(Error::RecoveryRequired)
    ));
    assert!(!f.bin.join("version.dll").exists());
    assert!(matches!(
        wuwa::plan(&i, &f, Action::Remove, None),
        Err(Error::RecoveryRequired)
    ));
    // Recovery belongs to the provider that retained the interrupted image.
    let saved = f.pending.take().unwrap();
    f.replace(&saved);
    f.interrupt = false;
    assert_eq!(f.image(), before);
    f.lost_reply = true;
    let approval = wuwa::plan(&i, &f, Action::Migrate, Some(&pkg)).unwrap();
    assert!(matches!(
        wuwa::apply(&i, &mut f, &approval, Some(&pkg)),
        Err(Error::RecoveryRequired)
    ));
    assert_eq!(&f.owner, approval.after());
    assert!(wuwa::apply(&i, &mut f, &approval, Some(&pkg)).is_err());
    assert_eq!(f.history, ["migrate"]);
    f.lost_reply = false;
    run(&mut f, &i, Action::Rollback, Some(&pkg));
    assert_eq!(f.image(), before);
}

#[test]
fn restored_files_alone_do_not_allow_reclamation_or_redelegation() {
    if home::spawned() {
        return;
    }
    let idx = catalog(false, "windows-x86_64");
    let pkg = package(&idx);
    let (mut f, i) = Fixture::new(&idx, Image::new());
    let approval = wuwa::plan(&i, &f, Action::Migrate, Some(&pkg)).unwrap();
    f.replace(&Image::new());
    assert!(matches!(
        i.plan(Intent::Reclaim {
            owner: wuwa::PROVIDER.into()
        }),
        Err(Error::HandoffRequired)
    ));
    assert!(
        i.plan(Intent::Delegate {
            owner: wuwa::PROVIDER.into()
        })
        .is_err()
    );
    assert!(matches!(
        wuwa::apply(&i, &mut f, &approval, Some(&pkg)),
        Err(Error::Stale)
    ));
    assert!(f.history.is_empty());
}

#[test]
fn a_receipt_without_the_corresponding_files_requires_recovery() {
    if home::spawned() {
        return;
    }
    struct Incomplete(Inventory);
    impl Transaction for Incomplete {
        fn inventory(&self) -> Result<Inventory> {
            Ok(self.0.clone())
        }
        fn publish(&mut self, plan: &Plan, _: Option<&Package<'_>>) -> Result<()> {
            self.0 = plan.after().clone();
            Ok(())
        }
    }
    let idx = catalog(false, "windows-x86_64");
    let (f, i) = Fixture::new(&idx, Image::new());
    let mut broken = Incomplete(f.owner.clone());
    let approval = wuwa::plan(&i, &broken, Action::Remove, None).unwrap();
    assert!(matches!(
        wuwa::apply(&i, &mut broken, &approval, None),
        Err(Error::RecoveryRequired)
    ));
    assert_eq!(f.image(), proxy());
}

#[test]
fn removal_preserves_originals_and_refuses_damage_or_shared_consumers() {
    if home::spawned() {
        return;
    }
    let idx = catalog(false, "windows-x86_64");
    let pkg = package(&idx);
    for migrate in [false, true] {
        let original = Image::from([
            (COMPILER.into(), b"game compiler".to_vec()),
            (SCHEMA.into(), ASSETS[4].1.to_vec()),
        ]);
        let (mut f, i) = Fixture::new(&idx, original.clone());
        if migrate {
            run(&mut f, &i, Action::Migrate, Some(&pkg));
        }
        let review = wuwa::plan(&i, &f, Action::Remove, None).unwrap();
        f.owner.users.insert("other".into());
        assert!(matches!(
            wuwa::apply(&i, &mut f, &review, None),
            Err(Error::Blocked)
        ));
        f.owner.users.remove("other");
        f.original.remove(COMPILER);
        assert!(matches!(
            wuwa::apply(&i, &mut f, &review, None),
            Err(Error::MissingOriginal)
        ));
        f.original = original.clone();
        fs::write(f.bin.join(COMPILER), b"game patch").unwrap();
        assert!(matches!(
            wuwa::apply(&i, &mut f, &review, None),
            Err(Error::Stale)
        ));
        assert_eq!(fs::read(f.bin.join(COMPILER)).unwrap(), b"game patch");
        fs::write(f.bin.join(COMPILER), b"inert compiler").unwrap();
        run(&mut f, &i, Action::Remove, None);
        assert_eq!(f.image(), original);
        assert!(matches!(
            i.plan(Intent::Reclaim {
                owner: wuwa::PROVIDER.into()
            }),
            Err(Error::HandoffRequired)
        ));
    }
}

#[test]
fn cannot_reconstruct_lost_rollback_authority_from_filenames() {
    if home::spawned() {
        return;
    }
    let idx = catalog(false, "windows-x86_64");
    let (mut f, i) = Fixture::new(&idx, Image::new());
    let pkg = package(&idx);
    run(&mut f, &i, Action::Migrate, Some(&pkg));
    let before = f.image();
    f.owner.installed.as_mut().unwrap().rollback = None;
    assert!(matches!(
        wuwa::plan(&i, &f, Action::Rollback, Some(&pkg)),
        Err(Error::Blocked)
    ));
    assert_eq!(f.image(), before);
    run(&mut f, &i, Action::Remove, None);
    assert!(f.image().is_empty());
}
