//! Cross-check Stagehand reviews and the deployment owner's receipts on inert files.
use stagehand::{
    backline::*,
    game::{self, Blocker, Disposition, Operation, Owner, Selection},
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{self, Command},
    sync::Mutex,
};

const GAME: Game = Game::Example;
const SLOT: &str = "backline-example.txt";
const A: &str = "demo-1";
const B: &str = "demo-2";
const SAVED: &[(&str, &[u8])] = &[
    ("game/Backline-Example.exe", b"inert"),
    ("game/original.txt", b"original"),
    ("game/settings.json", b"{}"),
    ("library/mods/nested/model", b"user content"),
    ("library/archive/source.zip", b"archive"),
    ("library/profiles/selected", b"profile"),
];

// Keep fork/exec in the interruption probe away from the other tests' live locks.
static SERIAL: Mutex<()> = Mutex::new(());

fn scratch_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("target")
}

fn fixture(placement: Placement) -> (tempfile::TempDir, Selection) {
    fs::create_dir_all(scratch_root()).unwrap();
    let dir = tempfile::Builder::new()
        .prefix("lifecycle-")
        .tempdir_in(scratch_root())
        .unwrap();
    for (name, data) in SAVED {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
    let target = Target {
        game: GAME,
        root: dir.path().join("game"),
        library: dir.path().join("library"),
        #[cfg(not(target_os = "linux"))]
        environment: Environment::Windows,
        #[cfg(target_os = "linux")]
        environment: prefix(dir.path(), "first"),
        placement,
    };
    let store = open(dir.path());
    let id = store.register(target.clone()).unwrap().id().to_owned();
    let selection = Selection {
        users: [(id.clone(), ["one".into()].into())].into(),
        id,
        target,
        owner: Owner::Backline,
    };
    (dir, selection)
}

#[cfg(target_os = "linux")]
fn prefix(base: &Path, name: &str) -> Environment {
    use std::os::unix::fs::symlink;
    let prefix = base.join(name);
    for folder in ["Roaming", "Local"] {
        fs::create_dir_all(prefix.join("drive_c/users/fixture/AppData").join(folder)).unwrap();
    }
    let drives = prefix.join("dosdevices");
    fs::create_dir(&drives).unwrap();
    symlink("../drive_c", drives.join("c:")).unwrap();
    symlink(base, drives.join("d:")).unwrap();
    Environment::Proton {
        prefix,
        guest_user: "fixture".into(),
    }
}

fn open(base: &Path) -> Deployment {
    Deployment::open(base.join("state")).unwrap()
}

fn preserved(base: &Path, game_files: usize) {
    for (name, data) in SAVED {
        assert_eq!(fs::read(base.join(name)).unwrap(), *data, "{name}");
    }
    assert_eq!(fs::read_dir(base.join("game")).unwrap().count(), game_files);
}

fn ensure(version: &str) -> Intent {
    Intent::Ensure {
        release: version.into(),
    }
}

fn retire() -> Operation {
    Operation::Retire {
        product: "one".into(),
    }
}

// Stagehand only previews. Backline independently owns this disposable registration.
// Provisioning and repairing a damaged external copy remain owner-only decisions.
fn change(base: &Path, selection: &Selection, intent: Intent, blockers: &[Blocker]) {
    let store = open(base);
    let operation = match &intent {
        Intent::Ensure { release } => Operation::Ensure {
            release: release.clone(),
        },
        Intent::Repair => Operation::Repair,
        Intent::Remove => retire(),
        _ => unreachable!(),
    };
    let review = game::plan(&store, selection, operation.clone()).unwrap();
    assert_eq!(review.blockers, blockers);
    assert!(matches!(
        (&review.disposition, blockers.is_empty()),
        (Disposition::ReviewDeployment, true) | (Disposition::Blocked, false)
    ));
    let next = open(base);
    let fresh = game::recheck(&next, selection, operation, &review.revision).unwrap();
    let install = next.target(&selection.id).unwrap();
    let plan = install.plan(intent).unwrap();
    assert!(plan.ready() && plan.changed());
    assert_eq!(plan.revision, fresh.deployment.unwrap().revision);
    let result = plan.apply(&install).unwrap();
    assert_eq!(result.generation, review.status.generation + 1);
    let after = game::inspect(&open(base), selection).unwrap();
    assert_eq!(after.status.generation, result.generation);
    assert_eq!(after.status.last_revision.as_ref(), Some(&plan.revision));
}

fn verify_selection(base: &Path, selection: &Selection, version: &str) -> Activation {
    let store = open(base);
    let install = store.target(&selection.id).unwrap();
    let checked = game::inspect(&store, selection).unwrap();
    assert_eq!(checked.status.release.as_deref(), Some(version));
    assert!(
        checked
            .inspection
            .slots
            .iter()
            .all(|slot| slot.owned && !slot.drifted)
    );
    assert!(!install.plan(ensure(version)).unwrap().changed());
    let hold = install
        .prepare_activation(version, &LaunchProfile::default())
        .unwrap();
    let activation = hold.activation.unwrap();
    assert_eq!(activation.release.version(), version);
    assert_eq!(activation.target, selection.id);
    assert!(
        activation
            .directory
            .starts_with(base.join("state").canonicalize().unwrap())
    );
    assert_eq!(
        fs::read(activation.directory.join(SLOT)).unwrap(),
        version.as_bytes()
    );
    let manifest = fs::read(&activation.manifest).unwrap();
    assert_eq!(manifest, serde_json::to_vec(&activation.release).unwrap());
    let digest = ring::digest::digest(&ring::digest::SHA256, &manifest);
    assert_eq!(hex::encode(digest), activation.manifest_sha256);
    assert!(matches!(
        install.plan(Intent::Remove),
        Err(Error::Held(Activity::Prepared))
    ));
    install.cancel(&hold.token).unwrap();
    preserved(base, 3);
    activation
}

#[test]
fn kuro_local_files_invalidate_external_upgrade_and_prevent_activation() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    // Use Example's inert releases and the same on-disk graphics check as WuWa.
    let (dir, selection) = fixture(Placement::ManagedExternal);
    let base = dir.path();
    let store = open(base);
    for version in [A, B] {
        store.stage(GAME, version, base).unwrap();
    }
    change(base, &selection, ensure(A), &[Blocker::RegistrationOnly]);
    let first = verify_selection(base, &selection, A);
    let install = store.target(&selection.id).unwrap();
    let profile = LaunchProfile::default();
    let operation = Operation::Ensure { release: B.into() };
    let review = game::plan(&store, &selection, operation.clone()).unwrap();
    assert!(review.blockers.is_empty());
    let approved = install.plan(ensure(B)).unwrap();
    assert_eq!(approved.revision, review.deployment.unwrap().revision);

    // Even a previously prepared activation must recheck the client directory.
    let mut hold = Some(install.prepare_activation(A, &profile).unwrap());
    let mut local = vec![];
    for name in ["version.dll", "d3d12.dll", "dxgi.dll"] {
        local.push(name);
        fs::write(selection.target.root.join(name), "inert").unwrap();
        if let Some(reservation) = hold.take() {
            assert!(matches!(
                install.begin_activation(&reservation.token, &profile),
                Err(Error::Blocked)
            ));
            install.cancel(&reservation.token).unwrap();
        }
        let blocked = game::plan(&store, &selection, operation.clone()).unwrap();
        assert_eq!(blocked.blockers, [Blocker::Conflict]);
        let steps = blocked.deployment.unwrap().steps;
        assert_eq!(
            steps.iter().filter(|s| s.action == Action::Block).count(),
            local.len()
        );
        for file in &local {
            assert!(steps.iter().any(|s| s.name == *file
                && s.action == Action::Block
                && s.reason == Some("graphics_occupant")));
            assert_eq!(
                fs::read(selection.target.root.join(file)).unwrap(),
                b"inert"
            );
        }
        assert!(matches!(
            game::recheck(&store, &selection, operation.clone(), &review.revision),
            Err(Error::Stale)
        ));
        assert!(matches!(approved.apply(&install), Err(Error::Stale)));
        assert!(matches!(
            install.prepare_activation(A, &profile),
            Err(Error::Blocked)
        ));
        let status = game::inspect(&store, &selection).unwrap().status;
        assert_eq!(status.generation, review.status.generation);
        assert_eq!(status.release.as_deref(), Some(A));
        assert_eq!(fs::read(first.directory.join(SLOT)).unwrap(), A.as_bytes());
        preserved(base, 3 + local.len());
    }
    // Only the fixture owner withdraws the markers. No implicit placement switch.
    for file in local {
        fs::remove_file(selection.target.root.join(file)).unwrap();
    }
    assert_eq!(
        verify_selection(base, &selection, A).directory,
        first.directory
    );
    change(base, &selection, ensure(B), &[]);
    verify_selection(base, &selection, B);
}

