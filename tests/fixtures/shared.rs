//! Same user store, independent approved bindings. Synthetic clients only.
use super::*;
#[path = "development.rs"]
mod development;
use stagehand::{
    native::{self, Outcome},
    products::{self, Bin, Inventory, Platform, Request, Runtime, SetAction},
    release::Product,
    removal,
};

struct Fixture;
impl Platform for Fixture {
    fn inspect(&mut self) -> std::result::Result<Inventory, products::Error> {
        Ok(Inventory {
            target: "fixture".into(),
            revision: "idle".into(),
            timbre: None,
            library: Default::default(),
            remaining: Default::default(),
            cleanup: None,
        })
    }
    fn trusted(&mut self, _: Product, _: &Path) -> bool {
        panic!("runtime only")
    }
}

const INTERRUPTED: i32 = 42;
const STOP: &str = "STAGEHAND_STOP_INSTALL";

#[test]
#[ignore = "requires detached signed import in target/copy-review/signed"]
fn signed_retire_wuwa_then_zzz() {
    retire_both([Game::Wuwa, Game::Zzz]);
}

#[test]
#[ignore = "requires detached signed import in target/copy-review/signed"]
fn signed_retire_zzz_then_wuwa() {
    retire_both([Game::Zzz, Game::Wuwa]);
}

fn retire_both(order: [Game; 2]) {
    if home::spawned() {
        return;
    }
    let store = home::store();
    let base = home::root();
    let pending = base.join("first-removal");
    if !pending.exists() {
        let import = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/copy-review/signed");
        let mut request = removal::Request {
            product: native::PROVIDER.into(),
            scope: removal::Scope::Games,
            games: Vec::new(),
        };
        for game in order {
            let (selection, bin) = signed_binding(&store, game);
            fs::write(bin.join("dxcompiler.dll"), b"original").unwrap();
            let install = Operation::install("26.1224.0");
            native::stage(&store, &selection, &install, &import).unwrap();
            let review = plan(&store, &selection, install).unwrap();
            let saved = native::checkpoint(&review).unwrap();
            native::apply(&store, &selection, &saved, |_| true).unwrap();
            request.games.push(selection);
        }
        let first = &request.games[0];
        let revision = removal::review(&store, &request).unwrap().revision.unwrap();
        let report = removal::recheck(&store, &request, &revision).unwrap();
        let saved = native::checkpoint(report.reviewed(&first.id).unwrap()).unwrap();
        assert!(matches!(
            request.after_retirement(&store, &first.id, &saved),
            Err(Error::Stale)
        ));
        fs::write(
            &pending,
            serde_json::to_vec(&(&request, &revision, &saved)).unwrap(),
        )
        .unwrap();
        // Lose the reply. The next process must establish what committed.
        native::apply(&store, first, &saved, |_| true).unwrap();
        home::run_in(&base);
        return;
    }

    let (all, prior, saved): (removal::Request, String, native::Checkpoint) =
        serde_json::from_slice(&fs::read(pending).unwrap()).unwrap();
    let first = &all.games[0];
    let second = &all.games[1];
    assert!(matches!(
        removal::recheck(&store, &all, &prior),
        Err(Error::Stale)
    ));
    assert!(all.after_retirement(&store, &second.id, &saved).is_err());
    let next = all.after_retirement(&store, &first.id, &saved).unwrap();
    assert_eq!(next.games.len(), 1);
    let report = removal::review(&store, &next).unwrap();
    let approved = report.revision.unwrap();
    let directory = |s: &Selection| {
        let description = s.target.game.description().unwrap();
        s.target
            .root
            .join(description.path(Entry::Client))
            .parent()
            .unwrap()
            .to_owned()
    };
    let runtime = directory(second).join("d3d12.dll");
    let bytes = fs::read(&runtime).unwrap();
    fs::write(&runtime, b"other writer").unwrap();
    assert!(matches!(
        removal::recheck(&store, &next, &approved),
        Err(Error::Stale)
    ));
    assert!(
        removal::review(&store, &next)
            .unwrap()
            .reviewed(&second.id)
            .is_err()
    );
    assert_eq!(fs::read(&runtime).unwrap(), b"other writer");
    fs::write(&runtime, bytes).unwrap();
    let approved = removal::review(&store, &next).unwrap().revision.unwrap();
    let fresh = removal::recheck(&store, &next, &approved).unwrap();
    let last = native::checkpoint(fresh.reviewed(&second.id).unwrap()).unwrap();
    native::apply(&store, second, &last, |_| true).unwrap();
    assert!(
        next.after_retirement(&store, &second.id, &last)
            .unwrap()
            .games
            .is_empty()
    );
    for selection in &all.games {
        let bin = directory(selection);
        assert!(!bin.join("d3d12.dll").exists());
        assert_eq!(fs::read(bin.join("dxcompiler.dll")).unwrap(), b"original");
        assert_eq!(
            fs::read(selection.target.library.join("archive.zip")).unwrap(),
            b"archive"
        );
        assert!(inspect(&store, selection).unwrap().status.release.is_none());
    }
}

