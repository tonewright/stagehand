use super::*;
#[path = "handoff.rs"]
mod handoff;
use stagehand::pilot::proton::*;
use std::{
    os::unix::fs::symlink,
    thread,
    time::{Duration, Instant},
};

fn options() -> Options {
    Options {
        label: "private-label".into(),
        tools: vec![],
    }
}

fn simulated(base: &Path) -> (Pilot, String) {
    fs::create_dir(base.join("runner")).unwrap();
    fs::copy("/bin/true", base.join("runner/proton")).unwrap();
    Pilot::create(base, prefix(base, "compat/pfx"), "one").unwrap()
}

#[test]
fn delayed_approval_detects_replaced_starter_and_relay() {
    let (d, _serial) = fixture();
    let base = d.path();
    let (owner, id) = simulated(base);
    let adapter = base.join("adapter");
    fs::create_dir(&adapter).unwrap();
    let paths = [
        adapter.join("FixtureStarter.exe"),
        adapter.join("relay.exe"),
    ];
    for path in &paths {
        fs::write(path, "fixture").unwrap();
    }
    for path in paths {
        let start = owner.reserve_delayed(&id, &options()).unwrap();
        let approved = start.approval().revision.clone();
        fs::rename(&path, path.with_extension("old")).unwrap();
        fs::write(&path, "fixture").unwrap();
        assert!(matches!(
            start.dispatch(&approved, &options()),
            Err(Error::Stale)
        ));
        owner.review(&id, Operation::Inspect).unwrap();
    }
}

#[test]
fn cancel_or_refuse_a_different_presentation_before_dispatch() {
    let (d, _serial) = fixture();
    let base = d.path();
    let (owner, id) = simulated(base);
    let inputs = options();
    let reserve = || owner.reserve_proton(&id, &inputs).unwrap();
    let first = reserve();
    let approval = first.approval().revision.clone();
    assert!(
        !serde_json::to_string(first.approval())
            .unwrap()
            .contains(&inputs.label)
    );
    first.cancel().unwrap();
    assert!(matches!(
        reserve().dispatch(&approval, &inputs),
        Err(Error::Stale)
    ));
    let mut changed = inputs.clone();
    changed.label = "different".into();
    let start = reserve();
    let revision = start.approval().revision.clone();
    assert!(matches!(
        start.dispatch(&revision, &changed),
        Err(Error::Stale)
    ));
    changed = inputs.clone();
    changed.tools.push(GraphicsTool {
        id: "unknown".into(),
        api: None,
        claims: vec![],
    });
    let start = reserve();
    let revision = start.approval().revision.clone();
    assert!(matches!(
        start.dispatch(&revision, &changed),
        Err(Error::Blocked)
    ));
    let start = reserve();
    let revision = start.approval().revision.clone();
    symlink(base, base.join("compat/pfx/dosdevices/y:")).unwrap();
    assert!(matches!(
        start.dispatch(&revision, &inputs),
        Err(Error::Stale)
    ));
    fs::remove_file(base.join("compat/pfx/dosdevices/y:")).unwrap();
    let start = reserve();
    let revision = start.approval().revision.clone();
    fs::rename(base.join("compat/pfx"), base.join("compat/previous")).unwrap();
    prefix(base, "compat/pfx");
    assert!(matches!(
        start.dispatch(&revision, &inputs),
        Err(Error::Stale)
    ));
    fs::rename(base.join("compat/pfx"), base.join("compat/replacement")).unwrap();
    fs::rename(base.join("compat/previous"), base.join("compat/pfx")).unwrap();
    for path in ["runner/proton", "game/Backline-Example.exe"] {
        let start = reserve();
        let revision = start.approval().revision.clone();
        let file = base.join(path);
        fs::rename(&file, file.with_extension("old")).unwrap();
        fs::copy(file.with_extension("old"), &file).unwrap();
        assert!(matches!(
            start.dispatch(&revision, &inputs),
            Err(Error::Stale)
        ));
    }
    let start = reserve();
    let revision = start.approval().revision.clone();
    let runtime = fs::read_dir(base.join("state/backline"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.join("manifest.json").is_file())
        .unwrap();
    fs::write(runtime.join("unexpected.dll"), "preserve").unwrap();
    assert!(start.dispatch(&revision, &inputs).is_err());
    assert_eq!(
        fs::read(runtime.join("unexpected.dll")).unwrap(),
        b"preserve"
    );
}

#[test]
fn lost_reply_stays_held_across_restart() {
    let (d, _serial) = fixture();
    let base = d.path();
    let (owner, id) = simulated(base);
    let inputs = options();
    let prepared = owner.reserve_proton(&id, &inputs).unwrap();
    let revision = prepared.approval().revision.clone();
    let mut running = prepared.dispatch(&revision, &inputs).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while running.observe().unwrap() != prelude::Activity::Unknown {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(20));
    }
    assert!(!running.confirmed().unwrap());
    drop(running);
    drop(owner);
    let reopened = Pilot::open(base).unwrap();
    assert!(matches!(
        reopened.reserve_proton(&id, &inputs),
        Err(Error::Held(Activity::Unknown))
    ));
    let install = Deployment::open(base.join("state/backline"))
        .unwrap()
        .target(&id)
        .unwrap();
    let status = install.status(&Snapshot::capture()).unwrap();
    assert!(matches!(
        install.reconcile_cancelled(&revision),
        Err(Error::Stale)
    ));
    // Only the inert /bin/true ran. The test owns it and knows it cannot start a client.
    install
        .reconcile_cancelled(&status.hold_revision.unwrap())
        .unwrap();
    reopened
        .reserve_proton(&id, &inputs)
        .unwrap()
        .cancel()
        .unwrap();
}