#[test]
fn kuro_local_files_cannot_be_declared_as_independent_tools_for_wuwa() {
    for resource in [Resource::Version, Resource::D3d12, Resource::Dxgi] {
        let profile = LaunchProfile {
            tools: vec![GraphicsTool {
                id: "fixture".into(),
                api: Some(GraphicsApi::D3d12),
                claims: vec![resource],
            }],
            ..Default::default()
        };
        assert_eq!(
            profile.conflicts(Game::Wuwa).unwrap(),
            [Conflict::Exclusive {
                resource,
                owners: vec!["runtime".into(), "fixture".into()],
            }]
        );
    }
}

#[test]
fn upgrade_rollback_repair_then_retire_preserves_the_original_and_the_damaged_copy() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, mut selection) = fixture(Placement::ManagedExternal);
    let base = dir.path();
    let store = open(base);
    for version in [A, B] {
        store.stage(GAME, version, base).unwrap();
    }
    change(base, &selection, ensure(A), &[Blocker::RegistrationOnly]);
    let first = verify_selection(base, &selection, A);
    let stale = game::plan(&store, &selection, retire()).unwrap();
    change(base, &selection, ensure(B), &[]);
    let upgraded = verify_selection(base, &selection, B);
    assert_ne!(first.directory, upgraded.directory);
    let old_gc = store.collection(GAME).unwrap();
    change(base, &selection, ensure(A), &[]);
    assert_eq!(
        verify_selection(base, &selection, A).directory,
        first.directory
    );
    assert!(matches!(
        store.collect(GAME, &old_gc.revision),
        Err(Error::Stale)
    ));
    assert!(matches!(
        game::recheck(&store, &selection, retire(), &stale.revision),
        Err(Error::Stale)
    ));

    let install = store.target(&selection.id).unwrap();
    let healthy = install.plan(Intent::Repair).unwrap();
    let damaged = first.directory.join(SLOT);
    fs::write(&damaged, "foreign edit").unwrap();
    assert!(matches!(healthy.apply(&install), Err(Error::Stale)));
    assert!(
        install
            .prepare_activation(A, &LaunchProfile::default())
            .is_err()
    );
    change(base, &selection, Intent::Repair, &[Blocker::Conflict]);
    let repaired = verify_selection(base, &selection, A);
    assert_ne!(first.directory, repaired.directory);

    let last = game::plan(&store, &selection, retire()).unwrap();
    selection
        .users
        .get_mut(&selection.id)
        .unwrap()
        .insert("two".into());
    assert!(matches!(
        game::recheck(&store, &selection, retire(), &last.revision),
        Err(Error::Stale)
    ));
    let shared = game::plan(&store, &selection, retire()).unwrap();
    assert!(matches!(shared.disposition, Disposition::DetachProduct));
    assert!(shared.deployment.is_none());
    assert!(matches!(install.unregister(), Err(Error::Blocked)));
    selection
        .users
        .get_mut(&selection.id)
        .unwrap()
        .remove("two");
    change(base, &selection, Intent::Remove, &[]);
    install.unregister().unwrap();
    assert!(store.target(&selection.id).is_err());
    let gc = store.collection(GAME).unwrap();
    assert_eq!(gc.preserved.len(), 1);
    store.collect(GAME, &gc.revision).unwrap();
    assert!(!upgraded.directory.exists() && !repaired.directory.exists());
    assert_eq!(fs::read(&damaged).unwrap(), b"foreign edit");
    preserved(base, 3);
}

