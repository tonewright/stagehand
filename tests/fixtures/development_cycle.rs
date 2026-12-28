//! Exercise authenticated native operations on the shared producer vectors.
//! Bind commands and observe holds without starting any process other than the test child.
use super::*;
use products::RuntimeChange::{RepairDevelopment, ReturnToSigned, SelectDevelopment};
use serde_json::json;

const INTERRUPT: &str = "STAGEHAND_INTERRUPT_RETURN";

fn request(game: Game) -> Request {
    Request {
        priority: vec![Product::Runtime],
        runtime: Some(Runtime::fresh(game)),
        ..Default::default()
    }
}

fn binding(id: &str) -> native::Binding {
    native::Bindings::open_user()
        .unwrap()
        .open_binding(id)
        .unwrap()
}

fn checkpoint(
    bin: &Bin,
    current: &native::Binding,
    change: products::RuntimeChange<'_>,
) -> native::Checkpoint {
    let review = bin
        .review_runtime_change(&request(current.target().game), current, change)
        .unwrap();
    assert!(review.blockers.is_empty());
    let saved = native::checkpoint(&review).unwrap();
    serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap()
}

#[test]
#[ignore = "requires detached signed 26.1224.0 runtime and compiler"]
fn authorized_build_play_and_signed_return() {
    if home::spawned() {
        return;
    }
    let root = home::root();
    if let Ok(id) = std::env::var(INTERRUPT) {
        let host = binding(&id);
        let bin = Bin::open(&root.join("products")).unwrap();
        let req = request(host.target().game);
        let acquisition = bin
            .resolve_set(&req, Some(&home::store()))
            .unwrap()
            .revision;
        let saved = serde_json::from_slice(&fs::read(root.join("return")).unwrap()).unwrap();
        bin.apply_runtime_change(
            &req,
            &host,
            ReturnToSigned {
                acquisition: &acquisition,
            },
            &saved,
            |step| {
                if step.completed == 1 {
                    std::process::exit(INTERRUPTED);
                }
                true
            },
        )
        .unwrap();
        panic!("return should have stopped at first rename");
    }
    let signed = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/copy-review/signed");
    let bin = Bin::create(&root.join("products")).unwrap();
    bin.accept(
        &fs::read(signed.join("index.toml")).unwrap(),
        &fs::read_to_string(signed.join("index.toml.sig")).unwrap(),
        &[],
    )
    .unwrap();
    drop(bin);
    for game in [Game::Wuwa, Game::Zzz] {
        cycle(game, &signed);
    }
}

