//! Reopen the private registry at each durable cut. No fault switches in the CLI.
use super::*;
use crate::manager::{Manager, Task};
#[path = "../../tests/fixtures/home.rs"]
mod home;
#[cfg(target_os = "linux")]
#[path = "../../tests/fixtures/prefix.rs"]
mod prefix;

fn target_fixture(game: Game) -> Target {
    let base = home::root().join(format!("{game:?}"));
    let root = base.join("root");
    let library = base.join("mods");
    for entry in [prelude::Entry::Starter, prelude::Entry::Client] {
        let file = root.join(game.description().unwrap().path(entry));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"inert").unwrap();
    }
    fs::create_dir(&library).unwrap();
    Target {
        game,
        root,
        #[cfg(windows)]
        environment: Environment::Windows,
        #[cfg(target_os = "linux")]
        environment: prefix::prefix(&base, "prefix"),
        library,
        placement: Placement::GameLocal,
    }
}

#[test]
fn provider_registration_boundaries() {
    use crate::native::Bindings;
    if home::spawned() {
        return;
    }
    for game in [Game::Wuwa, Game::Zzz] {
        let target = target_fixture(game);
        let open = || Bindings::open_user().unwrap();
        let reserve = || {
            let r = Registry::provider().unwrap();
            let approval = r.registration(&target).unwrap().0.revision;
            r.reserve(target.clone(), approval).unwrap()
        };
        let review = || open().review_registration_recovery(&target);
        reserve();
        assert_eq!(
            open().pending_registrations().unwrap(),
            std::slice::from_ref(&target)
        );
        assert!(matches!(open().bindings(), Err(Error::RecoveryRequired)));
        let external = Manager::new("overtone", Location::from(&target)).unwrap();
        assert_eq!(external.status().unwrap()["state"], "unmanaged");
        assert!(external.plan(Task::Recover {}).is_err());
        let clear = review().unwrap();
        assert!(clear.binding_id.is_none());
        assert!(
            open()
                .recover_registration(&target, &clear.revision)
                .unwrap()
                .is_none()
        );
        let start = reserve();
        assert!(matches!(
            open().recover_registration(&target, &clear.revision),
            Err(Error::Stale)
        ));
        let other = home::store()
            .register_reviewed(target.clone(), &start.approval)
            .unwrap();
        assert!(matches!(review(), Err(Error::RegistrationUncertain)));
        assert!(open().open_binding(other.id()).is_err());
        other.unregister().unwrap();
        let vacant = review().unwrap();
        open()
            .recover_registration(&target, &vacant.revision)
            .unwrap();
        let start = reserve();
        let vacant = review().unwrap();
        Registry::provider().unwrap().bind(&start).unwrap();
        assert!(matches!(
            open().recover_registration(&target, &vacant.revision),
            Err(Error::Stale)
        ));
        let finish = review().unwrap();
        let id = start.reservation.unwrap();
        assert_eq!(finish.binding_id.as_ref(), Some(&id));
        assert!(open().open_binding(&id).is_err());
        assert!(matches!(
            open().recover_registration(&target, &clear.revision),
            Err(Error::Stale)
        ));
        let bound = open()
            .recover_registration(&target, &finish.revision)
            .unwrap()
            .unwrap();
        assert_eq!(bound.id(), id);
        assert!(open().pending_registrations().unwrap().is_empty());
        assert!(
            open()
                .recover_registration(&target, &finish.revision)
                .is_err()
        );
        assert_eq!(open().open_binding(&id).unwrap().target(), &target);
        assert_eq!(external.status().unwrap()["state"], "unmanaged");
    }
}

