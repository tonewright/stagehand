#[cfg(windows)]
#[path = "fixtures/home.rs"]
mod home;
use stagehand::{
    backline::{prelude::Entry, *},
    discovery::{Source::*, Sources, discover},
    game::*,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn scratch() -> tempfile::TempDir {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&dir).unwrap();
    tempfile::tempdir_in(dir).unwrap()
}

// Independent expectations from the two install tables, not generated from the catalog under test.
fn layout(game: Game, root: &Path) -> PathBuf {
    let (starter, client) = match game {
        Game::Wuwa => (
            "Wuthering Waves.exe",
            "Client/Binaries/Win64/Client-Win64-Shipping.exe",
        ),
        Game::Zzz => ("ZenlessZoneZero.exe", "ZenlessZoneZero.exe"),
        Game::Example => ("Backline-Example.exe", "Backline-Example.exe"),
    };
    let bin = root.join(client).parent().unwrap().to_owned();
    fs::create_dir_all(&bin).unwrap();
    fs::write(root.join(starter), "starter").unwrap();
    fs::write(root.join(client), "client").unwrap();
    let description = game.description().unwrap();
    assert_eq!(description.path(Entry::Starter), Path::new(starter));
    assert_eq!(description.path(Entry::Client), Path::new(client));
    bin
}

fn idle() -> Snapshot {
    Snapshot::from_names([] as [&str; 0])
}

#[test]
fn fresh_install_defaults_to_one_way_in_only() {
    use serde_json::json;
    let request = json!({"action":"install","release":"26.1224.0"});
    let implicit: Operation = serde_json::from_value(request.clone()).unwrap();
    for op in [implicit, Operation::install("26.1224.0")] {
        assert_eq!(
            serde_json::to_value(op).unwrap(),
            json!({"action":"install","release":"26.1224.0","layout":"standalone"})
        );
    }
    for game in [Game::Wuwa, Game::Zzz] {
        assert!(
            game.runtime_layouts(Placement::GameLocal)
                .contains(&RuntimeLayout::Standalone)
        );
    }
    let mut explicit = request;
    explicit["layout"] = json!("proxy");
    let proxy: Operation = serde_json::from_value(explicit.clone()).unwrap();
    assert_eq!(serde_json::to_value(proxy).unwrap(), explicit);
    for invalid in [
        json!({"action":"migrate_layout"}),
        json!({"action":"ensure","release":"26.1224.0","layout":"standalone"}),
        json!({"action":"install","release":"26.1224.0","layout":null}),
    ] {
        assert!(serde_json::from_value::<Operation>(invalid).is_err());
    }
}

#[test]
fn recorded_first_no_reselection_or_ambiguous_parent() {
    for game in [Game::Wuwa, Game::Zzz] {
        let d = scratch();
        let first = d.path().join("Zenless Wuthering A");
        let second = d.path().join("Zenless Wuthering B");
        layout(game, &first);
        let mut sources = Sources {
            recorded: Some(d.path().join("stale")),
            manual: vec![d.path().into()],
            ..Default::default()
        };
        let found = discover(game, &sources, &idle()).unwrap();
        assert_eq!(found.problems[0].source, Recorded);
        assert_eq!(found.candidates[0].root, first.canonicalize().unwrap());
        layout(game, &second);
        let ambiguous = discover(game, &sources, &idle()).unwrap();
        assert!(ambiguous.candidates.is_empty());
        assert_eq!(ambiguous.problems[1].source, Manual);
        sources.recorded = Some(second.clone());
        sources.named.push(d.path().into());
        sources.manual = vec![first.clone(), second.join(".")];
        let found = discover(game, &sources, &idle()).unwrap();
        assert_eq!(found.candidates.len(), 2);
        assert_eq!(found.candidates[0].root, second.canonicalize().unwrap());
        assert_eq!(found.candidates[0].sources, [Recorded, Manual, Named]);
        assert_eq!(found.candidates[1].sources, [Manual, Named]);
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
        fs::remove_file(&found.candidates[0].client).unwrap();
        assert_eq!(
            discover(game, &sources, &idle()).unwrap().candidates.len(),
            1
        );
    }
}