#[test]
#[ignore = "requires detached signed import in target/copy-review/signed"]
fn signed_native_install_repair_and_retirement() {
    if home::spawned() {
        return;
    }
    let base = home::root();
    if std::env::var_os(STOP).is_some() {
        let id = fs::read_to_string(base.join("binding")).unwrap();
        let selection = native::Bindings::open_user()
            .unwrap()
            .open_binding(&id)
            .unwrap()
            .into_selection();
        let saved = serde_json::from_slice(&fs::read(base.join("checkpoint")).unwrap()).unwrap();
        assert_eq!(
            selection.target.root,
            base.join(format!("{:?}", selection.target.game))
                .join("root")
        );
        native::apply(&home::store(), &selection, &saved, |progress| {
            if progress.completed == 1 {
                std::process::exit(INTERRUPTED);
            }
            true
        })
        .unwrap();
        panic!("no interruption");
    }
    let products = Bin::create(&base.join("products")).unwrap();
    for game in [Game::Wuwa, Game::Zzz] {
        signed_local_cycle(game, &products);
    }
    let store = home::store();
    let request = Request::default();
    let final_plan = products
        .plan_set(SetAction::Remove, &request, Some(&store), &mut Fixture)
        .unwrap();
    products
        .apply_set(
            SetAction::Remove,
            &request,
            Some(&store),
            &final_plan.revision,
            &mut Fixture,
        )
        .unwrap();
    assert!(
        products
            .inspect()
            .unwrap()
            .products
            .unwrap()
            .current
            .runtime
            .is_none()
    );
}

fn target_fixture(game: Game) -> (Target, PathBuf) {
    let base = home::root().join(format!("{game:?}"));
    let root = base.join("root");
    let bin = layout(game, &root);
    let library = base.join("mods");
    fs::create_dir(&library).unwrap();
    fs::write(library.join("profile"), "save").unwrap();
    fs::write(library.join("archive.zip"), "archive").unwrap();
    let target = Target {
        game,
        root,
        library,
        placement: Placement::GameLocal,
        #[cfg(windows)]
        environment: Environment::Windows,
        #[cfg(target_os = "linux")]
        environment: prefix::prefix(&base, "prefix"),
    };
    (target, bin)
}