fn cycle(game: Game, signed: &Path) {
    let root = home::root();
    let store = home::store();
    let (selection, folder) = signed_binding(&store, game);
    let id = &selection.id;
    let host = binding(id);
    let install = store.target(id).unwrap();
    let settings = install.settings(Edit::Paths).unwrap();
    install
        .configure(settings.edit, &settings.revision)
        .unwrap();
    let compiler = folder.join("dxcompiler.dll");
    fs::write(&compiler, b"original").unwrap();
    let dll = folder.join("d3d12.dll");
    let req = request(game);
    let open = || Bin::open(&root.join("products")).unwrap();
    let bin = open();
    let selected = bin.resolve_set(&req, Some(&store)).unwrap();
    bin.stage_set(
        &req,
        Some(&store),
        &selected.revision,
        signed,
        &Default::default(),
        |_, _| panic!(),
    )
    .unwrap();
    let signed_review = bin
        .review_runtime(&req, &store, &selected.revision, &selection)
        .unwrap();
    let saved = native::checkpoint(&signed_review).unwrap();
    native::apply(&store, &selection, &saved, |_| true).unwrap();
    let floor = store.accepted_catalog().unwrap().unwrap();
    let source = store.source(game).at_catalog(&floor);
    let (vector, trust) = vector(game);
    let first = verified(&vector, 0, &trust);
    let second = verified(&vector, 1, &trust);
    let reader = Arc::new(Host {
        game,
        enrolled: Mutex::new(DevelopmentEnrollment {
            trust,
            current: first.id().as_str().into(),
        }),
    });
    // Only the simulated producer can publish. Authorization must never
    // move the pointer to the build a caller wants.
    let publish = |build: &DevelopmentBuild| {
        reader.enrolled.lock().unwrap().current = build.id().as_str().into();
    };
    // The vectors stand in for the immutable producer objects. Reopen
    // each under independent pins, even when both builds have equal bytes.
    let renew = |index| {
        let pins = reader.enrolled.lock().unwrap().trust.clone();
        let build = verified(&vector, index, &pins);
        build.authorize(reader.clone()).unwrap()
    };
    let a = || renew(0);
    let b = || renew(1);
    let revoke = || reader.enrolled.lock().unwrap().current.clear();
    let outputs = tempfile::tempdir_in(&root).unwrap();
    let inputs = &vector["inputs"];
    let runtime = text(inputs, "runtime").as_bytes();
    let output = outputs.path().join("overtone-d3d12-runtime.dll");
    fs::write(&output, runtime).unwrap();
    fs::write(
        outputs.path().join("overtone.settings.json"),
        text(inputs, "schema"),
    )
    .unwrap();

    bin.check_development(&req, &store, &first, reader.as_ref())
        .unwrap();
    assert_eq!(
        source.stage_development(&a(), outputs.path()).unwrap(),
        *first.id()
    );
    fs::write(&output, b"edited").unwrap();
    assert!(source.stage_development(&a(), outputs.path()).is_err());
    fs::write(&output, runtime).unwrap();
    let saved = checkpoint(&bin, &host, SelectDevelopment(&a()));
    // Exercise a revoked handle deliberately, including Backline's last check.
    let revoked = a();
    revoke();
    assert!(source.stage_development(&revoked, outputs.path()).is_err());
    assert!(
        bin.apply_runtime_change(
            &req,
            &host,
            SelectDevelopment(&revoked),
            &saved,
            |_| panic!()
        )
        .is_err()
    );
    drop(revoked);
    assert_eq!(
        install.status(&Snapshot::capture()).unwrap().origin(),
        Some(RuntimeOrigin::Signed("26.1224.0".into()))
    );
    publish(&first);
    let scoped = store.with_development(&a());
    let raw = plan(
        &scoped,
        &selection,
        Operation::SelectDevelopment {
            build: first.id().clone(),
        },
    )
    .unwrap();
    let raw = native::checkpoint(&raw).unwrap();
    assert!(matches!(
        native::apply(&scoped, &selection, &raw, |_| panic!()),
        Err(Error::Blocked)
    ));
    drop(scoped);
    let record = root
        .join("stagehand-integrations")
        .join(format!("{id}.provider"));
    let bytes = fs::read(&record).unwrap();
    fs::remove_file(&record).unwrap();
    assert!(
        bin.apply_runtime_change(&req, &host, SelectDevelopment(&a()), &saved, |_| panic!())
            .is_err()
    );
    fs::write(&record, bytes).unwrap();
    let mut stale = request(game);
    let mut newer = selected.stamp.clone();
    newer.sequence += 1;
    stale.floors.push(newer);
    assert!(
        bin.review_runtime_change(&stale, &host, SelectDevelopment(&a()))
            .is_err()
    );
    let mut changed = request(game);
    changed.pinned.insert("settings".into(), 4);
    assert!(
        bin.review_runtime_change(&changed, &host, SelectDevelopment(&a()))
            .is_err()
    );
    changed.pinned.insert("settings".into(), 3);
    assert!(
        bin.apply_runtime_change(
            &changed,
            &host,
            SelectDevelopment(&a()),
            &saved,
            |_| panic!()
        )
        .is_err()
    );
    assert!(
        native::apply(
            &store.with_development(&a()),
            &selection,
            &saved,
            |_| panic!()
        )
        .is_err()
    );
    // Lose the producer after a real file replacement. Backline must undo
    // using the journal. Reopen through the ordinary provider registry.
    let mut wrote = false;
    let interrupted =
        bin.apply_runtime_change(&req, &host, SelectDevelopment(&a()), &saved, |step| {
            if step.completed == 1 {
                wrote = true;
                revoke();
            }
            true
        });
    assert!(wrote);
    assert!(matches!(
        interrupted,
        Err(products::Error::Deployment(Error::Blocked))
    ));
    let (_, outcome) = native::Bindings::open_user()
        .unwrap()
        .open_for_recovery(id, &saved)
        .unwrap();
    assert_eq!(outcome, Outcome::Unchanged);
    assert!(install.pending_deployment().unwrap().is_none());

    publish(&first);
    let saved = checkpoint(&bin, &binding(id), SelectDevelopment(&a()));
    let apply = |change: products::RuntimeChange<'_>, saved: &native::Checkpoint| {
        bin.apply_runtime_change(&req, &binding(id), change, saved, |_| true)
            .unwrap()
    };
    assert_eq!(apply(SelectDevelopment(&a()), &saved), Outcome::Committed);
    assert!(
        bin.review_runtime(&req, &store, &selected.revision, &selection)
            .is_err()
    );
    assert!(install.prepare_current("26.1224.0").is_err());
    assert!(install.plan(Intent::Repair).is_err());
    assert_eq!(fs::read(&dll).unwrap(), runtime);
    publish(&second);
    assert!(first.authorize(reader.clone()).is_err());
    assert_eq!(
        source.stage_development(&b(), outputs.path()).unwrap(),
        *second.id()
    );
    drop(outputs);
    assert!(
        bin.review_runtime_change(&req, &host, RepairDevelopment(&b()))
            .is_err()
    );
    assert!(
        bin.apply_runtime_change(&req, &host, SelectDevelopment(&b()), &saved, |_| panic!())
            .is_err()
    );
    // An identity-only switch must commit once even though neither file changes.
    {
        let prior = install.status(&Snapshot::capture()).unwrap();
        let saved = checkpoint(&bin, &host, SelectDevelopment(&b()));
        let evidence = serde_json::to_value(&saved).unwrap();
        assert_eq!(evidence["origins"]["before"], json!(prior.origin()));
        assert_eq!(
            evidence["origins"]["after"],
            json!(RuntimeOrigin::Development(second.id().clone()))
        );
        assert_eq!(apply(SelectDevelopment(&b()), &saved), Outcome::Committed);
        let (_, readback) = native::Bindings::open_user()
            .unwrap()
            .bindings_for_recovery(id, &saved)
            .unwrap();
        assert_eq!(readback, Outcome::Committed);
        let status = install.status(&Snapshot::capture()).unwrap();
        assert_eq!(status.generation, prior.generation + 1);
        assert_eq!(
            status.last_revision.as_deref(),
            evidence["deployment"].as_str()
        );
        assert!(status.release.is_none());
        assert_eq!(
            status.origin(),
            Some(RuntimeOrigin::Development(second.id().clone()))
        );
        assert!(install.pending_deployment().unwrap().is_none());
        assert_eq!(fs::read(&dll).unwrap(), runtime);
        assert!(
            bin.apply_runtime_change(&req, &host, SelectDevelopment(&b()), &saved, |_| panic!())
                .is_err()
        );
    }
    fs::remove_file(&dll).unwrap();
    let saved = checkpoint(&bin, &host, RepairDevelopment(&b()));
    assert_eq!(apply(RepairDevelopment(&b()), &saved), Outcome::Committed);
    play(&bin, &host, &second, &reader, b);
    assert_eq!(
        store.accepted_catalog().unwrap().unwrap().digest(),
        floor.digest()
    );
    revoke();
    let acquisition = bin.resolve_set(&req, Some(&store)).unwrap().revision;
    let back = ReturnToSigned {
        acquisition: &acquisition,
    };
    let saved = checkpoint(&bin, &binding(id), back);
    // Both clients share a store. The second cycle also has a settled peer.
    let before = native::Bindings::open_user().unwrap().bindings().unwrap();
    fs::write(root.join("return"), serde_json::to_vec(&saved).unwrap()).unwrap();
    drop(bin);
    let exit = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            std::thread::current().name().unwrap(),
            "--ignored",
            "--nocapture",
        ])
        .env(INTERRUPT, id)
        .status()
        .unwrap();
    assert_eq!(exit.code(), Some(INTERRUPTED));
    {
        let desktop = native::Bindings::open_user().unwrap();
        assert!(matches!(desktop.bindings(), Err(Error::RecoveryRequired)));
        assert!(matches!(
            desktop.status(host.target()),
            Err(Error::RecoveryRequired)
        ));
        let (all, state) = desktop.bindings_for_recovery(id, &saved).unwrap();
        assert_eq!(state, Outcome::RecoveryRequired);
        assert_eq!(all.len(), if game == Game::Wuwa { 1 } else { 2 });
        assert!(
            all.iter()
                .map(native::Binding::id)
                .eq(before.iter().map(native::Binding::id))
        );
        assert!(desktop.bindings_for_recovery("unknown", &saved).is_err());
        for peer in all.iter().filter(|b| b.id() != id) {
            assert_eq!(desktop.status(peer.target()).unwrap().id, peer.id());
            assert!(desktop.bindings_for_recovery(peer.id(), &saved).is_err());
            // A missing physical peer cannot be silently omitted or trusted by ID.
            let original = &peer.target().root;
            let moved = original.with_file_name("away");
            fs::rename(original, &moved).unwrap();
            assert!(desktop.bindings_for_recovery(id, &saved).is_err());
            fs::rename(moved, original).unwrap();
        }
    }
    let (reopened, outcome) = native::Bindings::open_user()
        .unwrap()
        .open_for_recovery(id, &saved)
        .unwrap();
    assert_eq!(outcome, Outcome::RecoveryRequired);
    // Keep the approved revision. Neither a missing origin pair nor a
    // different prior build with identical files can explain this journal.
    let pending = || serde_json::to_value(install.pending_deployment().unwrap().unwrap()).unwrap();
    let original = pending();
    let evidence = serde_json::to_value(&saved).unwrap();
    assert_eq!(original["revision"], evidence["deployment"]);
    assert_eq!(original["origins"], evidence["origins"]);
    let refuse = |altered: Value| {
        let invalid = serde_json::from_value(altered).unwrap();
        let registry = native::Bindings::open_user().unwrap();
        assert!(registry.open_for_recovery(id, &invalid).is_err());
        assert!(registry.bindings_for_recovery(id, &invalid).is_err());
        drop(registry);
        assert!(native::recover(&store, reopened.selection(), &invalid).is_err());
        assert_eq!(pending(), original);
    };
    let mut missing = evidence.clone();
    missing.as_object_mut().unwrap().remove("origins");
    refuse(missing);
    for (side, replacement) in [
        (
            "before",
            json!(RuntimeOrigin::Development(first.id().clone())),
        ),
        ("after", json!(RuntimeOrigin::Signed("99.1.0".into()))),
    ] {
        for value in [Value::Null, replacement] {
            let mut altered = evidence.clone();
            altered["origins"][side] = value;
            refuse(altered);
        }
    }
    // Even an internally consistent substitute must match the journal.
    let mut other = evidence;
    other["operation"]["release"] = json!("99.1.0");
    other["release"] = json!("99.1.0");
    other["origins"]["after"] = json!(RuntimeOrigin::Signed("99.1.0".into()));
    let other = serde_json::from_value(other).unwrap();
    assert!(matches!(
        native::Bindings::open_user()
            .unwrap()
            .bindings_for_recovery(id, &other),
        Err(Error::Stale)
    ));
    assert!(matches!(
        native::recover(&store, reopened.selection(), &other),
        Err(Error::Stale)
    ));
    assert_eq!(pending(), original);
    native::recover(&store, reopened.selection(), &saved).unwrap();
    assert_eq!(
        native::Bindings::open_user()
            .unwrap()
            .bindings_for_recovery(id, &saved)
            .unwrap()
            .1,
        Outcome::Unchanged
    );
    assert_eq!(fs::read(&dll).unwrap(), runtime);
    let bin = open();
    assert!(matches!(
        bin.review_runtime_change(
            &req,
            &binding(id),
            ReturnToSigned {
                acquisition: "stale"
            },
        ),
        Err(products::Error::Stale)
    ));
    let fresh = checkpoint(&bin, &binding(id), back);
    assert_eq!(
        bin.apply_runtime_change(&req, &host, back, &fresh, |_| true)
            .unwrap(),
        Outcome::Committed
    );
    assert_eq!(
        install.status(&Snapshot::capture()).unwrap().origin(),
        Some(RuntimeOrigin::Signed("26.1224.0".into()))
    );
    // The signed Play path is usable again without a producer or a new binding.
    let hold = install.prepare_current("26.1224.0").unwrap();
    assert_held(&host, Activity::Prepared, signed_review.directory_identity);
    install.cancel(&hold.token).unwrap();
    let remove = || {
        let review = plan(
            &store,
            &selection,
            Operation::Retire {
                product: native::PROVIDER.into(),
            },
        )
        .unwrap();
        let saved = native::checkpoint(&review).unwrap();
        native::apply(&store, &selection, &saved, |_| true).unwrap();
        assert_eq!(fs::read(&compiler).unwrap(), b"original");
        assert!(!dll.exists());
    };
    remove();
    publish(&first);
    let initial = checkpoint(&bin, &host, SelectDevelopment(&a()));
    bin.apply_runtime_change(&req, &host, SelectDevelopment(&a()), &initial, |_| true)
        .unwrap();
    revoke();
    remove();
    assert_eq!(
        fs::read(selection.target.library.join("archive.zip")).unwrap(),
        b"archive"
    );
}