#[test]
fn registration_peers_refresh_before_publication() {
    use crate::native::Bindings;
    if home::spawned() {
        return;
    }
    let open = || Bindings::open_user().unwrap();
    let reserve = |target: &Target| {
        let registry = Registry::provider().unwrap();
        let plan = registry.registration(target).unwrap().0;
        registry.reserve(target.clone(), plan.revision).unwrap()
    };
    let target = target_fixture(Game::Wuwa);
    let peer = target_fixture(Game::Zzz);
    let start = reserve(&target);
    let vacant = open().review_registration_recovery(&target).unwrap();
    assert!(open().registration_peers(&vacant).unwrap().is_empty());

    // A second interruption must never look like an empty inventory.
    let other = reserve(&peer);
    assert!(matches!(
        open().registration_peers(&vacant),
        Err(Error::RecoveryRequired)
    ));
    let registry = Registry::provider().unwrap();
    registry.bind(&other).unwrap();
    let published = registry.settle_start(&other, true).unwrap().unwrap();
    drop(registry);
    let peers = open().registration_peers(&vacant).unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].id(), published.id);
    let away = peer.root.with_file_name("away");
    fs::rename(&peer.root, &away).unwrap();
    assert!(open().registration_peers(&vacant).is_err());
    fs::rename(away, &peer.root).unwrap();

    Registry::provider().unwrap().bind(&start).unwrap();
    assert!(matches!(
        open().registration_peers(&vacant),
        Err(Error::Stale)
    ));
    let mut finish = open().review_registration_recovery(&target).unwrap();
    let id = finish.binding_id.replace(published.id.clone()).unwrap();
    assert!(matches!(
        open().registration_peers(&finish),
        Err(Error::Stale)
    ));
    finish.binding_id = Some(id.clone());
    // Simulate process loss after saving the provider and before clearing the start.
    let registry = Registry::provider().unwrap();
    let record = registry.new_record(&registry.store.target(&id).unwrap(), &target);
    registry.save(&record, true).unwrap();
    drop(registry);
    // Keep the approved peer set stable through recovery, then reopen for readback.
    let registry = open();
    let peers = registry.registration_peers(&finish).unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].id(), published.id);
    assert!(matches!(registry.bindings(), Err(Error::RecoveryRequired)));
    assert!(matches!(Bindings::open_user(), Err(Error::Busy)));
    let recovered = registry
        .recover_registration(&target, &finish.revision)
        .unwrap()
        .unwrap();
    assert_eq!(recovered.id(), id);
    assert!(matches!(Bindings::open_user(), Err(Error::Busy)));
    drop(registry);
    assert_eq!(open().bindings().unwrap().len(), 2);
    assert!(open().registration_peers(&finish).is_err());
}

#[test]
fn registration_boundaries() {
    if home::spawned() {
        return;
    }
    for game in [Game::Wuwa, Game::Zzz] {
        let target = target_fixture(game);
        let loc = Location::from(&target);
        let manager = Manager::new("one", loc.clone()).unwrap();
        let rival = Manager::new("two", loc.clone()).unwrap();
        let open = || Registry::open(home::store(), "one".into()).unwrap();
        let reserve = || {
            let registry = open();
            let approval = registry.registration(&target).unwrap().0.revision;
            registry.reserve(target.clone(), approval).unwrap()
        };
        let recover = || manager.plan(Task::Recover {});
        reserve();
        assert_eq!(manager.status().unwrap()["state"], "recovery_required");
        assert_eq!(rival.status().unwrap()["state"], "unmanaged");
        assert!(rival.plan(Task::Recover {}).is_err());
        // A trailing separator gives the same physical slot a different
        // spelling, and therefore a different serialized checkpoint key.
        let mut alias = target.clone();
        alias.root.push("");
        let alias_manager = Manager::new(
            "two",
            Location {
                root: alias.root.clone(),
                ..loc
            },
        )
        .unwrap();
        assert_eq!(alias_manager.status().unwrap()["state"], "unmanaged");
        assert!(open().registration(&alias).is_err());
        let stale = recover().unwrap();
        assert_eq!(stale.preview["effect"], "clear_unbound");
        stale.apply().unwrap();
        let start = reserve();
        assert!(matches!(stale.apply(), Err(Error::Stale)));
        // A separate Backline caller can create even an identical binding. Our
        // earlier approval alone must never let this manager take it over.
        let unrelated = home::store()
            .register_reviewed(target.clone(), &start.approval)
            .unwrap();
        assert_eq!(manager.status().unwrap()["state"], "registration_uncertain");
        assert!(matches!(recover(), Err(Error::RegistrationUncertain)));
        unrelated.unregister().unwrap();
        recover().unwrap().apply().unwrap();

        let start = reserve();
        let clear = recover().unwrap();
        open().bind(&start).unwrap();
        assert!(matches!(clear.apply(), Err(Error::Stale)));
        assert_eq!(manager.status().unwrap()["operation"]["action"], "register");
        assert!(matches!(
            manager.plan(Task::Configure {}),
            Err(Error::RecoveryRequired)
        ));
        let plan = recover().unwrap();
        assert_eq!(plan.preview["effect"], "finish_registration");
        assert!(matches!(
            manager.run(Task::Recover {}, |_| false),
            Err(Error::Cancelled)
        ));
        assert_eq!(plan.apply().unwrap()["target"], start.reservation.unwrap());
        assert_eq!(manager.status().unwrap()["state"], "registered");
        assert!(plan.apply().is_err());
        assert_eq!(rival.status().unwrap()["state"], "unmanaged");
    }
}

