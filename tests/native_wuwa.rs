//! Synthetic launcher records and inert clients only. Signed files are opaque
//! data for the opt-in deployment tests. No process loads the copied modules.
#![cfg(any(windows, target_os = "linux"))]
#[cfg(target_os = "linux")]
#[path = "fixtures/prefix.rs"]
mod prefix;
#[cfg(windows)]
#[path = "fixtures/transfer.rs"]
mod transfer;
#[cfg(windows)]
use stagehand::backline::Environment;
#[path = "fixtures/home.rs"]
mod home;
use stagehand::{
    backline::{
        Deployment, Error, Game, Intent, Placement,
        RuntimeLayout::{self, Proxy, Standalone},
        Target,
    },
    discovery::{Sources, discover_guarded},
    game::{self, Operation, Owner, Selection},
    release::{Catalog, Product},
    wuwa::{
        PROVIDER,
        native::{self, Checkpoint, Outcome},
    },
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{self, Command},
};

const VERSION: &str = "26.1224.0";
const COMPILER: &str = "dxcompiler.dll";
const SCHEMA: &str = "overtone.settings.json";
const MIGRATE: Operation = Operation::MigrateLayout { layout: Standalone };
fn install(layout: RuntimeLayout) -> Operation {
    Operation::Install {
        release: VERSION.into(),
        layout,
    }
}
fn remove() -> Operation {
    Operation::Retire {
        product: PROVIDER.into(),
    }
}
fn scratch() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("target")
}
fn signed() -> PathBuf {
    let path = scratch().join("copy-review/signed");
    assert_eq!(
        path.canonicalize().unwrap(),
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .canonicalize()
            .unwrap()
            .join("target/copy-review/signed")
    );
    path
}
struct Lab {
    dir: tempfile::TempDir,
    store: Deployment,
    current: Selection,
    bin: PathBuf,
    sources: Sources,
}
impl Lab {
    fn new() -> Self {
        fs::create_dir_all(scratch()).unwrap();
        let dir = tempfile::Builder::new()
            .prefix("native-wuwa-")
            .tempdir_in(scratch())
            .unwrap();
        let base = dir.path();
        let root = base.join("Kuro/Wuthering Waves Game");
        let bin = root.join("Client/Binaries/Win64");
        let library = base.join("mods");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir(&library).unwrap();
        fs::write(library.join("archive.zip"), b"archive").unwrap();
        fs::write(library.join("profile"), b"profile").unwrap();
        fs::write(root.join("Wuthering Waves.exe"), b"starter").unwrap();
        fs::write(bin.join("Client-Win64-Shipping.exe"), b"client").unwrap();
        #[cfg(windows)]
        let sources = {
            let record = base.join("kuro.json");
            fs::write(
                &record,
                serde_json::json!({"path":root.parent()}).to_string(),
            )
            .unwrap();
            Sources {
                kuro: vec![record],
                ..Default::default()
            }
        };
        #[cfg(target_os = "linux")]
        let sources = Sources {
            manual: vec![root.clone()],
            ..Default::default()
        };
        let store = home::store();
        let survey = discover_guarded(&store, Game::Wuwa, &sources).unwrap();
        assert_eq!(survey.candidates.len(), 1);
        assert_eq!(survey.candidates[0].root, root.canonicalize().unwrap());
        assert_eq!(
            survey.candidates[0].bindings.as_deref(),
            Some([].as_slice())
        );
        let target = Target {
            game: Game::Wuwa,
            root,
            library,
            placement: Placement::GameLocal,
            #[cfg(windows)]
            environment: Environment::Windows,
            #[cfg(target_os = "linux")]
            environment: prefix::prefix(base, "pfx"),
        };
        let binding = store.review_registration(&target).unwrap();
        assert_eq!(
            binding.directory_identity,
            survey.candidates[0].directory_id
        );
        assert!(binding.prior_bindings.is_empty());
        assert!(matches!(
            store.register_reviewed(target.clone(), "unapproved"),
            Err(Error::Stale)
        ));
        let id = store
            .register_reviewed(target.clone(), &binding.revision)
            .unwrap()
            .id()
            .to_owned();
        let current = Selection {
            users: [(id.clone(), [PROVIDER.into()].into())].into(),
            id,
            target,
            owner: Owner::Backline,
        };
        Self {
            dir,
            store,
            current,
            bin,
            sources,
        }
    }
    fn stage(&self, op: &Operation) {
        native::stage(&self.store, &self.current, op, &signed()).unwrap()
    }
    fn approve(&self, op: Operation) -> Checkpoint {
        let review = game::plan(&self.store, &self.current, op).unwrap();
        let survey = discover_guarded(&self.store, Game::Wuwa, &self.sources).unwrap();
        assert_eq!(review.directory_identity, survey.candidates[0].directory_id);
        assert_eq!(
            survey.candidates[0].bindings.as_ref().unwrap(),
            &review.status.bindings
        );
        assert!(review.blockers.is_empty(), "{review:?}");
        let saved = native::checkpoint(&review).unwrap();
        let file = self.dir.path().join("approval.json");
        fs::write(&file, serde_json::to_vec(&saved).unwrap()).unwrap();
        serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
    }
    fn apply(&self, saved: &Checkpoint) -> Vec<String> {
        let mut order = vec![];
        let result = native::apply(&self.store, &self.current, saved, |p| {
            order.push(p.name.to_owned());
            true
        })
        .unwrap();
        assert_eq!(result, Outcome::Committed);
        assert_eq!(
            native::reconcile(&self.store, &self.current, saved).unwrap(),
            result
        );
        order
    }
    fn check_preserved_files(&self) {
        let target = &self.current.target;
        assert_eq!(
            fs::read(target.library.join("archive.zip")).unwrap(),
            b"archive"
        );
        assert_eq!(
            fs::read(target.library.join("profile")).unwrap(),
            b"profile"
        );
        assert_eq!(
            fs::read(target.root.join("Wuthering Waves.exe")).unwrap(),
            b"starter"
        );
        assert_eq!(
            fs::read(self.bin.join("Client-Win64-Shipping.exe")).unwrap(),
            b"client"
        );
    }