fn play(
    bin: &Bin,
    host: &native::Binding,
    build: &DevelopmentBuild,
    reader: &Arc<Host>,
    renew: impl Fn() -> DevelopmentBuild,
) {
    let store = home::store();
    let id = host.id();
    let selection = host.selection();
    let game = host.target().game;
    let req = request(game);
    let install = store.target(id).unwrap();
    #[cfg(target_os = "linux")]
    let root = home::root();
    let publish = || {
        reader.enrolled.lock().unwrap().current = build.id().as_str().into();
    };
    let authorize = || {
        let fresh = renew();
        assert_eq!(fresh.id(), build.id());
        bin.check_development(&req, &store, &fresh, reader.as_ref())
            .unwrap();
        fresh
    };
    // Each simulated host operation opens its own scoped installation.
    let scoped = || store.with_development(&authorize()).target(id).unwrap();
    let ready = bin
        .review_runtime_change(&req, host, RepairDevelopment(&authorize()))
        .unwrap();
    assert!(!ready.deployment.as_ref().unwrap().changed);
    let peers = native::Bindings::open_user().unwrap().bindings().unwrap();
    assert!(install.prepare_development(build.id()).is_err());
    let hold = scoped().prepare_development(build.id()).unwrap();
    assert_held(host, Activity::Prepared, ready.directory_identity);
    for peer in peers.iter().filter(|b| b.id() != id) {
        let registry = native::Bindings::open_user().unwrap();
        let status = registry.status(peer.target()).unwrap();
        assert_eq!(status.id, peer.id());
        assert_eq!(status.activity, Activity::Idle);
    }
    assert!(
        bin.review_runtime_change(&req, host, RepairDevelopment(&authorize()))
            .is_err()
    );
    assert!(install.begin_dispatch(&hold.token).is_err());
    let files = game
        .description()
        .unwrap()
        .at(&selection.target.root)
        .unwrap();
    let client = files.executable(prelude::Entry::Client).to_owned();
    #[cfg(windows)]
    let launch = prelude::Launch::windows(files);
    #[cfg(target_os = "linux")]
    let launch = {
        let Environment::Proton { prefix, .. } = &selection.target.environment else {
            unreachable!()
        };
        fs::write(root.join("proton"), b"inert").unwrap();
        prelude::Launch::umu(
            files,
            prelude::Prefix::open(prefix).unwrap(),
            prelude::Umu::new(std::env::current_exe().unwrap(), &root),
        )
    };
    let launch = if game == Game::Wuwa {
        launch.arg("-dx12").arg("-krqlv=sd")
    } else {
        launch.arg("-force-d3d12")
    };
    assert!(install.begin_launch(&hold.token, launch.clone()).is_err());
    let revoked = scoped();
    reader.enrolled.lock().unwrap().current.clear();
    assert!(build.authorize(reader.clone()).is_err());
    assert!(revoked.begin_launch(&hold.token, launch.clone()).is_err());
    drop(revoked);
    install.cancel(&hold.token).unwrap();
    publish();
    let hold = scoped().prepare_development(build.id()).unwrap();
    let bound = scoped().begin_launch(&hold.token, launch.clone()).unwrap();
    let dispatch = bound.binding().to_owned();
    drop(bound); // No start. Reopen with just the saved ID and dispatch.
    assert_held(host, Activity::Unknown, ready.directory_identity);
    assert!(scoped().begin_launch(&hold.token, launch).is_err());
    // Missing client invalidates registration status, but the saved dispatch
    // is still observable and an empty scan cannot clear the hold.
    let away = client.with_extension("away");
    fs::rename(&client, &away).unwrap();
    assert!(
        native::Bindings::open_user()
            .unwrap()
            .status(host.target())
            .is_err()
    );
    let reopened = home::store().target(id).unwrap();
    let (activity, snapshot) = reopened.observe_with_snapshot(&dispatch).unwrap();
    assert_eq!(activity, Activity::Unknown);
    assert!(reopened.status(&snapshot).unwrap().hold_revision.is_some());
    fs::rename(away, client).unwrap();
    observe(id, &dispatch);
    #[cfg(windows)]
    if game == Game::Wuwa {
        let options = ["-krqlv=sd".into()];
        let play = scoped().review_development_play(&options).unwrap();
        assert_eq!(play.deployment_revision, ready.deployment.unwrap().revision);
        let hold = scoped().prepare_development_play(&play).unwrap();
        assert!(install.begin_external_play(&hold.token, &options).is_err());
        let revoked = scoped();
        reader.enrolled.lock().unwrap().current.clear();
        assert!(build.authorize(reader.clone()).is_err());
        assert!(revoked.begin_external_play(&hold.token, &options).is_err());
        drop(revoked);
        install.cancel(&hold.token).unwrap();
        publish();
        let play = scoped().review_development_play(&options).unwrap();
        let hold = scoped().prepare_development_play(&play).unwrap();
        let sent = scoped().begin_external_play(&hold.token, &options).unwrap();
        assert_held(host, Activity::Unknown, ready.directory_identity);
        assert!(scoped().begin_external_play(&hold.token, &options).is_err());
        observe(id, &sent.session);
    }
}

