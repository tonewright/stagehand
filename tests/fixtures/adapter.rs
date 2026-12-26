use super::*;
use stagehand::wuwa::execution::{Build, Executor, Inventory, Proposal, State};

fn writer() -> Build {
    Build {
        path: home::root().join("inert-writer.exe"),
        sha256: hex::encode(ring::digest::digest(&ring::digest::SHA256, b"inert")),
    }
}

fn builds() -> Inventory {
    Inventory {
        helper: Build {
            path: scratch().join("overtone-handoff.exe"),
            sha256: "65103feacb9f2638965ce364662dc1e34861479522cc74b79e33706d1675cd73".into(),
        },
        overtone: vec![writer()],
        timbre: vec![],
    }
}

#[test]
fn unknown_writer_or_changed_helper_fails_preflight() {
    if home::spawned() {
        return;
    }
    let mut inventory = builds();
    inventory.helper = writer(); // Never invoked.
    fs::write(writer().path, b"inert").unwrap();
    inventory.verify().unwrap();
    inventory.timbre.push(Build {
        sha256: "ff".repeat(32),
        ..writer()
    });
    assert!(matches!(inventory.verify(), Err(handoff::Error::Writers)));
    inventory.timbre.clear();
    fs::write(writer().path, b"replaced").unwrap();
    assert!(matches!(inventory.verify(), Err(handoff::Error::Writers)));
}

fn approve(session: &mut Executor, proposal: Proposal) -> String {
    let id = proposal.revision().unwrap();
    session.approve(proposal, &id).unwrap();
    assert_eq!(session.latest().unwrap().unwrap().state(), State::Approved);
    id
}

pub(super) fn interrupt(dir: &Path) -> ! {
    assert!(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("native-wuwa-")
    );
    let selection: Selection =
        serde_json::from_slice(&fs::read("selection.json").unwrap()).unwrap();
    let mut session = Executor::open(&selection, &builds()).unwrap();
    let saved = session.latest().unwrap().unwrap();
    assert_eq!(saved.state(), State::Approved);
    let pkg = Package::stage(&home::store(), VERSION, &signed()).unwrap();
    session
        .apply(saved.revision(), Some(&pkg), |p| {
            if p.completed == 1 {
                process::exit(42);
            }
            true
        })
        .unwrap();
    panic!("expected interrupted claim");
}