    fn preserved(&self) {
        self.check_preserved_files();
        self.store
            .target(&self.current.id)
            .unwrap()
            .unregister()
            .unwrap();
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires detached signed WuWa import in target/copy-review/signed"]
fn signed_manual_play_on_fresh_standalone_holds_until_resolved() {
    use stagehand::backline::{Activity, Edit, GraphicsSelection};
    if home::spawned() {
        return;
    }
    let options = ["-krqlv=sd".into()];
    let saved = home::root().join("manual-play.json");
    if saved.try_exists().unwrap() {
        // A new host process can only use the binding and session it saved.
        let (id, session): (String, String) =
            serde_json::from_slice(&fs::read(saved).unwrap()).unwrap();
        let reopened = home::store().target(&id).unwrap();
        assert!(matches!(
            reopened.observe_with_snapshot("wrong-session"),
            Err(Error::Stale)
        ));
        let (activity, snapshot) = reopened.observe_with_snapshot(&session).unwrap();
        assert_eq!(activity, Activity::Unknown);
        assert!(reopened.status(&snapshot).unwrap().hold_revision.is_some());
        assert!(reopened.plan(Intent::Remove).is_err());
        assert!(reopened.review_external_current(&options).is_err());
        return;
    }
    let lab = Lab::new();
    let target = lab.store.target(&lab.current.id).unwrap();
    assert!(lab.current.target.supports_external_current());
    let settings = target.settings(Edit::Paths).unwrap();
    target.configure(settings.edit, &settings.revision).unwrap();
    let fresh = Operation::install(VERSION);
    lab.stage(&fresh);
    lab.apply(&lab.approve(fresh));

    let ready = game::plan(&lab.store, &lab.current, Operation::Repair).unwrap();
    native::checkpoint(&ready).unwrap();
    let preview = ready.deployment.unwrap();
    assert!(!preview.changed && ready.status.rollback_release.is_none());
    let route = target.preflight_external(&options).unwrap();
    let play = target.review_external_current(&options).unwrap();
    assert_eq!(play.preflight, route);
    assert_eq!(Some(&play.release), ready.status.release.as_ref());
    assert_eq!(play.deployment_revision, preview.revision);
    assert_eq!(play.generation, ready.status.generation);
    assert_eq!(
        play.preflight.graphics,
        GraphicsSelection::ImplicitUnconfirmed
    );
    assert!(target.preflight(&options).is_err());
    let hold = target.prepare_external_current(&play).unwrap();
    assert!(
        target
            .begin_external_current(&hold.token, &["-dx12".into(), "-krqlv=sd".into()])
            .is_err()
    );
    // The test controls the sole dispatcher and did not ask for a start.
    target.cancel(&hold.token).unwrap();

    let next = target.review_external_current(&options).unwrap();
    assert_eq!(next, play);
    let hold = target.prepare_external_current(&next).unwrap();
    let sent = target
        .begin_external_current(&hold.token, &options)
        .unwrap();
    assert!(
        target
            .begin_external_current(&hold.token, &options)
            .is_err()
    );
    fs::write(
        saved,
        serde_json::to_vec(&(&lab.current.id, &sent.session)).unwrap(),
    )
    .unwrap();
    // No launcher or client runs. An empty first poll cannot release the hold.
    let (activity, snapshot) = target.observe_with_snapshot(&sent.session).unwrap();
    assert_eq!(activity, Activity::Unknown);
    let status = target.status(&snapshot).unwrap();
    assert_eq!(status.generation, next.generation);
    home::run_in(&home::root());
    // Only the inert host can establish that no delayed starts remain.
    assert!(matches!(
        target.reconcile_cancelled(&next.revision),
        Err(Error::Stale)
    ));
    target
        .reconcile_cancelled(&status.hold_revision.unwrap())
        .unwrap();
    lab.apply(&lab.approve(remove()));
    lab.preserved();
}

#[test]
fn replaced_directory_requires_separate_retirement_and_registration_reviews() {
    use serde_json::{Value, json};
    use stagehand::backline::DirectoryState;
    use std::{io::Write, process::Stdio};
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    let current = &lab.current;
    let install = lab.store.target(&current.id).unwrap();
    let original = game::inspect(&lab.store, current)
        .unwrap()
        .directory_identity;
    let api = |mut request: Value| {
        request["version"] = json!(1);
        request["store"] = json!(home::root().join("backline"));
        let mut child = Command::new(env!("CARGO_BIN_EXE_stagehand"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(request.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), response.get("result").is_some());
        response
    };
    let old = lab.bin.with_file_name("original");
    fs::rename(&lab.bin, &old).unwrap();
    let missing = game::retirement(&lab.store, &current.id).unwrap();
    assert_eq!(missing.state, DirectoryState::Missing);
    assert!(!missing.ready);
    fs::create_dir(&lab.bin).unwrap();
    fs::write(lab.bin.join("Client-Win64-Shipping.exe"), b"replacement").unwrap();
    fs::write(lab.bin.join(COMPILER), b"other compiler").unwrap();
    let refused =
        api(json!({"command":"review","selection":current,"operation":Operation::Inspect}));
    assert_eq!(refused["error"], "replacement_review_required");
    assert_eq!(refused["next_step"], "review_retirement");
    let review = api(json!({"command":"retirement","id":current.id}));
    let review = &review["result"];
    assert_eq!(review["state"], "replaced");
    assert_eq!(review["directory_identity"], json!(original));
    assert_eq!(review["ready"], true);
    assert!(matches!(
        lab.store.register(current.target.clone()),
        Err(Error::Replacement)
    ));
    assert!(matches!(
        install.retire(&missing.revision),
        Err(Error::Stale)
    ));
    let approved = review["revision"].as_str().unwrap();
    install.retire(approved).unwrap();
    assert_eq!(
        game::retirement(&lab.store, &current.id)
            .unwrap()
            .retired_revision
            .as_deref(),
        Some(approved)
    );
    assert!(matches!(
        game::inspect(&lab.store, current),
        Err(Error::Quarantined)
    ));
    assert!(matches!(
        lab.store.register(current.target.clone()),
        Err(Error::Replacement)
    ));
    let registration = lab.store.review_registration(&current.target).unwrap();
    assert_eq!(
        registration.prior_bindings,
        std::slice::from_ref(&current.id)
    );
    assert_eq!(
        json!(registration.directory_identity),
        review["observed_identity"]
    );
    assert!(matches!(
        lab.store
            .register_reviewed(current.target.clone(), approved),
        Err(Error::Stale)
    ));
    let replacement = lab
        .store
        .register_reviewed(current.target.clone(), &registration.revision)
        .unwrap();
    assert_ne!(replacement.id(), current.id);
    replacement.unregister().unwrap();
    assert_eq!(fs::read(lab.bin.join(COMPILER)).unwrap(), b"other compiler");
    fs::rename(&lab.bin, lab.bin.with_file_name("replacement")).unwrap();
    fs::rename(old, &lab.bin).unwrap();
    let returned = game::retirement(&lab.store, &current.id).unwrap();
    assert!(returned.can_reactivate);
    install.reactivate(&returned.revision).unwrap();
    assert_eq!(
        game::inspect(&lab.store, current)
            .unwrap()
            .directory_identity,
        original
    );
    lab.preserved();
}

#[test]
fn a_private_store_cannot_hide_wuwa_from_the_owner() {
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    let private = Deployment::open(lab.dir.path().join("unshared")).unwrap();
    let Err(error) = private.register(lab.current.target.clone()) else {
        panic!("split ownership")
    };
    assert!(matches!(error, Error::SharedStoreRequired));
    assert_eq!(
        game::next_step(&error),
        Some(game::NextStep::CheckSharedStore)
    );
    lab.preserved();
}

#[test]
fn rejected_import_leaves_registration_and_original_untouched() {
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    fs::write(lab.bin.join(COMPILER), b"original").unwrap();
    let before = game::inspect(&lab.store, &lab.current).unwrap();
    let import = lab.dir.path().join("import");
    fs::create_dir(&import).unwrap();
    fs::write(import.join("index.toml"), b"format=1").unwrap();
    fs::write(import.join("index.toml.sig"), "00".repeat(64)).unwrap();
    assert!(native::stage(&lab.store, &lab.current, &install(Standalone), &import).is_err());
    assert!(game::plan(&lab.store, &lab.current, install(Standalone)).is_err());
    assert_eq!(
        before.revision,
        game::inspect(&lab.store, &lab.current).unwrap().revision
    );
    assert_eq!(fs::read(lab.bin.join(COMPILER)).unwrap(), b"original");
}

#[test]
fn no_ownership_from_registration_or_delegation() {
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    let review = game::inspect(&lab.store, &lab.current).unwrap();
    assert_eq!(review.supported_layouts, &[Proxy, Standalone]);
    assert!(native::checkpoint(&review).is_err());
    let request: Operation =
        serde_json::from_str(r#"{"action":"migrate_layout","layout":"standalone"}"#).unwrap();
    assert!(matches!(
        native::stage(&lab.store, &lab.current, &request, lab.dir.path()),
        Err(Error::Blocked)
    ));
    let mut shared = lab.current.clone();
    shared
        .users
        .get_mut(&shared.id)
        .unwrap()
        .insert("another".into());
    assert!(matches!(
        native::stage(&lab.store, &shared, &install(Proxy), lab.dir.path()),
        Err(Error::Blocked)
    ));
    let target = lab.store.target(&lab.current.id).unwrap();
    target
        .plan(Intent::Delegate {
            owner: PROVIDER.into(),
        })
        .unwrap()
        .apply(&target)
        .unwrap();
    let delegated = game::plan(&lab.store, &lab.current, install(Standalone)).unwrap();
    assert!(delegated.deployment.is_none());
    assert!(matches!(
        native::checkpoint(&delegated),
        Err(Error::Blocked)
    ));
    assert!(matches!(
        native::stage(&lab.store, &lab.current, &install(Proxy), lab.dir.path()),
        Err(Error::Blocked)
    ));
    assert_eq!(fs::read_dir(lab.bin).unwrap().count(), 1);
}

#[test]
#[ignore = "requires detached signed WuWa import in target/copy-review/signed"]
fn signed_cycle() {
    if home::spawned() {
        return;
    }
    const CHILD: &str = "STAGEHAND_NATIVE_WUWA_STOP";
    if let Ok(stop) = std::env::var(CHILD) {
        let base = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(base.parent().unwrap(), scratch().canonicalize().unwrap());
        assert!(
            base.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("native-wuwa-")
        );
        let current: Selection =
            serde_json::from_slice(&fs::read("selection.json").unwrap()).unwrap();
        assert_eq!(
            current.target.root.canonicalize().unwrap(),
            base.join("Kuro/Wuthering Waves Game")
        );
        let saved = serde_json::from_slice(&fs::read("approval.json").unwrap()).unwrap();
        let store = home::store();
        native::apply(&store, &current, &saved, |progress| {
            if progress.completed == 1 && stop == "interrupted" {
                process::exit(42);
            }
            true
        })
        .unwrap();
        process::exit(43);
    }
    let lab = Lab::new();
    let (store, current) = (&lab.store, &lab.current);
    fs::write(lab.bin.join(COMPILER), b"displaced").unwrap();
    lab.stage(&install(Proxy));
    lab.apply(&lab.approve(install(Proxy)));
    let proxy = game::inspect(store, current).unwrap().inspection;
    assert_eq!(proxy.slots.iter().filter(|s| s.owned).count(), 5);
    assert!(game::plan(store, current, Operation::install(VERSION)).is_err());
    let keep = game::plan(
        store,
        current,
        Operation::Ensure {
            release: VERSION.into(),
        },
    )
    .unwrap();
    let preview = keep.deployment.unwrap();
    assert_eq!(preview.layout, Some(Proxy));
    assert!(!preview.changed);
    assert!(game::plan(store, current, MIGRATE).is_err());
    lab.stage(&MIGRATE);
    let saved = lab.approve(MIGRATE);
    let mut altered = serde_json::to_value(&saved).unwrap();
    altered["files"]["d3d12.dll"] = "00".repeat(32).into();
    let altered = serde_json::from_value(altered).unwrap();
    assert!(matches!(
        native::apply(store, current, &altered, |_| panic!()),
        Err(Error::Stale)
    ));
    let mut shared = current.clone();
    shared
        .users
        .get_mut(&shared.id)
        .unwrap()
        .insert("other".into());
    assert!(
        game::plan(store, &shared, MIGRATE)
            .unwrap()
            .blockers
            .contains(&game::Blocker::SharedBinding)
    );
    assert!(native::apply(store, &shared, &saved, |_| panic!()).is_err());
    let stub = fs::read(lab.bin.join("d3d12.dll")).unwrap();
    fs::write(lab.bin.join("d3d12.dll"), b"drift").unwrap();
    assert!(native::apply(store, current, &saved, |_| panic!()).is_err());
    assert!(native::reconcile(store, current, &saved).is_err());
    fs::write(lab.bin.join("d3d12.dll"), &stub).unwrap();
    let mut order = vec![];
    assert!(matches!(
        native::apply(store, current, &saved, |p| {
            order.push(p.name.to_owned());
            p.completed < 2
        }),
        Err(Error::Cancelled)
    ));
    assert_eq!(order, ["version.dll", "dxgi.dll", "d3d12.dll"]);
    assert_eq!(
        native::reconcile(store, current, &saved).unwrap(),
        Outcome::Unchanged
    );
    fs::write(
        lab.dir.path().join("selection.json"),
        serde_json::to_vec(current).unwrap(),
    )
    .unwrap();
    let run = |stop| {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "signed_cycle", "--ignored", "--nocapture"])
            .current_dir(lab.dir.path())
            .env(CHILD, stop)
            .status()
            .unwrap()
            .code()
    };
    // Both are valid approvals for the same binding, files and generation.
    // Only the migration revision belongs to the interrupted journal.
    let other = lab.approve(remove());
    let interrupted = lab.approve(MIGRATE);
    assert_eq!(run("interrupted"), Some(42));
    assert!(!lab.bin.join("version.dll").exists());
    let target = store.target(&current.id).unwrap();
    let pending = target.pending_deployment().unwrap().unwrap();
    assert_eq!(pending.target.as_deref(), Some(current.id.as_str()));
    let saved = serde_json::to_value(&interrupted).unwrap();
    assert_eq!(
        serde_json::json!(pending.directory_identity),
        saved["directory"]
    );
    assert_eq!(pending.revision.as_deref().unwrap(), saved["deployment"]);
    assert!(matches!(
        native::recover(store, current, &other),
        Err(Error::Stale)
    ));
    assert!(matches!(
        target.recover_revision(saved["review"].as_str().unwrap()),
        Err(Error::Stale)
    ));
    assert!(!lab.bin.join("version.dll").exists());
    assert_eq!(
        native::reconcile(store, current, &interrupted).unwrap(),
        Outcome::RecoveryRequired
    );
    assert!(native::recover(store, &shared, &interrupted).is_err());
    native::recover(store, current, &interrupted).unwrap();
    assert!(target.pending_deployment().unwrap().is_none());
    assert!(matches!(
        target.recover_revision(pending.revision.as_deref().unwrap()),
        Err(Error::Stale)
    ));
    let committed = lab.approve(MIGRATE);
    assert_eq!(run("committed"), Some(43));
    assert_eq!(
        native::reconcile(store, current, &committed).unwrap(),
        Outcome::Committed
    );
    assert!(native::apply(store, current, &committed, |_| panic!()).is_err());
    assert!(!lab.bin.join("version.dll").exists() && !lab.bin.join("dxgi.dll").exists());
    let runtime = lab.bin.join("d3d12.dll");
    assert_eq!(
        fs::read(&runtime).unwrap(),
        fs::read(signed().join("overtone-d3d12-runtime.dll")).unwrap()
    );
    let ensure = Operation::Ensure {
        release: VERSION.into(),
    };
    let noop = lab.approve(ensure);
    assert_eq!(
        native::apply(store, current, &noop, |_| panic!()).unwrap(),
        Outcome::Unchanged
    );
    assert!(
        native::stage(
            store,
            current,
            &Operation::Ensure {
                release: "26.1223.0".into()
            },
            &signed()
        )
        .is_err()
    );
    assert_eq!(
        native::reconcile(store, current, &committed).unwrap(),
        Outcome::Committed
    );
    fs::remove_file(&runtime).unwrap();
    assert!(native::reconcile(store, current, &committed).is_err());
    lab.apply(&lab.approve(Operation::Repair));
    assert_eq!(
        game::inspect(store, current)
            .unwrap()
            .status
            .rollback_release
            .as_deref(),
        Some(VERSION)
    );
    lab.stage(&Operation::RollbackLayout);
    assert_eq!(
        lab.apply(&lab.approve(Operation::RollbackLayout)),
        ["d3d12.dll", "dxgi.dll", "version.dll"]
    );
    assert_eq!(
        serde_json::to_value(game::inspect(store, current).unwrap().inspection).unwrap(),
        serde_json::to_value(proxy).unwrap()
    );
    lab.apply(&lab.approve(remove()));
    assert_eq!(fs::read(lab.bin.join(COMPILER)).unwrap(), b"displaced");
    assert_eq!(fs::read_dir(&lab.bin).unwrap().count(), 2);
    lab.preserved();
}

#[test]
#[ignore = "requires detached signed WuWa import in target/copy-review/signed"]
fn signed_complete_legacy_backline_receipt_migrates_and_removes() {
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    let import = signed();
    let catalog = Catalog::verify(
        &fs::read(import.join("index.toml")).unwrap(),
        &fs::read_to_string(import.join("index.toml.sig")).unwrap(),
        &[],
    )
    .unwrap();
    let row = catalog
        .select(&[Product::Runtime], "windows-x86_64", &Default::default())
        .unwrap()[0];
    assert_eq!(row.version, VERSION);
    // Only the fixture creates a genuine format 1 receipt with Backline's
    // original default. No legacy owner or delegation is taken over.
    let resolved = lab.store.resolve(Game::Wuwa, VERSION, &import).unwrap();
    assert_eq!(
        lab.store.stage(Game::Wuwa, VERSION, &import).unwrap(),
        resolved
    );
    let target = lab.store.target(&lab.current.id).unwrap();
    fs::write(lab.bin.join(COMPILER), b"original").unwrap();
    target
        .plan(Intent::Ensure {
            release: row.version.clone(),
        })
        .unwrap()
        .apply(&target)
        .unwrap();
    lab.stage(&MIGRATE);
    assert_eq!(
        lab.apply(&lab.approve(MIGRATE)),
        ["version.dll", "dxgi.dll", "d3d12.dll"]
    );
    lab.apply(&lab.approve(remove()));
    assert_eq!(fs::read(lab.bin.join(COMPILER)).unwrap(), b"original");
    assert_eq!(fs::read_dir(&lab.bin).unwrap().count(), 2);
    lab.preserved();
}

#[test]
#[ignore = "requires detached signed WuWa import in target/copy-review/signed"]
fn signed_fresh_standalone_borrows_support() {
    use stagehand::products::{Bin, Request, Runtime};
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    for name in [COMPILER, SCHEMA] {
        fs::copy(signed().join(name), lab.bin.join(name)).unwrap();
    }
    let products = Bin::create(&lab.dir.path().join("products")).unwrap();
    let stamp = products
        .accept(
            &fs::read(signed().join("index.toml")).unwrap(),
            &fs::read_to_string(signed().join("index.toml.sig")).unwrap(),
            &[],
        )
        .unwrap();
    let selection = Request {
        priority: vec![Product::Runtime],
        runtime: Some(Runtime::fresh(lab.current.target.game)),
        ..Default::default()
    };
    let store = Some(&lab.store);
    let suite = Request {
        priority: vec![Product::Runtime, Product::Timbre, Product::Mcp],
        runtime: selection.runtime,
        ..Default::default()
    };
    let all = products.resolve_set(&suite, store).unwrap();
    assert_eq!(all.missing_installers, [Product::Timbre, Product::Mcp]);
    assert_eq!(all.runtime.as_ref().unwrap().version(), VERSION);
    assert!(all.installers.iter().all(|i| i.version == VERSION));
    assert!(
        products
            .stage_set(
                &suite,
                store,
                &all.revision,
                &signed(),
                &Default::default(),
                |_, _| panic!()
            )
            .is_err()
    );
    assert!(products.inspect().unwrap().active.is_none());
    let plan = products.resolve_set(&selection, store).unwrap();
    assert_eq!(plan.stamp, stamp);
    assert_ne!(plan.revision, all.revision);
    assert_eq!(plan.missing_runtime.len(), 3);
    assert_eq!(plan.runtime.as_ref().unwrap().layout(), Some(Standalone));
    let stage = |import: &Path| {
        products.stage_set(
            &selection,
            store,
            &plan.revision,
            import,
            &Default::default(),
            |_, _| panic!(),
        )
    };
    let runtime_review =
        |id: &str| products.review_runtime(&selection, &lab.store, id, &lab.current);
    assert!(runtime_review(&plan.revision).is_err());
    let staged = stage(&signed()).unwrap();
    assert_eq!(staged.runtime.as_ref().unwrap().version(), VERSION);
    assert!(
        products
            .resolve_set(&selection, store)
            .unwrap()
            .missing_runtime
            .is_empty()
    );
    assert_eq!(stage(Path::new("")).unwrap().runtime, staged.runtime);
    assert!(!lab.bin.join("d3d12.dll").exists());
    assert!(runtime_review(&all.revision).is_err());
    assert!(matches!(
        products.review_runtime(&suite, &lab.store, &all.revision, &lab.current),
        Err(stagehand::products::Error::Stale)
    ));
    fs::write(lab.bin.join("dxgi.dll"), b"foreign").unwrap();
    let blocked = runtime_review(&plan.revision).unwrap();
    assert!(native::checkpoint(&blocked).is_err());
    fs::remove_file(lab.bin.join("dxgi.dll")).unwrap();
    let request: Operation = serde_json::from_value(serde_json::json!({
        "action":"install", "release": VERSION
    }))
    .unwrap();
    let reviewed = runtime_review(&plan.revision).unwrap();
    assert_eq!(
        reviewed.deployment.as_ref().unwrap().layout,
        Some(Standalone)
    );
    assert_eq!(
        reviewed.revision,
        game::plan(&lab.store, &lab.current, request)
            .unwrap()
            .revision
    );
    game::recheck(
        &lab.store,
        &lab.current,
        install(Standalone),
        &reviewed.revision,
    )
    .unwrap();
    lab.apply(&native::checkpoint(&reviewed).unwrap());
    assert!(runtime_review(&plan.revision).is_err());
    let update = Request {
        installed: [(
            Product::Runtime,
            stagehand::release::Installed::Release {
                version: VERSION.into(),
            },
        )]
        .into(),
        priority: vec![Product::Runtime],
        runtime: selection.runtime,
        ..Default::default()
    };
    let refresh = products.resolve_set(&update, store).unwrap();
    let existing = products
        .review_runtime(&update, &lab.store, &refresh.revision, &lab.current)
        .unwrap();
    assert!(matches!(existing.operation, Operation::Ensure { .. }));
    assert!(!existing.deployment.unwrap().changed);
    let switch = Request {
        runtime: Some(Runtime {
            game: Game::Wuwa,
            layout: Proxy,
        }),
        ..update
    };
    let other = products.resolve_set(&switch, store).unwrap();
    products
        .stage_set(
            &switch,
            store,
            &other.revision,
            &signed(),
            &Default::default(),
            |_, _| panic!(),
        )
        .unwrap();
    assert!(matches!(
        products.review_runtime(&switch, &lab.store, &other.revision, &lab.current),
        Err(stagehand::products::Error::Stale)
    ));
    drop(products);
    assert_eq!(
        fs::read(lab.bin.join("d3d12.dll")).unwrap(),
        fs::read(signed().join("overtone-d3d12-runtime.dll")).unwrap()
    );
    assert!(!lab.bin.join("version.dll").exists() && !lab.bin.join("dxgi.dll").exists());
    assert!(game::plan(&lab.store, &lab.current, Operation::RollbackLayout).is_err());
    lab.apply(&lab.approve(remove()));
    for name in [COMPILER, SCHEMA] {
        assert_eq!(
            fs::read(lab.bin.join(name)).unwrap(),
            fs::read(signed().join(name)).unwrap()
        );
    }
    assert_eq!(fs::read_dir(&lab.bin).unwrap().count(), 3);
    lab.preserved();
}
