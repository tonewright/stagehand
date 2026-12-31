//! Synthetic launcher records and inert clients only. Signed files are opaque
//! data for the opt-in deployment tests. No process loads the copied modules.
#![cfg(any(windows, target_os = "linux"))]
#[cfg(target_os = "linux")]
#[path = "fixtures/prefix.rs"]
mod prefix;
#[cfg(windows)]
use stagehand::backline::{Environment, Intent};
#[path = "fixtures/home.rs"]
mod home;
use stagehand::{
    backline::{Deployment, Error, Game, Placement, RuntimeLayout::Standalone, Target},
    discovery::{Sources, discover_guarded},
    game::{self, Operation, Owner, Selection},
    native::{self, Checkpoint, Outcome, PROVIDER},
    release::Product,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const VERSION: &str = "26.1224.0";
const COMPILER: &str = "dxcompiler.dll";
const SCHEMA: &str = "overtone.settings.json";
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
    #[cfg(windows)]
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
        assert!(reopened.review_external_play(&options).is_err());
        return;
    }
    let lab = Lab::new();
    let target = lab.store.target(&lab.current.id).unwrap();
    assert!(lab.current.target.supports_external_play());
    let settings = target.settings(Edit::Paths).unwrap();
    target.configure(settings.edit, &settings.revision).unwrap();
    let fresh = Operation::install(VERSION);
    lab.stage(&fresh);
    lab.apply(&lab.approve(fresh));

    let ready = game::plan(&lab.store, &lab.current, Operation::Repair).unwrap();
    native::checkpoint(&ready).unwrap();
    let preview = ready.deployment.unwrap();
    assert!(!preview.changed);
    let route = target.preflight_external(&options).unwrap();
    let play = target.review_external_play(&options).unwrap();
    assert_eq!(play.preflight, route);
    assert_eq!(Some(&play.release), ready.status.release.as_ref());
    assert_eq!(play.deployment_revision, preview.revision);
    assert_eq!(play.generation, ready.status.generation);
    assert_eq!(
        play.preflight.graphics,
        GraphicsSelection::ImplicitUnconfirmed
    );
    assert!(target.preflight(&options).is_err());
    let hold = target.prepare_external_play(&play).unwrap();
    assert!(
        target
            .begin_external_play(&hold.token, &["-dx12".into(), "-krqlv=sd".into()])
            .is_err()
    );
    // The test controls the sole dispatcher and did not ask for a start.
    target.cancel(&hold.token).unwrap();

    let next = target.review_external_play(&options).unwrap();
    assert_eq!(next, play);
    let hold = target.prepare_external_play(&next).unwrap();
    let sent = target.begin_external_play(&hold.token, &options).unwrap();
    assert!(target.begin_external_play(&hold.token, &options).is_err());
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
    assert!(
        native::stage(
            &lab.store,
            &lab.current,
            &Operation::install(VERSION),
            &import
        )
        .is_err()
    );
    assert!(game::plan(&lab.store, &lab.current, Operation::install(VERSION)).is_err());
    assert_eq!(
        before.revision,
        game::inspect(&lab.store, &lab.current).unwrap().revision
    );
    assert_eq!(fs::read(lab.bin.join(COMPILER)).unwrap(), b"original");
}

#[test]
fn registration_and_shared_use_do_not_authorize_deployment() {
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    let review = game::inspect(&lab.store, &lab.current).unwrap();
    assert!(review.supports_standalone);
    assert!(native::checkpoint(&review).is_err());
    let mut shared = lab.current.clone();
    shared
        .users
        .get_mut(&shared.id)
        .unwrap()
        .insert("another".into());
    assert!(matches!(
        native::stage(
            &lab.store,
            &shared,
            &Operation::install(VERSION),
            lab.dir.path()
        ),
        Err(Error::Blocked)
    ));
    lab.preserved();
}

#[test]
fn unsupported_prior_state_is_preserved_and_refused() {
    use serde_json::{Value, json};
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    // The first 64 characters are the directory key. The rest is the binding epoch.
    let path = home::root()
        .join("backline")
        .join(format!("{}.json", &lab.current.id[..64]));
    let original: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    fs::write(lab.bin.join("d3d12.dll"), b"previous").unwrap();
    for legacy in [
        json!({"current":{"layout":"proxy"}}),
        json!({"current":{"external":"overtone"}}),
        json!({"current":{"addons":{"dxgi":"relocated"}}}),
        json!({"current":{"rollback":{}}}),
        json!({"handoff":"outstanding"}),
        json!({"pending":{"handoff":"outstanding"}}),
    ] {
        let mut record = original.clone();
        if let Some(fields) = legacy.get("current") {
            record["current"]
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
        } else {
            record
                .as_object_mut()
                .unwrap()
                .extend(legacy.as_object().unwrap().clone());
        }
        let bytes = serde_json::to_vec(&record).unwrap();
        fs::write(&path, &bytes).unwrap();
        let store = home::store();
        assert!(matches!(
            game::inspect(&store, &lab.current),
            Err(Error::Record)
        ));
        assert!(store.review_registration(&lab.current.target).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read(lab.bin.join("d3d12.dll")).unwrap(), b"previous");
        lab.check_preserved_files();
    }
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
        runtime: selection.runtime.clone(),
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
    fs::write(lab.bin.join("d3d11.dll"), b"foreign").unwrap();
    let blocked = runtime_review(&plan.revision).unwrap();
    assert!(native::checkpoint(&blocked).is_err());
    fs::remove_file(lab.bin.join("d3d11.dll")).unwrap();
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
        Operation::install(VERSION),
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
        runtime: selection.runtime.clone(),
        ..Default::default()
    };
    let refresh = products.resolve_set(&update, store).unwrap();
    let existing = products
        .review_runtime(&update, &lab.store, &refresh.revision, &lab.current)
        .unwrap();
    assert!(matches!(existing.operation, Operation::Ensure { .. }));
    assert!(!existing.deployment.unwrap().changed);
    drop(products);
    assert_eq!(
        fs::read(lab.bin.join("d3d12.dll")).unwrap(),
        fs::read(signed().join("overtone-d3d12-runtime.dll")).unwrap()
    );
    assert!(!lab.bin.join("version.dll").exists() && !lab.bin.join("dxgi.dll").exists());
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