#[test]
fn provider_reopens_across_hosts() {
    use native::Bindings;
    use stagehand::manager::{Location, Manager};
    const DESKTOP: &str = "STAGEHAND_FIXTURE_DESKTOP";
    if let Ok(expected) = std::env::var(DESKTOP) {
        let bindings = Bindings::open_user().unwrap().bindings().unwrap();
        let ids: Vec<_> = bindings.iter().map(|b| b.id()).collect();
        assert_eq!(ids.join(","), expected);
        for b in bindings {
            assert_eq!(b.selection().owner, Owner::Backline);
            let registry = Bindings::open_user().unwrap();
            let status = registry.status(b.target()).unwrap();
            assert_eq!(status.id, b.id());
            assert_eq!(status.origin(), None);
            let mut other = b.target().clone();
            other.library = other.root.clone();
            assert!(matches!(registry.status(&other), Err(Error::Stale)));
            assert_eq!(
                b.selection().users[b.id()].iter().collect::<Vec<_>>(),
                [native::PROVIDER]
            );
            assert_eq!(registry.open_binding(b.id()).unwrap().target(), b.target());
        }
        return;
    }
    if home::spawned() {
        return;
    }
    let mut ids = Vec::new();
    for game in [Game::Wuwa, Game::Zzz] {
        let (target, bin) = target_fixture(game);
        let plan = Bindings::open_user()
            .unwrap()
            .review_registration(&target)
            .unwrap();
        let occupied = bin.join("d3d12.dll");
        fs::write(&occupied, "unowned").unwrap();
        assert!(
            Bindings::open_user()
                .unwrap()
                .register(target.clone(), &plan.revision)
                .is_err()
        );
        assert_eq!(fs::read(&occupied).unwrap(), b"unowned");
        fs::remove_file(occupied).unwrap();
        // Another tool's DXGI module stops a registration only where the client refuses one.
        let tool = bin.join("dxgi.dll");
        fs::write(&tool, "ReShade").unwrap();
        if game.refuses_dxgi() {
            assert!(
                Bindings::open_user()
                    .unwrap()
                    .register(target.clone(), &plan.revision)
                    .is_err()
            );
            fs::remove_file(&tool).unwrap();
        }
        let binding = Bindings::open_user()
            .unwrap()
            .register(target.clone(), &plan.revision)
            .unwrap();
        assert_eq!(tool.exists(), !game.refuses_dxgi());
        let (registered, status) = Bindings::open_user()
            .unwrap()
            .registration_status(&target, &Snapshot::capture())
            .unwrap();
        assert_eq!(registered.directory_identity, plan.directory_identity);
        assert_eq!(registered.id, binding.id());
        assert_eq!(registered.target, target);
        assert_eq!(registered.view, status.view);
        assert_eq!(registered.bindings, [binding.id()]);
        let manager = Manager::new(native::PROVIDER, Location::from(&target)).unwrap();
        assert_eq!(manager.status().unwrap()["state"], "unmanaged");
        assert!(
            Bindings::open_user()
                .unwrap()
                .register(target.clone(), &plan.revision)
                .is_err()
        );
        assert!(stagehand::manager::run(&serde_json::to_vec(&serde_json::json!({
            "version":1,"manager":"overtone","request":{"command":"inspect","target":binding.id()}
        })).unwrap()).is_err());
        ids.push(binding.id().to_owned());
    }
    ids.sort();
    let desktop = home::root().join("desktop");
    fs::create_dir_all(desktop.join("Roaming")).unwrap();
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "shared::provider_reopens_across_hosts",
            "--nocapture",
        ])
        .env(DESKTOP, ids.join(","))
        .env("OVERTONE_HOME", &desktop)
        .env("APPDATA", desktop.join("Roaming"));
    let result = command.output().unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
    let providers = Bindings::open_user().unwrap();
    assert!(matches!(Bindings::open_user(), Err(Error::Busy)));
    let damaged = home::root()
        .join("stagehand-integrations")
        .join(format!("{}.provider", ids[0]));
    let bytes = fs::read(&damaged).unwrap();
    fs::write(&damaged, b"torn").unwrap();
    assert!(matches!(providers.bindings(), Err(Error::Record)));
    assert_eq!(fs::read(&damaged).unwrap(), b"torn");
    fs::write(damaged, bytes).unwrap();
    let original = providers.open_binding(&ids[0]).unwrap();
    let target = original.target();
    let root = &target.root;
    fs::rename(root, root.with_file_name("previous")).unwrap();
    layout(target.game, root);
    assert!(providers.status(target).is_err());
    assert!(providers.open_binding(&ids[0]).is_err());
    assert!(providers.bindings().is_err());
}