#[test]
#[ignore = "run only through tests/fixtures/proton.sh in a private mount and PID namespace"]
fn wuwa_handoff() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/linux");
    assert_eq!(std::env::var_os("STAGEHAND_TEST_ROOT").unwrap(), base);
    for mode in ["delayed", "overlap", "missing", "failed"] {
        eprintln!("checking WuWa handoff {mode}");
        handoff::wuwa(&base, mode);
    }
}

#[test]
#[ignore = "run only through tests/fixtures/proton.sh in a private mount and PID namespace"]
fn cooperating_client() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/linux");
    assert_eq!(std::env::var_os("STAGEHAND_TEST_ROOT").unwrap(), base);
    let env = Environment::Proton {
        prefix: base.join("compat/pfx"),
        guest_user: "steamuser".into(),
    };
    let (owner, id) = Pilot::create(&base, env, "one").unwrap();
    let inputs = options();
    let prepared = owner.reserve_proton(&id, &inputs).unwrap();
    let revision = prepared.approval().revision.clone();
    let mut running = prepared.dispatch(&revision, &inputs).unwrap();
    let mut seen = false;
    let deadline = Instant::now() + Duration::from_secs(50);
    loop {
        let activity = running.observe().unwrap();
        seen |= activity == prelude::Activity::Running;
        if activity == prelude::Activity::Idle {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "activity {activity:?}, client confirmed {:?}",
            running.confirmed()
        );
        thread::sleep(Duration::from_millis(50));
    }
    assert!(seen);
    assert!(running.confirmed().unwrap());
    let reply = fs::read_dir(&base)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "reply"))
        .unwrap();
    let mut bytes = fs::read(&reply).unwrap();
    bytes.push(0);
    fs::write(&reply, bytes).unwrap();
    assert!(matches!(running.confirmed(), Err(Error::Stale)));
    owner.review(&id, Operation::Inspect).unwrap();
    let store = Deployment::open(base.join("state/backline")).unwrap();
    let install = store.target(&id).unwrap();
    store.source(Game::Example).stage("demo-2", &base).unwrap();
    handoff::delayed(&base, &owner, &install, "demo-1");
    for version in ["demo-2", "demo-1"] {
        let release = version.to_string();
        let reviewed = owner
            .review(
                &id,
                Operation::Ensure {
                    release: release.clone(),
                },
            )
            .unwrap();
        install
            .apply(
                Intent::Ensure { release },
                &reviewed.deployment.unwrap().revision,
            )
            .unwrap();
        handoff::delayed(&base, &owner, &install, version);
    }
    // Owner-only repair of a damaged disposable companion. An edited copy
    // remains evidence, and the next client must resolve the new directory.
    let hold = install
        .prepare_activation("demo-1", &LaunchProfile::default())
        .unwrap();
    let damaged = hold
        .activation
        .unwrap()
        .directory
        .join("backline-example.txt");
    install.cancel(&hold.token).unwrap();
    fs::write(&damaged, "preserve edit").unwrap();
    assert!(owner.reserve_delayed(&id, &inputs).is_err());
    install
        .plan(Intent::Repair)
        .unwrap()
        .apply(&install)
        .unwrap();
    handoff::delayed(&base, &owner, &install, "demo-1");
    assert_eq!(fs::read(&damaged).unwrap(), b"preserve edit");
    assert_eq!(fs::read_dir(base.join("game")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(base.join("library")).unwrap().count(), 0);
}