#[test]
fn local_borrowed_file_cannot_be_upgraded_or_deleted() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, selection) = fixture(Placement::GameLocal);
    let base = dir.path();
    let slot = selection.target.root.join(SLOT);
    fs::write(&slot, A).unwrap();
    let store = open(base);
    for version in [A, B] {
        store.stage(GAME, version, base).unwrap();
    }
    let install = store.target(&selection.id).unwrap();
    assert_eq!(
        install.plan(ensure(A)).unwrap().steps[0].action,
        Action::Borrow
    );
    change(base, &selection, ensure(A), &[Blocker::RegistrationOnly]);
    let upgrade = install.plan(ensure(B)).unwrap();
    assert!(!upgrade.ready());
    assert!(matches!(upgrade.apply(&install), Err(Error::Blocked)));
    change(base, &selection, Intent::Remove, &[]);
    install.unregister().unwrap();
    assert_eq!(fs::read(&slot).unwrap(), A.as_bytes());
    preserved(base, 4);
}

#[cfg(target_os = "linux")]
#[test]
fn detach_one_prefix_keep_the_other_until_final_retirement() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, mut selection) = fixture(Placement::ManagedExternal);
    let base = dir.path();
    let store = open(base);
    store.stage(GAME, A, base).unwrap();
    change(base, &selection, ensure(A), &[Blocker::RegistrationOnly]);
    let runtime = verify_selection(base, &selection, A);
    let primary = store.target(&selection.id).unwrap();
    let old = primary.plan(Intent::Remove).unwrap();
    let target = Target {
        environment: prefix(base, "second"),
        ..selection.target.clone()
    };
    let second = primary.attach(target.clone()).unwrap();
    assert!(matches!(old.apply(&primary), Err(Error::Stale)));
    assert!(!primary.plan(Intent::Remove).unwrap().ready());
    selection
        .users
        .insert(second.id().into(), ["one".into()].into());
    let review = game::plan(&store, &selection, retire()).unwrap();
    assert!(matches!(review.disposition, Disposition::UnregisterBinding));
    assert!(review.deployment.is_none());
    game::recheck(&store, &selection, retire(), &review.revision).unwrap();
    primary.unregister().unwrap();
    assert!(store.target(primary.id()).is_err());
    selection.users.remove(primary.id());
    selection.id = second.id().into();
    selection.target = target;
    assert_eq!(
        verify_selection(base, &selection, A).directory,
        runtime.directory
    );
    change(base, &selection, Intent::Remove, &[]);
    second.unregister().unwrap();
    assert!(store.target(second.id()).is_err());
    assert_eq!(store.collection(GAME).unwrap().removable.len(), 1);
    preserved(base, 3);
}