#[test]
fn provider_never_adopts_external_records() {
    if home::spawned() {
        return;
    }
    for game in [Game::Wuwa, Game::Zzz] {
        let (target, _) = target_fixture(game);
        let store = home::store();
        let foreign = store.register(target.clone()).unwrap();
        let host = native::Bindings::open_user().unwrap();
        assert!(host.open_binding(foreign.id()).is_err());
        assert!(matches!(host.status(&target), Err(Error::Blocked)));
        assert!(host.review_registration(&target).is_err());
        drop(host);
        foreign.unregister().unwrap();
        let change = serde_json::json!({"action":"register","selection":target});
        let call = |request: serde_json::Value| {
            stagehand::manager::run(
                &serde_json::to_vec(&serde_json::json!({
                    "version":1,"manager":"overtone","request":request
                }))
                .unwrap(),
            )
            .unwrap()
        };
        let review = call(serde_json::json!({"command":"plan","change":change}));
        let result = call(
            serde_json::json!({"command":"apply","change":change,"revision":review["revision"]}),
        );
        for intent in [
            serde_json::json!({"action":"select_development","build":"0".repeat(64)}),
            serde_json::json!({"action":"return_to_signed","release":"26.1224.0"}),
        ] {
            let change =
                serde_json::json!({"action":"deploy","target":result["target"],"intent":intent});
            for request in [
                serde_json::json!({"command":"plan","change":change}),
                serde_json::json!({"command":"apply","change":change,"revision":"unapproved"}),
            ] {
                let bytes = serde_json::to_vec(&serde_json::json!({
                    "version":1,"manager":"overtone","request":request
                }))
                .unwrap();
                assert!(matches!(
                    stagehand::manager::run(&bytes),
                    Err(Error::Blocked)
                ));
            }
        }
        let host = native::Bindings::open_user().unwrap();
        assert!(matches!(host.status(&target), Err(Error::Blocked)));
        assert!(
            host.open_binding(result["target"].as_str().unwrap())
                .is_err()
        );
        assert!(host.review_registration(&target).is_err());
        assert!(host.bindings().unwrap().is_empty());
    }
}

fn signed_binding(store: &Deployment, game: Game) -> (Selection, PathBuf) {
    let (target, bin) = target_fixture(game);
    let base = home::root().join(format!("{game:?}"));
    let private = Deployment::open(base.join("unshared")).unwrap();
    assert!(matches!(
        private.review_registration(&target),
        Err(Error::SharedStoreRequired)
    ));
    let raw = store.review_registration(&target).unwrap();
    let review = native::Bindings::open_user()
        .unwrap()
        .review_registration(&target)
        .unwrap();
    let host = native::Bindings::open_user().unwrap();
    assert!(matches!(
        host.register(target.clone(), &raw.revision),
        Err(Error::Stale)
    ));
    let selection = host
        .register(target, &review.revision)
        .unwrap()
        .into_selection();
    (selection, bin)
}