#[test]
fn superseded_reservation_does_not_cancel_its_successor() {
    if home::spawned() {
        return;
    }
    for game in [Game::Wuwa, Game::Zzz] {
        let target = target_fixture(game);
        let registry = Registry::provider().unwrap();
        let store = &registry.store;
        let approval = registry.registration(&target).unwrap().0.revision;
        let saved = registry.reserve(target.clone(), approval.clone()).unwrap();
        let other = store.reserve_registration(&target, &approval).unwrap();
        assert!(matches!(registry.bind(&saved), Err(Error::Stale)));
        assert!(registry.review_start(&saved).unwrap().is_none());
        assert!(registry.settle_start(&saved, false).unwrap().is_none());
        let installed = store
            .register_reserved(target.clone(), &approval, &other)
            .unwrap();
        assert_eq!(installed.id(), other);
        assert!(registry.owned(&other).is_err());
        installed.unregister().unwrap();
        assert!(matches!(
            registry.reserve(target, approval),
            Err(Error::Stale)
        ));
    }
}

#[test]
fn legacy_checkpoint_needs_the_returned_id() {
    if home::spawned() {
        return;
    }
    for game in [Game::Wuwa, Game::Zzz] {
        let target = target_fixture(game);
        let registry = Registry::open(home::store(), "one".into()).unwrap();
        let plan = registry.registration(&target).unwrap().0;
        let path = registry.start_path(game, &target.root).unwrap();
        // Keep the original field order and checksum for pre-reservation files.
        #[derive(Serialize)]
        struct Legacy<'a> {
            manager: &'a str,
            selection: &'a Target,
            approval: &'a str,
            identity: [u64; 2],
            nonce: [u8; 16],
            id: Option<String>,
        }
        let mut old = Legacy {
            manager: "one",
            selection: &target,
            approval: &plan.revision,
            identity: plan.directory_identity,
            nonce: [1; 16],
            id: None,
        };
        registry.write_checked(&path, &old, true).unwrap();
        let reopen = || registry.start_for(game, &target.root).unwrap().unwrap();
        assert_eq!(registry.review_start(&reopen()).unwrap(), None);
        let install = registry
            .store
            .register_reviewed(target.clone(), &plan.revision)
            .unwrap();
        assert!(matches!(
            registry.review_start(&reopen()),
            Err(Error::RegistrationUncertain)
        ));
        old.id = Some(install.id().to_owned());
        registry.write_checked(&path, &old, false).unwrap();
        assert_eq!(registry.review_start(&reopen()).unwrap(), old.id);
        assert_eq!(
            registry.settle_start(&reopen(), true).unwrap().unwrap().id,
            install.id()
        );
    }
}

#[test]
fn an_earlier_run_is_settled_and_a_game_that_is_gone_stops_no_other() {
    use crate::native::Bindings;
    if home::spawned() {
        return;
    }
    let settle = || Bindings::open_user().unwrap().settle().unwrap();
    let ids =
        |held: &[crate::game::Selection]| held.iter().map(|s| s.target.clone()).collect::<Vec<_>>();
    let reserve = |target: &Target| {
        let registry = Registry::provider().unwrap();
        let plan = registry.registration(target).unwrap().0;
        registry.reserve(target.clone(), plan.revision).unwrap()
    };
    let mut wuwa = target_fixture(Game::Wuwa);
    let zzz = target_fixture(Game::Zzz);

    reserve(&wuwa);
    assert!(settle().is_empty());
    let start = reserve(&wuwa);
    Registry::provider().unwrap().bind(&start).unwrap();
    assert_eq!(ids(&settle()), std::slice::from_ref(&wuwa));
    let kept = settle()[0].id.clone();

    let start = reserve(&zzz);
    Registry::provider().unwrap().bind(&start).unwrap();
    let away = zzz.root.with_file_name("away");
    fs::rename(&zzz.root, &away).unwrap();
    assert_eq!(ids(&settle()), std::slice::from_ref(&wuwa));
    fs::rename(&away, &zzz.root).unwrap();
    let start = reserve(&zzz);
    Registry::provider().unwrap().bind(&start).unwrap();
    assert_eq!(settle().len(), 2);

    // A receipt let go of by a run that stopped before its binding was.
    fs::rename(&zzz.root, &away).unwrap();
    let id = start.reservation.unwrap();
    assert!(home::store().forget_gone(&id).unwrap());
    assert_eq!(ids(&settle()), std::slice::from_ref(&wuwa));

    let (root, library) = (
        wuwa.root.with_file_name("renamed"),
        wuwa.library.with_file_name("moved"),
    );
    fs::rename(&wuwa.root, &root).unwrap();
    fs::rename(&wuwa.library, &library).unwrap();
    (wuwa.root, wuwa.library) = (root, library);
    Bindings::open_user().unwrap().rebind(&wuwa).unwrap();
    let held = settle();
    assert_eq!(
        (held[0].id.as_str(), &held[0].target),
        (kept.as_str(), &wuwa)
    );
    Bindings::open_user().unwrap().open_binding(&kept).unwrap();
}