#[test]
fn interrupted_upgrade_reopens_at_a_before_retrying_b() {
    const CHILD: &str = "STAGEHAND_TEST_INTERRUPTED_UPGRADE";
    const REVISION: &str = "STAGEHAND_TEST_UPGRADE_REVISION";
    const POINT: &str = "STAGEHAND_TEST_UPGRADE_STOP";
    const INTERRUPTED: i32 = 42;
    const LOST_REPLY: i32 = 43;
    if let Ok(id) = std::env::var(CHILD) {
        let base = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(
            base.parent().unwrap(),
            scratch_root().canonicalize().unwrap()
        );
        assert!(
            base.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("lifecycle-")
        );
        let install = open(&base).target(&id).unwrap();
        let revision = std::env::var(REVISION).unwrap();
        let point = std::env::var(POINT).unwrap();
        assert!(matches!(point.as_str(), "publishing" | "committed"));
        install
            .apply_with_progress(ensure(B), &revision, |progress| {
                assert_eq!(progress.name, SLOT);
                if point == "publishing" {
                    process::exit(INTERRUPTED)
                }
                true
            })
            .unwrap();
        process::exit(LOST_REPLY);
    }

    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, selection) = fixture(Placement::ManagedExternal);
    let base = dir.path();
    open(base).stage(GAME, A, base).unwrap();
    change(base, &selection, ensure(A), &[Blocker::RegistrationOnly]);
    let old = verify_selection(base, &selection, A);
    assert!(matches!(
        open(base).stage_with_progress(GAME, B, base, |_| false),
        Err(Error::Cancelled)
    ));
    open(base).stage(GAME, B, base).unwrap();
    let update_until = |point: &str, code| {
        let review = game::plan(
            &open(base),
            &selection,
            Operation::Ensure { release: B.into() },
        )
        .unwrap();
        assert!(review.blockers.is_empty());
        let approved = review.deployment.unwrap().revision;
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "interrupted_upgrade_reopens_at_a_before_retrying_b",
            ])
            .current_dir(base)
            .env(CHILD, &selection.id)
            .env(REVISION, &approved)
            .env(POINT, point)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(code));
        approved
    };
    update_until("publishing", INTERRUPTED);

    let store = open(base);
    let install = store.target(&selection.id).unwrap();
    install.recover().unwrap();
    install.recover().unwrap();
    assert_eq!(
        verify_selection(base, &selection, A).directory,
        old.directory
    );
    let gc = store.collection(GAME).unwrap();
    assert_eq!(gc.removable.len(), 1);
    store.collect(GAME, &gc.revision).unwrap();
    let approved = update_until("committed", LOST_REPLY);
    let receipt = game::inspect(&open(base), &selection).unwrap().status;
    assert_eq!(receipt.last_revision.as_ref(), Some(&approved));
    assert!(matches!(
        install.apply(ensure(B), &approved),
        Err(Error::Stale)
    ));
    verify_selection(base, &selection, B);
}
