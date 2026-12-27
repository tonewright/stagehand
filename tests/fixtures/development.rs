//! Independent, disposable producer and host. No fixture executable is started.
use super::*;
use products::RuntimeChange::{RepairDevelopment, ReturnToSigned, SelectDevelopment};
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::json;

const DLL: &str = "overtone-d3d12-runtime.dll";
const SCHEMA: &str = "overtone.settings.json";
const INTERRUPT: &str = "STAGEHAND_INTERRUPT_RETURN";

fn hash(bytes: &[u8]) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, bytes))
}

fn produce(game: Game, directory: &Path, checkout: &str, generation: &str) -> DevelopmentBuild {
    let signer = Ed25519KeyPair::from_seed_unchecked(&[23; 32]).unwrap();
    let mut trust = DevelopmentTrust {
        public_key: signer.public_key().as_ref().try_into().unwrap(),
        checkout: hash(checkout.as_bytes()),
        builder: hash(b"fixture builder"),
    };
    let output = |name| {
        let bytes = fs::read(directory.join(name)).unwrap();
        json!({"size":bytes.len(),"sha256":hash(&bytes)})
    };
    let manifest = serde_json::to_vec(&json!({
        "format":1,"game":game,"machine":"windows-x86_64",
        "checkout":trust.checkout,"builder":trust.builder,
        "source":hash(b"same edited snapshot"),"generation":hash(generation.as_bytes()),
        "profile":"dev","contracts":{"settings":3},
        "runtime":output(DLL),"schema":output(SCHEMA)
    }))
    .unwrap();
    let signature =
        signer.sign(&[b"overtone.runtime.development.v1\0".as_slice(), &manifest].concat());
    let verify =
        |trust: &DevelopmentTrust| DevelopmentBuild::verify(trust, &manifest, signature.as_ref());
    let build = verify(&trust).unwrap();
    trust.checkout = hash(b"reused checkout");
    assert!(verify(&trust).is_err());
    build
}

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
fn development_and_signed_return() {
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
                    std::process::exit(42);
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
    let import = root.join(format!("outputs-{game:?}"));
    fs::create_dir(&import).unwrap();
    fs::write(import.join(DLL), b"inert development").unwrap();
    // Two changes give the child a progress boundary after the first rename.
    fs::write(import.join(SCHEMA), b"{}").unwrap();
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
    let a = produce(game, &import, "first", "build1");
    let b = produce(game, &import, "second", "build1");
    let c = produce(game, &import, "second", "build2");
    for build in [&a, &b, &c] {
        assert_eq!(
            source.stage_development(build, &import).unwrap(),
            *build.id()
        );
    }
    fs::write(import.join(DLL), b"edited").unwrap();
    assert!(source.stage_development(&a, &import).is_err());
    fs::remove_dir_all(&import).unwrap();
    let choose = SelectDevelopment(&a);
    let saved = checkpoint(&bin, &host, choose);
    let scoped = store.with_development(&a);
    let raw = plan(
        &scoped,
        &selection,
        Operation::SelectDevelopment {
            build: a.id().clone(),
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
        bin.apply_runtime_change(&req, &host, choose, &saved, |_| panic!())
            .is_err()
    );
    fs::write(&record, bytes).unwrap();
    let mut stale = request(game);
    let mut newer = selected.stamp.clone();
    newer.sequence += 1;
    stale.floors.push(newer);
    assert!(bin.review_runtime_change(&stale, &host, choose).is_err());
    let mut changed = request(game);
    changed.pinned.insert("settings".into(), 4);
    assert!(bin.review_runtime_change(&changed, &host, choose).is_err());
    changed.pinned.insert("settings".into(), 3);
    assert!(
        bin.apply_runtime_change(&changed, &host, choose, &saved, |_| panic!())
            .is_err()
    );
    assert!(
        bin.apply_runtime_change(&req, &host, SelectDevelopment(&b), &saved, |_| panic!())
            .is_err()
    );
    assert!(
        native::apply(
            &store.with_development(&a),
            &selection,
            &saved,
            |_| panic!()
        )
        .is_err()
    );
    let apply = |change, saved: &native::Checkpoint| {
        bin.apply_runtime_change(&req, &binding(id), change, saved, |_| true)
            .unwrap()
    };
    assert_eq!(apply(choose, &saved), Outcome::Committed);
    assert!(
        bin.review_runtime(&req, &store, &selected.revision, &selection)
            .is_err()
    );
    assert!(install.prepare_current("26.1224.0").is_err());
    assert!(install.plan(Intent::Repair).is_err());
    assert!(
        bin.review_runtime_change(&req, &host, RepairDevelopment(&b))
            .is_err()
    );
    assert_eq!(fs::read(&dll).unwrap(), b"inert development");
    for build in [&b, &c] {
        let prior = install.status(&Snapshot::capture()).unwrap();
        let change = SelectDevelopment(build);
        let saved = checkpoint(&bin, &host, change);
        let evidence = serde_json::to_value(&saved).unwrap();
        assert_eq!(evidence["origins"]["before"], json!(prior.origin()));
        assert_eq!(
            evidence["origins"]["after"],
            json!(RuntimeOrigin::Development(build.id().clone()))
        );
        assert_eq!(apply(change, &saved), Outcome::Committed);
        let (_, readback) = native::Bindings::open_user()
            .unwrap()
            .open_for_recovery(id, &saved)
            .unwrap();
        assert_eq!(readback, Outcome::Committed);
        let status = install.status(&Snapshot::capture()).unwrap();
        assert_eq!(status.generation, prior.generation + 1);
        assert_eq!(status.development.as_ref(), Some(build.id()));
        assert_eq!(fs::read(&dll).unwrap(), b"inert development");
        assert!(
            bin.apply_runtime_change(&req, &host, change, &saved, |_| panic!())
                .is_err()
        );
    }
    let repair = RepairDevelopment(&c);
    fs::remove_file(&dll).unwrap();
    assert_eq!(
        apply(repair, &checkpoint(&bin, &host, repair)),
        Outcome::Committed
    );
    let ready = bin.review_runtime_change(&req, &host, repair).unwrap();
    assert!(!ready.deployment.as_ref().unwrap().changed);
    let scoped = store.with_development(&c).target(id).unwrap();
    assert!(install.prepare_development(c.id()).is_err());
    let hold = scoped.prepare_development(c.id()).unwrap();
    assert!(bin.review_runtime_change(&req, &host, repair).is_err());
    assert!(install.begin_dispatch(&hold.token).is_err());
    let files = game
        .description()
        .unwrap()
        .at(&selection.target.root)
        .unwrap();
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
    let bound = scoped.begin_launch(&hold.token, launch.clone()).unwrap();
    let dispatch = bound.binding().to_owned();
    drop(bound); // No start. Reopen with just the saved ID and dispatch.
    assert!(scoped.begin_launch(&hold.token, launch).is_err());
    let reopened = home::store().target(id).unwrap();
    reopened.observe_with_snapshot(&dispatch).unwrap();
    reopened
        .reconcile_cancelled(
            &reopened
                .status(&Snapshot::capture())
                .unwrap()
                .hold_revision
                .unwrap(),
        )
        .unwrap();
    #[cfg(windows)]
    if game == Game::Wuwa {
        let options = ["-krqlv=sd".into()];
        let play = scoped.review_development_play(&options).unwrap();
        assert_eq!(play.deployment_revision, ready.deployment.unwrap().revision);
        let hold = scoped.prepare_development_play(&play).unwrap();
        assert!(install.begin_external_play(&hold.token, &options).is_err());
        let sent = scoped.begin_external_play(&hold.token, &options).unwrap();
        assert!(scoped.begin_external_play(&hold.token, &options).is_err());
        install.observe_with_snapshot(&sent.session).unwrap();
        install
            .reconcile_cancelled(
                &install
                    .status(&Snapshot::capture())
                    .unwrap()
                    .hold_revision
                    .unwrap(),
            )
            .unwrap();
    }
    assert_eq!(
        store.accepted_catalog().unwrap().unwrap().digest(),
        floor.digest()
    );
    drop(scoped);
    let acquisition = bin.resolve_set(&req, Some(&store)).unwrap().revision;
    let back = ReturnToSigned {
        acquisition: &acquisition,
    };
    let saved = checkpoint(&bin, &binding(id), back);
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
    assert_eq!(exit.code(), Some(42));
    let (reopened, outcome) = native::Bindings::open_user()
        .unwrap()
        .open_for_recovery(id, &saved)
        .unwrap();
    assert_eq!(outcome, Outcome::RecoveryRequired);
    // Keep the correct revision but substitute a different signed destination
    // throughout a copy of the saved approval. Only the original can recover.
    let mut other = serde_json::to_value(&saved).unwrap();
    other["operation"]["release"] = json!("99.1.0");
    other["release"] = json!("99.1.0");
    other["origins"]["after"] = json!(RuntimeOrigin::Signed("99.1.0".into()));
    let other = serde_json::from_value(other).unwrap();
    assert!(matches!(
        native::recover(&store, reopened.selection(), &other),
        Err(Error::Stale)
    ));
    assert!(
        install
            .pending_deployment()
            .unwrap()
            .unwrap()
            .origins
            .is_some()
    );
    native::recover(&store, reopened.selection(), &saved).unwrap();
    assert_eq!(fs::read(&dll).unwrap(), b"inert development");
    let bin = open();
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
    let initial = checkpoint(&bin, &host, choose);
    bin.apply_runtime_change(&req, &host, choose, &initial, |_| true)
        .unwrap();
    remove();
    assert_eq!(
        fs::read(selection.target.library.join("archive.zip")).unwrap(),
        b"archive"
    );
}