#[test]
fn incomplete_or_active_survey_stops_before_layout_access() {
    let sources = Sources::default();
    for snapshot in [
        Snapshot::failed(io::ErrorKind::PermissionDenied.into()),
        Snapshot::from_names(["Client-Win64-Shipping.exe"]),
    ] {
        assert!(matches!(
            discover(Game::Wuwa, &sources, &snapshot),
            Err(Error::Held(_))
        ));
    }
}

#[test]
fn steam_manifests_and_known_name_fallback() {
    let d = scratch();
    let apps = d.path().join("steamapps");
    layout(Game::Wuwa, &apps.join("common/fixture"));
    layout(Game::Wuwa, &apps.join("common/Wuthering Waves"));
    fs::write(
        apps.join("appmanifest_42.acf"),
        r#""AppState" { "appid" "42" "installdir" "fixture" }"#,
    )
    .unwrap();
    let sources = Sources {
        steam: vec![d.path().into()],
        ..Default::default()
    };
    let survey = discover(Game::Wuwa, &sources, &idle()).unwrap();
    assert_eq!(survey.candidates.len(), 2);
    assert!(survey.candidates.iter().all(|c| c.sources == [Steam]));
    let hint = survey
        .candidates
        .iter()
        .find(|c| c.steam_folder_hint)
        .unwrap();
    assert!(hint.steam.is_empty());
}

#[test]
fn steam_keeps_distinct_routes_and_revalidates_saved_identity() {
    let d = scratch();
    let apps = d.path().join("steamapps");
    let root = apps.join("common/Wuthering Waves");
    layout(Game::Wuwa, &root);
    for id in [42, 43] {
        fs::write(
            apps.join(format!("appmanifest_{id}.acf")),
            format!(r#""AppState" {{ "appid" "{id}" "installdir" "Wuthering Waves" }}"#),
        )
        .unwrap();
    }
    let sources = Sources {
        recorded: Some(root),
        steam: vec![d.path().into()],
        ..Default::default()
    };
    let scan = || discover(Game::Wuwa, &sources, &idle()).unwrap();
    let result = scan();
    assert_eq!(result.candidates.len(), 1);
    let one = &result.candidates[0];
    assert_eq!(one.sources, [Recorded, Steam]);
    assert!(one.steam_folder_hint);
    assert_eq!(one.steam.len(), 2);
    assert_ne!(
        one.steam[0].identity.default_prefix,
        one.steam[1].identity.default_prefix
    );
    let saved = serde_json::to_value(&one.steam[0]).unwrap();
    let first = serde_json::from_value(saved["identity"].clone()).unwrap();
    assert_eq!(scan().steam_route(&first).unwrap().app_id().get(), 42);
    assert_eq!(first.prefix_id, None);
    fs::create_dir_all(&first.default_prefix).unwrap();
    assert!(matches!(scan().steam_route(&first), Err(Error::Stale)));
    let fresh = scan().candidates[0].steam[0].identity.clone();
    assert!(fresh.prefix_id.is_some());
    fs::rename(
        &first.default_prefix,
        first.default_prefix.with_file_name("previous"),
    )
    .unwrap();
    fs::create_dir(&first.default_prefix).unwrap();
    assert!(matches!(scan().steam_route(&fresh), Err(Error::Stale)));
    fs::remove_file(apps.join("appmanifest_43.acf")).unwrap();
    assert!(matches!(
        scan().steam_route(&one.steam[1].identity),
        Err(Error::Stale)
    ));
}

#[cfg(windows)]
#[test]
fn kuro_record_identifies_an_install_but_cannot_dispatch_or_confirm_a_runtime() {
    use prelude::{Activity as Observed, Handoff, Launch, LaunchError, Route};
    let d = scratch();
    let parent = d.path().join("Kuro fixture");
    let root = parent.join("Wuthering Waves Game");
    let bin = layout(Game::Wuwa, &root);
    let record = d.path().join("record.json");
    let data = serde_json::json!({"path":parent}).to_string();
    fs::write(&record, &data).unwrap();
    let sources = Sources {
        kuro: vec![record.clone()],
        ..Default::default()
    };
    // Unregistered inert layouts, synthetic process observations only.
    let scan = || discover(Game::Wuwa, &sources, &idle()).unwrap();
    let survey = scan();
    assert!(survey.problems.is_empty());
    let [candidate] = survey.candidates.as_slice() else {
        panic!("expected one root")
    };
    assert_eq!(candidate.sources, [Kuro]);
    assert_eq!(candidate.root, root.canonicalize().unwrap());
    assert_eq!(
        candidate.client.parent().unwrap(),
        bin.canonicalize().unwrap()
    );
    let game = Game::Wuwa.description().unwrap();
    let target = prelude::Target::windows(game.at(&candidate.root).unwrap());
    assert!(matches!(
        Launch::new(target, Route::External).prepare(),
        Err(LaunchError::Unsupported(_))
    ));

    // Discovery alone cannot distinguish a complete deployment from one marker.
    for name in [
        "version.dll",
        "d3d12.dll",
        "dxgi.dll",
        "dxcompiler.dll",
        "overtone.settings.json",
    ] {
        fs::write(bin.join(name), "inert").unwrap();
        let fresh = scan();
        assert_eq!(fresh.candidates.len(), 1);
        assert_eq!(fresh.candidates[0].directory_id, candidate.directory_id);
    }

    let mut watch = Handoff::new();
    for (image, expected, seen) in [
        (Some("Wuthering Waves.exe"), Observed::Running, false),
        (None, Observed::Unknown, false),
        (Some("Client-Win64-Shipping.exe"), Observed::Running, true),
        (None, Observed::Idle, true),
    ] {
        let snapshot = Snapshot::from_names(image);
        assert_eq!(watch.observe(&game, &snapshot), expected);
        assert_eq!(watch.seen_client(), seen);
    }
    // The launcher could change a parent record's meaning during a repair.
    layout(Game::Wuwa, &parent.join("Second install"));
    let ambiguous = scan();
    assert!(ambiguous.candidates.is_empty());
    assert_eq!(ambiguous.problems[0].source, Kuro);
    assert_eq!(fs::read_to_string(record).unwrap(), data);
}

#[cfg(windows)]
#[test]
fn explicit_launcher_records_and_denied_access() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = scratch();
    for game in [Game::Wuwa, Game::Zzz] {
        let root = d.path().join(format!("{game:?}"));
        layout(game, &root);
        let file = d.path().join("record.json");
        fs::write(
            &file,
            serde_json::json!({"path":root,"InstallLocation":root}).to_string(),
        )
        .unwrap();
        let sources = Sources {
            kuro: vec![file.clone()],
            epic: vec![file.clone()],
            hoyoplay: vec![root],
            ..Default::default()
        };
        let survey = discover(game, &sources, &idle()).unwrap();
        assert_eq!(
            survey.candidates[0].sources,
            [if game == Game::Wuwa { Kuro } else { Hoyoplay }, Epic]
        );
        let _deny = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(file)
            .unwrap();
        assert!(
            discover(game, &sources, &idle())
                .unwrap()
                .problems
                .iter()
                .any(|e| e.source == Epic)
        );
    }
}