fn signed_local_cycle(game: Game, products: &Bin) {
    let store = home::store();
    let (selection, bin) = signed_binding(&store, game);
    let import = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/copy-review/signed");
    let install = Operation::install("26.1224.0");

    products
        .accept(
            &fs::read(import.join("index.toml")).unwrap(),
            &fs::read_to_string(import.join("index.toml.sig")).unwrap(),
            &[],
        )
        .unwrap();
    let request = Request {
        priority: vec![Product::Runtime],
        runtime: Some(Runtime::fresh(game)),
        ..Default::default()
    };
    let selected = products.resolve_set(&request, Some(&store)).unwrap();
    products
        .stage_set(
            &request,
            Some(&store),
            &selected.revision,
            &import,
            &Default::default(),
            |_, _| panic!(),
        )
        .unwrap();
    let activate = SetAction::Activate {
        acquisition: selected.revision,
    };
    let product_plan = products
        .plan_set(activate.clone(), &request, Some(&store), &mut Fixture)
        .unwrap();
    let outcome = products
        .apply_set(
            activate,
            &request,
            Some(&store),
            &product_plan.revision,
            &mut Fixture,
        )
        .unwrap();
    assert_eq!(
        outcome,
        if game == Game::Wuwa {
            products::Outcome::Committed
        } else {
            products::Outcome::Unchanged
        }
    );
    assert!(!bin.join("d3d12.dll").exists());
    let approved = products.resolve_set(&request, Some(&store)).unwrap();
    let compiler = bin.join("dxcompiler.dll");
    let schema = bin.join("overtone.settings.json");
    let parked = bin.join("winmm.dll.disabled");
    if game == Game::Wuwa {
        fs::write(&parked, b"parked").unwrap();
    }
    fs::write(&compiler, b"game original").unwrap();
    fs::copy(import.join("overtone.settings.json"), &schema).unwrap();
    let approval = |op| {
        let review = plan(&store, &selection, op).unwrap();
        assert!(review.blockers.is_empty());
        let approved = native::checkpoint(&review).unwrap();
        serde_json::from_slice(&serde_json::to_vec(&approved).unwrap()).unwrap()
    };
    let mut incomplete = plan(&store, &selection, install.clone()).unwrap();
    incomplete.deployment.as_mut().unwrap().local = None;
    assert!(matches!(
        native::checkpoint(&incomplete),
        Err(Error::Blocked)
    ));
    let review_runtime = || {
        products
            .review_runtime(&request, &store, &approved.revision, &selection)
            .unwrap()
    };
    {
        let clean = review_runtime();
        let saved = native::checkpoint(&clean).unwrap();
        let runtime = bin.join("d3d12.dll");
        let signed = fs::read(import.join("overtone-d3d12-runtime.dll")).unwrap();
        for (bytes, reason) in [
            (signed.as_slice(), "external_activation"),
            (b"foreign".as_slice(), "foreign_occupant"),
        ] {
            // Simulate an independent write after consent, even with exact release bytes.
            fs::write(&runtime, bytes).unwrap();
            assert!(matches!(
                native::apply(&store, &selection, &saved, |_| panic!()),
                Err(Error::Stale)
            ));
            let blocked = review_runtime();
            assert!(blocked.blockers.contains(&Blocker::Conflict));
            assert!(
                blocked
                    .deployment
                    .as_ref()
                    .unwrap()
                    .steps
                    .iter()
                    .any(|step| step.name == "d3d12.dll"
                        && step.action == Action::Block
                        && step.reason == Some(reason))
            );
            assert!(matches!(native::checkpoint(&blocked), Err(Error::Blocked)));
            assert_eq!(blocked.status.generation, clean.status.generation);
            assert!(blocked.status.release.is_none());
            assert_eq!(fs::read(&runtime).unwrap(), bytes);
            assert_eq!(fs::read(&compiler).unwrap(), b"game original");
            // Only the fixture removes its own injected occupant.
            fs::remove_file(&runtime).unwrap();
        }
    }
    let approved_review = review_runtime();
    assert_eq!(
        approved_review.revision,
        plan(&store, &selection, install).unwrap().revision
    );
    let saved = native::checkpoint(&approved_review).unwrap();
    // Neither an old layout approval nor a modified current one authorizes a write.
    let mut previous = serde_json::to_value(&saved).unwrap();
    previous["rollback_release"] = serde_json::json!("26.1223.0");
    assert!(serde_json::from_value::<native::Checkpoint>(previous).is_err());
    let mut changed = serde_json::to_value(&saved).unwrap();
    changed["deployment"] = serde_json::json!("0".repeat(64));
    let changed = serde_json::from_value(changed).unwrap();
    assert!(matches!(
        native::apply(&store, &selection, &changed, |_| panic!()),
        Err(Error::Stale)
    ));
    let mut shared = selection.clone();
    shared
        .users
        .get_mut(&shared.id)
        .unwrap()
        .insert("timbre".into());
    assert!(native::apply(&store, &shared, &saved, |_| panic!()).is_err());
    assert_eq!(fs::read(&compiler).unwrap(), b"game original");
    // Terminate after the first real rename in this private fixture.
    fs::write(home::root().join("binding"), &selection.id).unwrap();
    fs::write(
        home::root().join("checkpoint"),
        serde_json::to_vec(&saved).unwrap(),
    )
    .unwrap();
    let exit = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "shared::signed_native_install_repair_and_retirement",
            "--ignored",
            "--nocapture",
        ])
        .env(STOP, "1")
        .status()
        .unwrap();
    assert_eq!(exit.code(), Some(INTERRUPTED));
    let reopened = home::store();
    // The ordinary store can diagnose partial writes. Only the committed
    // receipt and matching checkpoint can authorize recovery.
    let plain = reopened.target(&selection.id).unwrap();
    let status = plain.status(&Snapshot::capture()).unwrap();
    assert!(status.recovery_required);
    assert_eq!(status.origin(), approved_review.status.origin());
    assert_eq!(status.generation, approved_review.status.generation);
    let before = serde_json::to_value(&approved_review.inspection.slots).unwrap();
    assert_ne!(
        serde_json::to_value(plain.inspect().unwrap().slots).unwrap(),
        before
    );
    assert!(matches!(
        plan(&reopened, &selection, approved_review.operation.clone()),
        Err(Error::RecoveryRequired)
    ));
    assert_eq!(
        native::reconcile(&reopened, &selection, &saved).unwrap(),
        Outcome::RecoveryRequired
    );
    {
        let desktop = native::Bindings::open_user().unwrap();
        assert!(desktop.open_binding(&selection.id).is_err());
        assert!(desktop.open_for_recovery(&selection.id, &changed).is_err());
        let (binding, outcome) = desktop.open_for_recovery(&selection.id, &saved).unwrap();
        assert_eq!(outcome, Outcome::RecoveryRequired);
        assert_eq!(binding.target(), &selection.target);
    }
    // Pre-origin signed checkpoints can still reconcile an exact prior
    // status and matching deployment journal. They never authorize a switch.
    let mut legacy = serde_json::to_value(&saved).unwrap();
    legacy.as_object_mut().unwrap().remove("origins").unwrap();
    let legacy = serde_json::from_value(legacy).unwrap();
    assert_eq!(
        native::reconcile(&reopened, &selection, &legacy).unwrap(),
        Outcome::RecoveryRequired
    );
    // Alter only copies of the saved evidence. Refusals must leave the
    // original journal recoverable on the original binding.
    let mut other_directory = serde_json::to_value(&saved).unwrap();
    other_directory["directory"][1] = (approved_review.directory_identity[1] ^ 1).into();
    let other_directory = serde_json::from_value(other_directory).unwrap();
    for wrong in [&changed, &other_directory] {
        assert!(matches!(
            native::recover(&reopened, &selection, wrong),
            Err(Error::Stale)
        ));
        assert_eq!(
            native::reconcile(&reopened, &selection, &saved).unwrap(),
            Outcome::RecoveryRequired
        );
    }
    native::recover(&reopened, &selection, &saved).unwrap();
    let restored = inspect(&reopened, &selection).unwrap();
    assert_eq!(restored.status.origin(), status.origin());
    assert_eq!(restored.status.generation, status.generation);
    assert_eq!(
        serde_json::to_value(restored.inspection.slots).unwrap(),
        before
    );
    if game == Game::Wuwa {
        assert_eq!(fs::read(&parked).unwrap(), b"parked");
    }
    assert_eq!(fs::read(&compiler).unwrap(), b"game original");
    assert!(!bin.join("d3d12.dll").exists());
    // Start a separately reviewed install only after recovery has settled.
    let fresh = review_runtime();
    let saved = native::checkpoint(&fresh).unwrap();
    assert_eq!(
        native::apply(&store, &selection, &saved, |_| true).unwrap(),
        Outcome::Committed
    );
    // A lost answer after commit has no journal. Check the persisted
    // revision, generation and physical directory independently on reopen.
    let reopened = home::store();
    let (binding, outcome) = native::Bindings::open_user()
        .unwrap()
        .open_for_recovery(&selection.id, &saved)
        .unwrap();
    assert_eq!(outcome, Outcome::Committed);
    assert_eq!(binding.target(), &selection.target);
    let mut directory = fresh.directory_identity;
    directory[1] ^= 1;
    for (field, value) in [
        ("deployment", serde_json::json!("0".repeat(64))),
        ("generation", (fresh.status.generation + 1).into()),
        ("directory", serde_json::json!(directory)),
    ] {
        let mut evidence = serde_json::to_value(&saved).unwrap();
        evidence[field] = value;
        let wrong = serde_json::from_value(evidence).unwrap();
        assert!(matches!(
            native::reconcile(&reopened, &selection, &wrong),
            Err(Error::Stale)
        ));
    }
    assert_eq!(
        native::reconcile(&reopened, &selection, &saved).unwrap(),
        Outcome::Committed
    );
    let runtime = bin.join("d3d12.dll");
    let installed_bytes = fs::read(&runtime).unwrap();
    fs::write(&runtime, b"changed after commit").unwrap();
    assert!(matches!(
        native::reconcile(&reopened, &selection, &saved),
        Err(Error::Stale)
    ));
    assert_eq!(fs::read(&runtime).unwrap(), b"changed after commit");
    fs::write(&runtime, installed_bytes).unwrap();
    assert!(native::apply(&store, &selection, &saved, |_| panic!()).is_err());
    let current = inspect(&store, &selection).unwrap();
    assert_eq!(current.status.layout, Some(RuntimeLayout::Standalone));
    let ensure = Operation::Ensure {
        release: "26.1224.0".into(),
    };
    let keep = approval(ensure.clone());
    assert_eq!(
        native::apply(&store, &selection, &keep, |_| true).unwrap(),
        Outcome::Unchanged
    );
    fs::remove_file(&schema).unwrap();
    for action in [Operation::Repair, ensure] {
        let missing = plan(&store, &selection, action).unwrap();
        assert!(matches!(missing.disposition, Disposition::Blocked));
        assert!(native::checkpoint(&missing).is_err());
    }
    assert!(native::apply(&store, &selection, &keep, |_| panic!()).is_err());
    assert!(!schema.exists());
    fs::copy(import.join("overtone.settings.json"), &schema).unwrap();
    fs::remove_file(&runtime).unwrap();
    let repair = approval(Operation::Repair);
    assert_eq!(
        native::apply(&store, &selection, &repair, |_| true).unwrap(),
        Outcome::Committed
    );
    assert_eq!(
        fs::read(bin.join("d3d12.dll")).unwrap(),
        fs::read(import.join("overtone-d3d12-runtime.dll")).unwrap()
    );
    assert!(!bin.join("version.dll").exists() && !bin.join("dxgi.dll").exists());
    let retirement = removal::Request {
        product: native::PROVIDER.into(),
        scope: removal::Scope::Games,
        games: vec![selection.clone()],
    };
    {
        // An independent writer can change the runtime despite a cooperative guard.
        let saved = approval(Operation::Retire {
            product: native::PROVIDER.into(),
        });
        let aggregate = removal::review(&store, &retirement)
            .unwrap()
            .revision
            .unwrap();
        let runtime = bin.join("d3d12.dll");
        let original = fs::read(&runtime).unwrap();
        let generation = inspect(&store, &selection).unwrap().status.generation;
        let guard = store.target(&selection.id).unwrap().read_guard().unwrap();
        let try_remove = || native::apply(&store, &selection, &saved, |_| panic!());
        assert!(matches!(try_remove(), Err(Error::Busy)));
        fs::write(&runtime, b"independent writer").unwrap();
        drop(guard);
        assert!(matches!(try_remove(), Err(Error::Stale)));
        assert!(matches!(
            removal::recheck(&store, &retirement, &aggregate),
            Err(Error::Stale)
        ));
        assert_eq!(fs::read(&runtime).unwrap(), b"independent writer");
        assert_eq!(
            inspect(&store, &selection).unwrap().status.generation,
            generation
        );
        // Reset the synthetic input before a separate, freshly reviewed removal.
        fs::write(&runtime, original).unwrap();
    }
    let approved = removal::review(&store, &retirement)
        .unwrap()
        .revision
        .unwrap();
    let fresh = removal::recheck(&store, &retirement, &approved).unwrap();
    let review = fresh.reviewed(&selection.id).unwrap();
    let removal = native::checkpoint(review).unwrap();
    assert_eq!(
        native::apply(&store, &selection, &removal, |_| true).unwrap(),
        Outcome::Committed
    );
    assert!(matches!(
        removal::recheck(&store, &retirement, &approved),
        Err(Error::Stale)
    ));
    assert_eq!(fs::read(&compiler).unwrap(), b"game original");
    assert_eq!(
        fs::read(&schema).unwrap(),
        fs::read(import.join("overtone.settings.json")).unwrap()
    );
    if game == Game::Wuwa {
        assert_eq!(fs::read(&parked).unwrap(), b"parked");
    }
    assert_eq!(
        fs::read_dir(&bin).unwrap().count(),
        3 + usize::from(game == Game::Wuwa)
    );
    // A second retirement should preserve the absence of a borrowed file.
    let reinstall = approval(Operation::install("26.1224.0"));
    native::apply(&store, &selection, &reinstall, |_| true).unwrap();
    if game == Game::Zzz {
        // Simulate an existing v1 ZZZ receipt in this disposable store only.
        // Its layout was implicit. A reviewed repair must preserve the format.
        // The first 64 characters are the directory key. The rest is the binding epoch.
        let record = home::root()
            .join("backline")
            .join(format!("{}.json", &selection.id[..64]));
        let mut old: serde_json::Value =
            serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
        old["format"] = serde_json::json!(1);
        old["current"].as_object_mut().unwrap().remove("layout");
        fs::write(&record, serde_json::to_vec(&old).unwrap()).unwrap();
        fs::remove_file(bin.join("d3d12.dll")).unwrap();
        let repair = approval(Operation::Repair);
        assert_eq!(
            native::apply(&store, &selection, &repair, |_| true).unwrap(),
            Outcome::Committed
        );
        let repaired: serde_json::Value =
            serde_json::from_slice(&fs::read(record).unwrap()).unwrap();
        assert_eq!(repaired["format"], 1);
        assert!(repaired["current"].get("layout").is_none());
    }
    let signed_schema = fs::read(&schema).unwrap();
    fs::remove_file(&schema).unwrap();
    let review_absence = || {
        let absent = removal::review(&store, &retirement).unwrap();
        let revision = absent
            .revision
            .expect("missing borrowed settings must not block removal");
        let removal::Target::Reviewed { review } = &absent.targets[0] else {
            panic!("expected game review")
        };
        let local = review.deployment.as_ref().unwrap().local.as_ref().unwrap();
        let name = "overtone.settings.json";
        assert!(local.before.borrowed.contains(&name));
        assert!(!local.before.files.contains_key(name));
        assert!(!local.after.files.contains_key(name));
        assert!(local.after.borrowed.is_empty());
        (revision, native::checkpoint(review).unwrap())
    };
    // The approval covers absence, even if the exact signed bytes return.
    let installed = inspect(&store, &selection).unwrap().revision;
    for bytes in [b"foreign".as_slice(), signed_schema.as_slice()] {
        let (revision, saved) = review_absence();
        fs::write(&schema, bytes).unwrap();
        assert!(matches!(
            removal::recheck(&store, &retirement, &revision),
            Err(Error::Stale)
        ));
        assert!(matches!(
            native::apply(&store, &selection, &saved, |_| panic!()),
            Err(Error::Stale)
        ));
        assert_eq!(fs::read(&schema).unwrap(), bytes);
        fs::remove_file(&schema).unwrap();
        assert_eq!(inspect(&store, &selection).unwrap().revision, installed);
    }
    let (revision, saved) = review_absence();
    removal::recheck(&store, &retirement, &revision).unwrap();
    assert_eq!(
        native::apply(&store, &selection, &saved, |_| true).unwrap(),
        Outcome::Committed
    );
    assert!(!schema.exists());
    assert_eq!(fs::read(&compiler).unwrap(), b"game original");
    assert_eq!(
        fs::read(selection.target.library.join("archive.zip")).unwrap(),
        b"archive"
    );
    store.target(&selection.id).unwrap().unregister().unwrap();
    assert_eq!(
        fs::read(selection.target.library.join("profile")).unwrap(),
        b"save"
    );
}