fn assert_held(binding: &native::Binding, activity: Activity, directory: [u64; 2]) {
    let plain = home::store().target(binding.id()).unwrap();
    let snapshot = Snapshot::capture();
    let before = plain.status(&snapshot).unwrap();
    let registry = native::Bindings::open_user().unwrap();
    let (registered, status) = registry
        .registration_status(binding.target(), &snapshot)
        .unwrap();
    assert_eq!(registered.directory_identity, directory);
    assert_eq!(registered.id, binding.id());
    assert_eq!(&registered.target, binding.target());
    assert_eq!(registered.bindings, before.bindings);
    assert_eq!(registered.view, before.view);
    assert_eq!(status.id, binding.id());
    assert_eq!(status.activity, activity);
    assert_eq!(status.origin(), before.origin());
    assert_eq!(status.generation, before.generation);
    assert_eq!(status.hold_revision, before.hold_revision);
    assert!(status.hold_revision.is_some());
    assert!(registry.open_binding(binding.id()).is_err());
    assert!(registry.bindings().is_err());
    assert_eq!(
        plain.status(&Snapshot::capture()).unwrap().hold_revision,
        before.hold_revision
    );
}

fn observe(id: &str, session: &str) {
    // No process was started. Reopen on the plain store to observe and
    // reconcile the exact abandoned hold without consulting the producer.
    let reopened = home::store().target(id).unwrap();
    reopened.observe_with_snapshot(session).unwrap();
    let status = reopened.status(&Snapshot::capture()).unwrap();
    reopened
        .reconcile_cancelled(&status.hold_revision.unwrap())
        .unwrap();
}