#[test]
fn guarded_discovery_and_command_binding_share_the_same_owner() {
    use stagehand::discovery::{Source, Sources, discover_guarded};
    let (d, _serial) = fixture();
    let base = d.path();
    let (_owner, id) = simulated(base);
    let store = Deployment::open(base.join("state/backline")).unwrap();
    let install = store.target(&id).unwrap();
    let game = Game::Example;
    let mut sources = Sources {
        recorded: Some(base.join("game")),
        ..Default::default()
    };
    let exact = discover_guarded(&store, game, &sources).unwrap();
    let [candidate] = exact.candidates.as_slice() else {
        panic!("expected one registered root")
    };
    assert_eq!(
        candidate.bindings.as_ref().unwrap(),
        std::slice::from_ref(&id)
    );
    assert_eq!(candidate.sources, [Source::Recorded]);
    sources.manual.push(base.into());
    let scan = || discover_guarded(&store, game, &sources);
    let survey = scan().unwrap();
    assert_eq!(survey.candidates.len(), 1);
    assert_eq!(
        survey.candidates[0].sources,
        [Source::Recorded, Source::Manual]
    );
    let guard = install.read_guard().unwrap();
    let registered = guard.registration().unwrap();
    assert_eq!(registered.bindings, [id]);
    let target = prelude::LaunchTarget::proton(
        game.description()
            .unwrap()
            .at(&registered.target.root)
            .unwrap(),
        prelude::Prefix::open(base.join("compat/pfx")).unwrap(),
    );
    let profile = LaunchProfile {
        arguments: vec!["-force-d3d12".into()],
        tools: vec![],
    };
    let preview = guard.preview_activation(&profile).unwrap();
    let launch = |arg: &str| {
        prelude::Launch::via(target.clone(), base.join("runner/proton"))
            .env("STAGEHAND_BUNDLE", &preview.guest_directory)
            .arg(arg)
    };
    let identity = PresentationIdentity {
        v: 1,
        sha256: "af".repeat(32),
    };
    drop(guard);
    let reservation = install
        .prepare_bound_activation_launch("demo-1", &profile, &identity, &launch("reviewed"))
        .unwrap();
    assert!(matches!(scan(), Err(Error::Held(Activity::Prepared))));
    assert!(
        install
            .begin_activation_launch(&reservation.token, &profile, launch("reviewed"))
            .is_err()
    );
    assert!(
        install
            .begin_bound_activation_launch(
                &reservation.token,
                &profile,
                &identity,
                launch("different")
            )
            .is_err()
    );
    install.cancel(&reservation.token).unwrap();
    assert_eq!(scan().unwrap().candidates.len(), 1);
}
