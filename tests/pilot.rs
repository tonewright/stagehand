use stagehand::{
    backline::*,
    game::{Disposition, Operation},
    pilot::Pilot,
};
use std::{fs, path::Path};

// A concurrent fork can briefly inherit another test's locks until exec.
// Keep the launch probe separate from the drop-and-immediately-reopen probes.
fn fixture() -> (tempfile::TempDir, std::sync::MutexGuard<'static, ()>) {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = SERIAL.lock().unwrap();
    let d = tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("target")).unwrap();
    let base = d.path();
    fs::create_dir(base.join("game")).unwrap();
    fs::write(base.join("game/Backline-Example.exe"), "client").unwrap();
    fs::create_dir(base.join("library")).unwrap();
    fs::write(base.join("library/archive"), "preserve").unwrap();
    (d, guard)
}
fn retire() -> Operation {
    Operation::Retire {
        product: "one".into(),
    }
}

#[test]
fn authoritative_references_survive_restart_and_invalidate_even_aba_reviews() {
    let (d, _serial) = fixture();
    let base = d.path();
    let (mut owner, id) = Pilot::create(base, Environment::Windows, "one").unwrap();
    assert!(matches!(Pilot::open(base), Err(Error::Busy)));
    assert!(Pilot::create(base, Environment::Windows, "other").is_err());
    let last = owner.review(&id, retire()).unwrap();
    assert!(matches!(
        owner.detach_product(&id, "one", &last.revision),
        Err(Error::Blocked)
    ));
    owner.add_product(&id, "two").unwrap();
    drop(owner);
    let mut owner = Pilot::open(base).unwrap();
    assert!(matches!(
        owner.detach_product(&id, "one", &last.revision),
        Err(Error::Stale)
    ));
    let shared = owner.review(&id, retire()).unwrap();
    assert!(matches!(shared.disposition, Disposition::DetachProduct));
    owner.detach_product(&id, "one", &shared.revision).unwrap();
    owner.add_product(&id, "one").unwrap();
    assert!(matches!(
        owner.detach_product(&id, "one", &shared.revision),
        Err(Error::Stale)
    ));
    assert_eq!(fs::read(base.join("library/archive")).unwrap(), b"preserve");
    assert_eq!(fs::read_dir(base.join("game")).unwrap().count(), 1);
    drop(owner);
    fs::write(base.join("state/products.json"), "{}").unwrap();
    assert!(matches!(Pilot::open(base), Err(Error::Record)));
}

#[cfg(target_os = "linux")]
fn prefix(base: &Path, name: &str) -> Environment {
    use std::os::unix::fs::symlink;
    let prefix = base.join(name);
    for folder in ["Local", "Roaming"] {
        fs::create_dir_all(prefix.join("drive_c/users/steamuser/AppData").join(folder)).unwrap();
    }
    fs::create_dir(prefix.join("dosdevices")).unwrap();
    symlink("../drive_c", prefix.join("dosdevices/c:")).unwrap();
    symlink("/", prefix.join("dosdevices/z:")).unwrap();
    Environment::Proton {
        prefix,
        guest_user: "steamuser".into(),
    }
}

#[cfg(target_os = "linux")]
#[test]
fn separate_prefixes_share_deployment_and_missing_references_block() {
    let (d, _serial) = fixture();
    let base = d.path();
    let (mut owner, id) = Pilot::create(base, prefix(base, "p1"), "one").unwrap();
    let before = fs::read(base.join("state/products.json")).unwrap();
    let other = owner.attach_prefix(&id, prefix(base, "p2"), "two").unwrap();
    let review = owner.review(&id, retire()).unwrap();
    assert!(matches!(review.disposition, Disposition::UnregisterBinding));
    assert_ne!(
        review.status.view.prefix_identity,
        owner
            .review(&other, Operation::Inspect)
            .unwrap()
            .status
            .view
            .prefix_identity
    );
    assert!(matches!(
        owner.detach_product(&id, "one", &review.revision),
        Err(Error::Blocked)
    ));
    drop(owner);
    fs::write(base.join("state/products.json"), before).unwrap();
    assert!(matches!(
        Pilot::open(base).unwrap().review(&id, retire()),
        Err(Error::Blocked)
    ));
}

#[cfg(target_os = "linux")]
#[path = "fixtures/home.rs"]
mod home;

#[cfg(target_os = "linux")]
#[test]
fn actual_zzz_catalog_checks_guest_paths_without_adoption() {
    use stagehand::game::{Blocker, Owner, Selection, inspect};
    let (d, _serial) = fixture();
    if home::spawned() {
        return;
    }
    let base = d.path();
    let root = base.join("zzz");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("ZenlessZoneZero.exe"), "client").unwrap();
    let store = home::store();
    let target = Target {
        game: Game::Zzz,
        root,
        library: base.join("library"),
        environment: prefix(base, "p1"),
        placement: Placement::ManagedExternal,
    };
    let id = store.register(target.clone()).unwrap().id().to_owned();
    let mut choice = Selection {
        id: id.clone(),
        target,
        owner: Owner::Unknown,
        users: [(id, ["one".to_owned()].into())].into(),
    };
    let review = inspect(&store, &choice).unwrap();
    assert_eq!(review.status.view.starter, review.status.view.client);
    assert!(review.blockers.contains(&Blocker::RegistrationOnly));
    choice.target.environment = prefix(base, "p2");
    assert!(matches!(inspect(&store, &choice), Err(Error::Stale)));
}

#[cfg(target_os = "linux")]
#[path = "fixtures/proton.rs"]
mod proton;
