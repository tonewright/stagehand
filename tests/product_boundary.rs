//! Isolated consumer tests use the production verifier.
use serde_json::Value;
use stagehand::mcp::{Bin, Error};
use std::{fs, path::Path, process::Command};

// A child forked by the contention test can inherit another test's lock
// until exec. Keep that window separate from immediate close/reopen checks.
static FORK: std::sync::RwLock<()> = std::sync::RwLock::new(());

fn scratch() -> tempfile::TempDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&base).unwrap();
    tempfile::tempdir_in(base).unwrap()
}

#[test]
fn second_updater_cannot_enter_through_an_alias() {
    let _exclusive = FORK.write().unwrap();
    const CHILD: &str = "STAGEHAND_TEST_BIN";
    if std::env::var_os(CHILD).is_some() {
        assert!(matches!(Bin::open(Path::new("./bin/.")), Err(Error::Busy)));
        return;
    }
    let tmp = scratch();
    let path = tmp.path().join("bin");
    let bin = Bin::create(&path).unwrap();
    let alias = path.join(".");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "second_updater_cannot_enter_through_an_alias"])
        .current_dir(tmp.path())
        .env(CHILD, "child")
        .status()
        .unwrap();
    assert!(status.success());
    drop(bin);
    Bin::open(&alias).unwrap();
}

#[test]
fn untrusted_index_and_newer_record_do_not_change_any_product_state() {
    let _shared = FORK.read().unwrap();
    let tmp = scratch();
    let dir = tmp.path().join("bin");
    let bin = Bin::create(&dir).unwrap();
    let path = dir.join(".stagehand-mcp.json");
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        bin.accept(b"format=1", &"00".repeat(64), &[]),
        Err(Error::Release(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(dir.read_dir().unwrap().count(), 2);
    drop(bin);
    let mut record: Value = serde_json::from_slice(&before).unwrap();
    record["format"] = Value::from(2);
    let newer = serde_json::to_vec(&record).unwrap();
    fs::write(&path, &newer).unwrap();
    assert!(matches!(Bin::open(&dir), Err(Error::Conflict)));
    assert_eq!(fs::read(path).unwrap(), newer);
}

#[test]
fn copied_or_linked_state_never_transfers_ownership() {
    let _shared = FORK.read().unwrap();
    let tmp = scratch();
    let a = tmp.path().join("first");
    let b = tmp.path().join("second");
    drop(Bin::create(&a).unwrap());
    drop(Bin::create(&b).unwrap());
    let first = a.join(".stagehand-mcp.json");
    let second = b.join(".stagehand-mcp.json");
    fs::copy(&first, &second).unwrap();
    assert!(matches!(Bin::open(&b), Err(Error::Conflict)));
    fs::remove_file(&second).unwrap();
    fs::hard_link(&first, &second).unwrap();
    assert!(matches!(Bin::open(&a), Err(Error::Conflict)));
    assert!(matches!(Bin::open(&b), Err(Error::Conflict)));
}
