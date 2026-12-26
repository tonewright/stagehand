use super::*;
use prelude::Activity as Observed;
use std::path::PathBuf;

fn until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(30));
    }
}

fn signal(reply: &Path, gate: &str) {
    fs::write(reply.with_extension(gate), []).unwrap();
}

pub(super) fn wuwa(base: &Path, mode: &str) {
    let game = Game::Wuwa.description().unwrap();
    let layout = game.at(base.join("wuwa")).unwrap();
    let exe = layout.executable(prelude::Entry::Starter);
    let prefix = prelude::Prefix::open(base.join("compat/pfx")).unwrap();
    let reply = base.join(format!("wuwa-{mode}.reply"));
    let guest = format!(r"{}\wuwa-{mode}.reply", prefix.guest(base).unwrap());
    let args = vec!["-dx12".into(), "-krqlv=sd".into(), "fixture".into()];
    Game::Wuwa.requirements().validate(&args).unwrap();
    let mut launch = prelude::Launch::via(
        prelude::Target::proton(layout, prefix),
        base.join("runner/proton"),
    )
    .current_dir(base)
    .env("STAGEHAND_REPLY", guest)
    .env("STAGEHAND_MODE", mode)
    .arg("run")
    .arg(exe);
    for arg in args {
        launch = launch.arg(arg);
    }
    let mut session = launch.start().unwrap();
    let mut handoff = prelude::Handoff::new();
    let observe = |h: &mut prelude::Handoff, s: &mut prelude::Session| {
        h.observe_session(s, &Snapshot::capture())
    };
    until("starter ready", || reply.with_extension("starter").exists());
    assert_eq!(observe(&mut handoff, &mut session), Observed::Running);
    assert!(!handoff.seen_client());
    signal(&reply, "advance");
    if mode != "overlap" {
        until("starter exit", || {
            Snapshot::capture().activity(&game) == Observed::Idle
        });
        if mode == "delayed" {
            until("relay ready", || reply.with_extension("relay").exists());
            for _ in 0..5 {
                assert!(matches!(
                    observe(&mut handoff, &mut session),
                    Observed::Starting | Observed::Unknown
                ));
                assert!(!handoff.seen_client());
                thread::sleep(Duration::from_millis(100));
            }
            signal(&reply, "launch");
        } else {
            until("dispatcher exit", || {
                session.dispatcher_exit().unwrap().is_some()
            });
            assert_eq!(observe(&mut handoff, &mut session), Observed::Unknown);
            assert!(!handoff.seen_client());
            assert!(!reply.exists());
            return;
        }
    }
    until("nested client reply", || reply.exists());
    assert_eq!(fs::read(&reply).unwrap(), b"wuwa-client");
    assert_eq!(observe(&mut handoff, &mut session), Observed::Running);
    assert!(handoff.seen_client());
    signal(&reply, "finish");
    if mode == "overlap" {
        until("client exit before starter", || {
            Snapshot::capture().activity_for_names(&["Client-Win64-Shipping.exe"]) == Observed::Idle
        });
        assert_eq!(observe(&mut handoff, &mut session), Observed::Running);
        signal(&reply, "leave");
    }
    until("both processes idle", || {
        observe(&mut handoff, &mut session) == Observed::Idle
    });
    until("launcher exit", || {
        session.dispatcher_exit().unwrap().is_some()
    });
}

fn pending_reply(base: &Path) -> Option<PathBuf> {
    fs::read_dir(base)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.extension().is_some_and(|ext| ext == "starter")
                && !p.with_extension("advance").exists()
        })
        .map(|p| p.with_extension("reply"))
}

pub(super) fn delayed(base: &Path, owner: &Pilot, install: &Installation, release: &str) {
    let id = install.id();
    let inputs = options();
    let prepared = owner.reserve_delayed(id, &inputs).unwrap();
    assert_eq!(prepared.approval().release, release);
    let revision = prepared.approval().revision.clone();
    let mut running = prepared.dispatch(&revision, &inputs).unwrap();
    until("gated Example starter", || pending_reply(base).is_some());
    let reply = pending_reply(base).unwrap();
    signal(&reply, "advance");
    until("starter gone, relay waiting", || {
        reply.with_extension("relay").exists()
            && Snapshot::capture().activity_for_names(&["FixtureStarter.exe"]) == Observed::Idle
    });
    let blocked = || {
        #[cfg(stagehand_next)]
        {
            let store = Deployment::open(base.join("state/backline")).unwrap();
            assert!(matches!(
                store.discovery_guard(Game::Example),
                Err(Error::Held(_))
            ));
        }
        assert!(matches!(
            owner.reserve_proton(id, &inputs),
            Err(Error::Held(_))
        ));
        for intent in [
            Intent::Ensure {
                release: "demo-2".into(),
            },
            Intent::Repair,
            Intent::Remove,
        ] {
            assert!(matches!(install.plan(intent), Err(Error::Held(_))));
        }
    };
    for _ in 0..3 {
        assert!(matches!(
            running.observe().unwrap(),
            Observed::Unknown | Observed::Starting
        ));
        assert!(!running.confirmed().unwrap());
        blocked();
        thread::sleep(Duration::from_millis(100));
    }
    signal(&reply, "launch");
    until("external bundle receipt", || running.confirmed().unwrap());
    assert_eq!(running.observe().unwrap(), Observed::Running);
    blocked();
    if release == "demo-2" {
        // Lose the local handle after the sighting. The next observer gets
        // only an empty snapshot and must rely on the durable dispatch history.
        let observation = running.into_observation().unwrap();
        signal(&reply, "finish");
        until("client gone before store reopens", || {
            Snapshot::capture().activity_for_names(&["Backline-Example.exe"]) == Observed::Idle
        });
        let store = Deployment::open(base.join("state/backline")).unwrap();
        assert_eq!(observation.poll(&store).unwrap(), Activity::Idle);
        assert!(matches!(observation.poll(&store), Err(Error::Stale)));
    } else {
        signal(&reply, "finish");
        until("Backline observes client exit", || {
            running.observe().unwrap() == Observed::Idle
        });
    }
    assert_eq!(
        owner
            .review(id, Operation::Inspect)
            .unwrap()
            .status
            .release
            .as_deref(),
        Some(release)
    );
}