pub(super) fn cycle(lab: &Lab, pkg: &Package, case: &str) {
    let adoption = case == "adapter_signed";
    let interrupt = case == "adapter";
    fs::write(writer().path, b"inert").unwrap();
    let selected = pending(lab);
    let open = || Executor::open(&selected, &builds()).unwrap();
    let mut session = open();
    assert!(Executor::open(&selected, &builds()).is_err());
    assert!(fs::write(writer().path, b"replaced").is_err());
    let proposal = session.release(pkg).unwrap();
    if adoption {
        let review = &serde_json::to_value(&proposal).unwrap()["change"]["overtone"];
        assert_eq!(review["plan"]["request"]["action"], "adopt");
        assert_eq!(review["plan"]["config_lines"], false);
        assert!(
            review["plan"]["steps"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["action"] == "leave")
        );
    }
    assert!(session.approve(proposal, "another review").is_err());
    let proposal = session.release(pkg).unwrap();
    let id = approve(&mut session, proposal);
    assert!(session.release(pkg).is_err());
    assert!(session.apply("wrong", Some(pkg), |_| panic!()).is_err());
    let path = fs::read_dir(home::root().join("Stagehand/wuwa"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().unwrap() == "json")
        .unwrap();
    let saved = fs::read(&path).unwrap();
    let damaged = String::from_utf8(saved.clone())
        .unwrap()
        .replace("\"approved\"", "\"started\"");
    assert_ne!(damaged.as_bytes(), saved);
    fs::write(&path, damaged).unwrap();
    assert!(session.latest().is_err());
    assert!(session.apply(&id, Some(pkg), |_| panic!()).is_err());
    fs::write(&path, saved).unwrap();
    let slot = lab.bin.join("version.dll");
    let bytes = fs::read(&slot).unwrap();
    fs::write(&slot, b"other").unwrap();
    assert!(session.apply(&id, Some(pkg), |_| panic!()).is_err());
    assert_eq!(fs::read(&slot).unwrap(), b"other");
    fs::write(&slot, bytes).unwrap();
    session.cancel(&id).unwrap();
    assert!(session.apply(&id, Some(pkg), |_| panic!()).is_err());
    let proposal = session.release(pkg).unwrap();
    let fresh = approve(&mut session, proposal);
    assert_ne!(fresh, id);
    drop(session);
    let mut changed = builds();
    changed.timbre.push(writer());
    assert!(
        Executor::open(&selected, &changed)
            .unwrap()
            .apply(&fresh, Some(pkg), |_| panic!())
            .is_err()
    );
    let mut session = open();
    if !interrupt {
        assert_eq!(
            session.apply(&fresh, Some(pkg), |_| panic!()).unwrap(),
            State::Completed
        );
        assert!(lab.bin.join(COMPILER).is_file());
    } else {
        use std::os::windows::fs::OpenOptionsExt;
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(lab.bin.join("dxgi.dll"))
            .unwrap();
        assert!(session.apply(&fresh, Some(pkg), |_| panic!()).is_err());
        drop(held);
        drop(session);
        session = open();
        assert!(session.resolve(&fresh, false).is_err());
        assert_eq!(session.resolve(&fresh, true).unwrap(), State::Completed);
    }
    assert!(session.apply(&fresh, Some(pkg), |_| panic!()).is_err());
    if interrupt {
        let proposal = session.claim(pkg).unwrap();
        let id = approve(&mut session, proposal);
        drop(session);
        fs::write(
            lab.dir.path().join("selection.json"),
            serde_json::to_vec(&selected).unwrap(),
        )
        .unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "transfer::ownership_roundtrip",
                "--ignored",
                "--nocapture",
            ])
            .current_dir(lab.dir.path())
            .env(CHILD, "adapter_interrupt")
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(42));
        session = open();
        assert_eq!(session.latest().unwrap().unwrap().state(), State::Started);
        assert!(session.cancel(&id).is_err());
        assert!(session.apply(&id, Some(pkg), |_| panic!()).is_err());
        assert!(session.resolve(&id, false).is_err());
        assert!(session.resolve(&fresh, true).is_err());
        assert_eq!(session.resolve(&id, true).unwrap(), State::Undone);
    }
    let proposal = session.claim(pkg).unwrap();
    if adoption {
        assert_eq!(
            serde_json::to_value(&proposal).unwrap()["change"]["claim"]["intent"]["action"],
            "migrate"
        );
    }
    let id = approve(&mut session, proposal);
    assert_eq!(
        session.apply(&id, Some(pkg), |_| true).unwrap(),
        State::Completed
    );
    drop(session);
    if adoption {
        for (slot, asset) in FILES {
            assert_eq!(
                fs::read(lab.bin.join(slot)).unwrap(),
                fs::read(signed().join(asset)).unwrap()
            );
        }
    }
    for operation in [MIGRATE, Operation::RollbackLayout, remove()] {
        let mut native = Executor::open(&lab.current, &builds()).unwrap();
        if !matches!(operation, Operation::Retire { .. }) {
            lab.stage(&operation);
        }
        let proposal = native.native(operation.clone()).unwrap();
        let id = approve(&mut native, proposal);
        drop(native);
        let mut native = Executor::open(&lab.current, &builds()).unwrap();
        assert_eq!(native.apply(&id, None, |_| true).unwrap(), State::Completed);
        assert!(native.apply(&id, None, |_| panic!()).is_err());
        match operation {
            Operation::MigrateLayout { .. } => {
                assert!(!slot.exists() && !lab.bin.join("dxgi.dll").exists())
            }
            Operation::RollbackLayout => assert_eq!(
                fs::read(&slot).unwrap(),
                fs::read(signed().join("overtone-start.dll")).unwrap()
            ),
            _ => {
                assert!(!slot.exists());
                if adoption {
                    for kept in [COMPILER, SCHEMA] {
                        assert_eq!(
                            fs::read(lab.bin.join(kept)).unwrap(),
                            fs::read(signed().join(kept)).unwrap()
                        );
                    }
                }
            }
        }
    }
    let mut session = open();
    let proposal = session.return_saved().unwrap();
    let id = approve(&mut session, proposal);
    assert_eq!(
        session.apply(&id, None, |_| panic!()).unwrap(),
        State::Completed
    );
}