fn registered(dir: &Path, game: Game) -> (Deployment, Selection, PathBuf) {
    let target = Target {
        root: dir.join("one"),
        library: dir.join("mods"),
        game,
        placement: Placement::GameLocal,
        environment: Environment::Windows,
    };
    let bin = layout(game, &target.root);
    fs::create_dir(&target.library).unwrap();
    fs::write(target.library.join("profile"), "save").unwrap();
    #[cfg(windows)]
    if game == Game::Wuwa {
        return bind(home::store(), target, bin);
    }
    bind(Deployment::open(dir.join("state")).unwrap(), target, bin)
}

fn bind(store: Deployment, target: Target, bin: PathBuf) -> (Deployment, Selection, PathBuf) {
    let id = store.register(target.clone()).unwrap().id().to_owned();
    let users = [(id.clone(), ["timbre".into()].into())].into();
    (
        store,
        Selection {
            id,
            target,
            owner: Owner::Backline,
            users,
        },
        bin,
    )
}

fn retire() -> Operation {
    Operation::Retire {
        product: "timbre".into(),
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires detached signed import in target/copy-review/signed"]
fn signed_zzz_uses_the_same_fresh_install_default() {
    let d = scratch();
    let (store, selection, bin) = registered(d.path(), Game::Zzz);
    let import = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/copy-review/signed");
    let install = Operation::install("26.1224.0");
    let Operation::Install { release, layout } = &install else {
        unreachable!()
    };
    let source = store.source(selection.target.game, Some(*layout)).unwrap();
    use stagehand::{
        products::{self, Bin, Request, Runtime},
        release::{self, Product, Stamp},
    };
    let products = Bin::create(&d.path().join("products")).unwrap();
    assert!(store.accepted_catalog().unwrap().is_none());
    // Backline advanced its floor, despite refusing the missing runtime.
    assert!(source.resolve("0.0.0", &import).is_err());
    let accepted = store.accepted_catalog().unwrap().unwrap();
    let mut request = Request {
        priority: vec![Product::Runtime],
        runtime: Some(Runtime::fresh(Game::Zzz)),
        ..Default::default()
    };
    let plan_set = products.resolve_set(&request, Some(&store)).unwrap();
    assert_eq!(plan_set.stamp.sequence, accepted.sequence());
    assert_eq!(plan_set.stamp.digest, accepted.digest());
    assert_eq!(
        products.inspect().unwrap().stamp.as_ref(),
        Some(&plan_set.stamp)
    );
    assert_eq!(plan_set.runtime.as_ref().unwrap().version(), release);
    for seq in [accepted.sequence(), accepted.sequence() + 1] {
        request.floors = vec![Stamp {
            sequence: seq,
            digest: "0".repeat(64),
        }];
        assert!(matches!(
            products.resolve_set(&request, Some(&store)),
            Err(products::Error::Release(release::Error::Replay))
        ));
    }
    request.floors.clear();
    let stage = || {
        products.stage_set(
            &request,
            Some(&store),
            &plan_set.revision,
            &import,
            &Default::default(),
            |_, _| panic!(),
        )
    };
    // Damage only the disposable store. It cannot be treated as a first run.
    let cached = d.path().join("state/objects").join(accepted.digest());
    let original = fs::read(&cached).unwrap();
    assert_eq!(original, accepted.signed().0);
    fs::write(&cached, b"foreign").unwrap();
    assert!(matches!(stage(), Err(products::Error::Deployment(_))));
    assert!(!bin.join("d3d12.dll").exists());
    fs::write(&cached, original).unwrap();
    let resolved = stage().unwrap().runtime.unwrap();
    assert_eq!(Some(&resolved), plan_set.runtime.as_ref());
    // Direct Backline parity only. This pin does not supply ZZZ checkpoint inventories.
    let review = products
        .review_runtime(&request, &store, &plan_set.revision, &selection)
        .unwrap();
    assert_eq!(
        review.revision,
        plan(&store, &selection, install).unwrap().revision
    );
    assert!(review.deployment.as_ref().unwrap().local.is_none());
    assert!(review.blockers.is_empty());
    let preview = review.deployment.unwrap();
    assert_eq!(preview.layout, Some(RuntimeLayout::Standalone));
    let target = store.target(&selection.id).unwrap();
    target
        .apply(
            Intent::Install {
                release: resolved.version().into(),
                layout: RuntimeLayout::Standalone,
            },
            &preview.revision,
        )
        .unwrap();
    assert_eq!(
        fs::read(bin.join("d3d12.dll")).unwrap(),
        fs::read(import.join("overtone-d3d12-runtime.dll")).unwrap()
    );
    assert!(!bin.join("version.dll").exists() && !bin.join("dxgi.dll").exists());
    let removal = plan(&store, &selection, retire()).unwrap();
    assert!(removal.blockers.is_empty());
    target
        .apply(Intent::Remove, &removal.deployment.unwrap().revision)
        .unwrap();
    assert_eq!(fs::read_dir(bin).unwrap().count(), 1);
    assert_eq!(
        fs::read(selection.target.library.join("profile")).unwrap(),
        b"save"
    );
}

#[cfg(windows)]
#[test]
#[ignore = "requires detached signed import in target/copy-review/signed"]
fn signed_native_install_repair_and_retirement() {
    if home::spawned() {
        return;
    }
    use stagehand::{
        native::{self, Outcome},
        removal,
    };
    let d = scratch();
    let (store, mut selection, bin) = registered(d.path(), Game::Wuwa);
    selection
        .users
        .insert(selection.id.clone(), [native::PROVIDER.into()].into());
    let import = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/copy-review/signed");
    let install = Operation::install("26.1224.0");
    native::stage(&store, &selection, &install, &import).unwrap();
    let compiler = bin.join("dxcompiler.dll");
    let schema = bin.join("overtone.settings.json");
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
    let saved = approval(install);
    let mut shared = selection.clone();
    shared
        .users
        .get_mut(&shared.id)
        .unwrap()
        .insert("timbre".into());
    assert!(native::apply(&store, &shared, &saved, |_| panic!()).is_err());
    assert_eq!(fs::read(&compiler).unwrap(), b"game original");
    assert_eq!(
        native::apply(&store, &selection, &saved, |_| true).unwrap(),
        Outcome::Committed
    );
    assert_eq!(
        native::reconcile(&store, &selection, &saved).unwrap(),
        Outcome::Committed
    );
    let current = inspect(&store, &selection).unwrap();
    assert_eq!(current.status.layout, Some(RuntimeLayout::Standalone));
    assert!(current.status.rollback_release.is_none());
    let keep = approval(Operation::Ensure {
        release: "26.1224.0".into(),
    });
    assert_eq!(
        native::apply(&store, &selection, &keep, |_| true).unwrap(),
        Outcome::Unchanged
    );
    assert!(plan(&store, &selection, Operation::RollbackLayout).is_err());
    fs::remove_file(&schema).unwrap();
    let missing = plan(&store, &selection, Operation::Repair).unwrap();
    assert!(matches!(missing.disposition, Disposition::Blocked));
    assert!(native::checkpoint(&missing).is_err());
    fs::copy(import.join("overtone.settings.json"), &schema).unwrap();
    fs::remove_file(bin.join("d3d12.dll")).unwrap();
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
    let approved = removal::review(&store, &retirement)
        .unwrap()
        .revision
        .unwrap();
    let fresh = removal::recheck(&store, &retirement, &approved).unwrap();
    let removal::Target::Reviewed { review } = &fresh.targets[0] else {
        panic!("expected game review")
    };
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
    assert_eq!(fs::read_dir(bin).unwrap().count(), 3);
    assert_eq!(
        fs::read(selection.target.library.join("profile")).unwrap(),
        b"save"
    );
}

#[cfg(windows)]
#[test]
fn legacy_occupants_are_not_adopted_and_patches_invalidate_review() {
    if home::spawned() {
        return;
    }
    use std::os::windows::fs::OpenOptionsExt;
    for game in [Game::Wuwa, Game::Zzz] {
        let d = scratch();
        let (store, mut s, bin) = registered(d.path(), game);
        let mut legacy = vec![
            ("dxcompiler.dll", "a compiler"),
            ("overtone.settings.json", "{}"),
            (
                "d3d12.dll",
                if game == Game::Zzz {
                    "OvertoneD3d12Runtime"
                } else {
                    "OvertoneD3d12Stub"
                },
            ),
        ];
        if game == Game::Wuwa {
            legacy.extend([
                ("dxgi.dll", "OvertoneNativeBackend"),
                ("version.dll", "OvertoneStartStub"),
                ("dxgi.reshade.dll", "ReShade ReShadeRegisterAddon"),
                ("winmm.dll", "OptiScaler"),
            ]);
        }
        for (file, bytes) in &legacy {
            fs::write(bin.join(file), bytes).unwrap();
        }
        let backup = bin.join("overtone-chain/kept/game/dxcompiler.dll");
        fs::create_dir_all(backup.parent().unwrap()).unwrap();
        fs::write(&backup, "original game compiler").unwrap();
        s.owner = Owner::Legacy;
        let before = plan(&store, &s, retire()).unwrap();
        assert!(before.blockers.contains(&Blocker::OwnerUnconfirmed));
        assert!(before.blockers.contains(&Blocker::RegistrationOnly));
        assert!(before.inspection.slots.iter().all(|slot| !slot.owned));
        for (name, bytes) in &legacy {
            assert!(
                before
                    .inspection
                    .slots
                    .iter()
                    .any(|slot| slot.name == *name && slot.sha256.is_some())
            );
            assert_eq!(fs::read(bin.join(name)).unwrap(), bytes.as_bytes());
        }
        if game == Game::Wuwa {
            assert!(before.inspection.conflicts.contains(&"dxgi.reshade.dll"))
        }
        recheck(&store, &s, retire(), &before.revision).unwrap();
        let compiler = bin.join("dxcompiler.dll");
        fs::write(&compiler, "game patch").unwrap();
        assert!(matches!(
            recheck(&store, &s, retire(), &before.revision),
            Err(Error::Stale)
        ));
        assert_eq!(fs::read(&backup).unwrap(), b"original game compiler");
        assert_eq!(fs::read(&compiler).unwrap(), b"game patch");
        let _deny = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(compiler)
            .unwrap();
        assert!(inspect(&store, &s).is_err());
    }
}

#[test]
fn only_backline_deploys_the_demo_and_shared_users_prevent_removal() {
    let d = scratch();
    let (store, mut s, bin) = registered(d.path(), Game::Example);
    let install = store.target(&s.id).unwrap();
    store.stage(Game::Example, "demo-1", d.path()).unwrap();
    let ensure = Intent::Ensure {
        release: "demo-1".into(),
    };
    let slot = bin.join("backline-example.txt");
    let stale = install.plan(ensure.clone()).unwrap();
    fs::write(&slot, "foreign").unwrap();
    assert!(matches!(stale.apply(&install), Err(Error::Stale)));
    assert_eq!(fs::read(&slot).unwrap(), b"foreign");
    fs::remove_file(&slot).unwrap();
    install.plan(ensure).unwrap().apply(&install).unwrap();
    let final_user = plan(&store, &s, retire()).unwrap();
    assert!(final_user.blockers.is_empty());
    assert_eq!(
        final_user.deployment.unwrap().steps[0].action,
        Action::Remove
    );
    s.users.get_mut(&s.id).unwrap().insert("overtone".into());
    assert!(matches!(
        recheck(&store, &s, retire(), &final_user.revision),
        Err(Error::Stale)
    ));
    let shared = plan(&store, &s, retire()).unwrap();
    assert!(matches!(shared.disposition, Disposition::DetachProduct));
    assert!(shared.deployment.is_none());
    for owner in [Owner::Unknown, Owner::PendingTransfer, Owner::Legacy] {
        s.owner = owner;
        assert!(matches!(
            plan(&store, &s, retire()).unwrap().disposition,
            Disposition::Blocked
        ));
    }
    assert_eq!(fs::read(&slot).unwrap(), b"demo-1");
    s.users.get_mut(&s.id).unwrap().remove("overtone");
    s.owner = Owner::Backline;
    recheck(&store, &s, retire(), &final_user.revision).unwrap();
    install
        .apply(
            Intent::Remove,
            &plan(&store, &s, retire())
                .unwrap()
                .deployment
                .unwrap()
                .revision,
        )
        .unwrap();
    assert!(!slot.exists());
    assert_eq!(fs::read(s.target.library.join("profile")).unwrap(), b"save");
    s.target.library = bin;
    assert!(matches!(inspect(&store, &s), Err(Error::Stale)));
    install.unregister().unwrap();
    assert!(inspect(&store, &s).is_err());
}

#[test]
fn removal_checks_all_games_and_only_the_requested_scope() {
    use stagehand::removal::{self, Check::*, Scope::*};
    let d = scratch();
    let (store, mut first, bin) = registered(d.path(), Game::Example);
    let mut second = first.target.clone();
    second.root = d.path().join("two");
    let other_bin = layout(Game::Example, &second.root);
    let (_, second, _) = bind(store.clone(), second, other_bin.clone());
    store.stage(Game::Example, "demo-1", d.path()).unwrap();
    for game in [&first, &second] {
        let install = store.target(&game.id).unwrap();
        install
            .plan(Intent::Ensure {
                release: "demo-1".into(),
            })
            .unwrap()
            .apply(&install)
            .unwrap();
    }
    first
        .users
        .get_mut(&first.id)
        .unwrap()
        .insert("overtone".into());
    let mut request = removal::Request {
        product: "timbre".into(),
        scope: Games,
        games: vec![first.clone(), second],
    };
    let report = removal::review(&store, &request).unwrap();
    let approved = report.revision.unwrap();
    let summary = serde_json::to_value(&report.targets).unwrap();
    assert_eq!(summary[0]["review"]["disposition"], "detach_product");
    assert_eq!(summary[1]["review"]["disposition"], "review_deployment");
    removal::recheck(&store, &request, &approved).unwrap();
    for (blender, clients) in [(Busy, Ready), (Unknown, Absent), (Absent, Unknown)] {
        request.scope = Everything { blender, clients };
        assert!(
            removal::review(&store, &request)
                .unwrap()
                .revision
                .is_none()
        );
    }
    request.scope = Everything {
        blender: Absent,
        clients: Ready,
    };
    assert!(matches!(
        removal::recheck(&store, &request, &approved),
        Err(Error::Stale)
    ));
    let full = removal::review(&store, &request).unwrap().revision.unwrap();
    request.games[0].target.library = d.path().join("changed");
    request.games[1].owner = Owner::Legacy;
    assert!(matches!(
        removal::recheck(&store, &request, &full),
        Err(Error::Stale)
    ));
    let blocked = removal::review(&store, &request).unwrap();
    assert!(blocked.revision.is_none());
    assert!(matches!(blocked.targets[0], removal::Target::Failed { .. }));
    assert!(
        matches!(&blocked.targets[1],removal::Target::Reviewed { review } if matches!(review.disposition, Disposition::Blocked))
    );
    request.games.push(first.clone());
    assert!(matches!(
        removal::review(&store, &request),
        Err(Error::Record)
    ));
    request.games = vec![first];
    request.games[0]
        .users
        .insert("another".into(), ["timbre".into()].into());
    assert!(matches!(
        removal::review(&store, &request),
        Err(Error::Record)
    ));
    for dir in [bin, other_bin] {
        assert_eq!(
            fs::read(dir.join("backline-example.txt")).unwrap(),
            b"demo-1"
        );
    }
    assert_eq!(
        fs::read(request.games[0].target.library.join("profile")).unwrap(),
        b"save"
    );
}

#[test]
fn cli_rechecks_review_and_refuses_newer_requests() {
    use serde_json::{Value, json};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    fn invoke(request: &Value) -> Value {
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
        let reply = child.wait_with_output().unwrap();
        let value: Value = serde_json::from_slice(&reply.stdout).unwrap();
        assert_eq!(reply.status.success(), value.get("result").is_some());
        value
    }
    let dir = scratch();
    let (store, s, bin) = registered(dir.path(), Game::Example);
    let survey = json!({"command":"discover","version":1,"game":"example",
        "sources":{"recorded":s.target.root},"store":dir.path().join("state")});
    assert_eq!(
        invoke(&survey)["result"]["candidates"][0]["bindings"],
        json!([s.id])
    );
    let mut missing = survey.clone();
    missing["store"] = json!(dir.path().join("absent"));
    assert!(invoke(&missing).get("error").is_some());
    assert!(!dir.path().join("absent").exists());
    store.stage(Game::Example, "demo-1", dir.path()).unwrap();
    let mut removal = json!({"version":1,"command":"review_removal","store":dir.path().join("state"),
        "request":{"product":"timbre","scope":{"kind":"everything","blender":"busy","clients":"absent"},"games":[s]}});
    let blocked = invoke(&removal);
    assert_eq!(
        blocked["result"]["targets"][0]["review"]["disposition"],
        "blocked"
    );
    assert!(blocked["result"]["revision"].is_null());
    removal["request"]["scope"]
        .as_object_mut()
        .unwrap()
        .remove("blender");
    assert_eq!(invoke(&removal)["error"], "record_invalid");
    let migration = json!({"version":1,"command":"review","selection":s,"store":dir.path().join("state"),
        "operation":{"action":"migrate","release":"demo-1","addons":[]}});
    let preview = invoke(&migration);
    assert_eq!(preview["result"]["disposition"], "blocked");
    assert!(preview["result"]["deployment"]["revision"].is_string());
    assert!(!bin.join("backline-example.txt").exists());
    let mut request = json!({"version":1,"command":"review","selection":s,"store":dir.path().join("state"),"operation":retire()});
    let reply = invoke(&request);
    assert_eq!(
        reply["result"]["revision"],
        plan(&store, &s, retire()).unwrap().revision
    );
    request["revision"] = reply["result"]["revision"].clone();
    fs::write(bin.join("backline-example.txt"), "unmanaged").unwrap();
    assert_eq!(invoke(&request)["error"], "stale_plan");
    request["version"] = json!(2);
    assert_eq!(invoke(&request)["error"], "record_invalid");
    assert_eq!(
        fs::read(bin.join("backline-example.txt")).unwrap(),
        b"unmanaged"
    );
}
