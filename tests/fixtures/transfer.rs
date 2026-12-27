//! Windows v1 program adapter confined to the synthetic lab's user folders.
use super::*;
#[path = "adapter.rs"]
mod adapter;
use serde_json::Value;
use stagehand::wuwa::handoff::{
    self, Back, Helper, Phase, Proxy as Package, Request, Transfer, Writer, Writers,
};
use std::{
    cell::Cell,
    io::{self, Read, Write},
    process::Stdio,
};

struct Program<'a> {
    base: &'a Path,
    lose_reply: Cell<bool>,
}

impl Helper for Program<'_> {
    fn exchange(&self, input: &[u8]) -> io::Result<(i32, Vec<u8>)> {
        let base = self.base;
        let asked: Value = serde_json::from_slice(input)?;
        assert_eq!(
            Path::new(asked["request"]["root"].as_str().unwrap()).canonicalize()?,
            base.canonicalize()?.join("Kuro/Wuthering Waves Game")
        );
        let mut child = Command::new(adapter::helper())
            .current_dir(base)
            .env_remove("OVERTONE_HOME")
            .env("LOCALAPPDATA", home::root())
            .env("TMP", base)
            .env("TEMP", base)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        child.stdin.take().unwrap().write_all(input)?;
        let mut bytes = vec![];
        child
            .stdout
            .take()
            .unwrap()
            .take((1 << 20) + 1)
            .read_to_end(&mut bytes)?;
        let exit = child
            .wait()?
            .code()
            .ok_or_else(|| io::Error::other("handoff stopped"))?;
        if asked["request"]["op"] == "apply" && self.lose_reply.replace(false) {
            assert_eq!(serde_json::from_slice::<Value>(&bytes)?["status"], "ok");
            return Err(io::Error::other("dropped answer"));
        }
        Ok((exit, bytes))
    }
}

fn inventory() -> Writers {
    Writers {
        overtone: Writer::Installed {
            observed: "ab".repeat(32),
            qualified: "ab".repeat(32),
        },
        timbre: Writer::Absent,
    }
}

fn pending(lab: &Lab) -> Selection {
    Selection {
        owner: Owner::PendingTransfer,
        ..lab.current.clone()
    }
}

#[test]
fn legacy_unknown_and_shared_writers_stop_before_contact() {
    if home::spawned() {
        return;
    }
    struct Never;
    impl Helper for Never {
        fn exchange(&self, _: &[u8]) -> io::Result<(i32, Vec<u8>)> {
            panic!("no contact allowed")
        }
    }
    let lab = Lab::new();
    let mut current = pending(&lab);
    for writers in [
        Writers {
            overtone: Writer::Legacy,
            timbre: Writer::Absent,
        },
        Writers {
            overtone: Writer::Unknown,
            timbre: Writer::Absent,
        },
        Writers {
            timbre: Writer::Legacy,
            ..inventory()
        },
        Writers {
            timbre: Writer::Unknown,
            ..inventory()
        },
        Writers {
            overtone: Writer::Installed {
                observed: "invalid".into(),
                qualified: "invalid".into(),
            },
            ..inventory()
        },
        Writers {
            timbre: Writer::Installed {
                observed: "aa".repeat(32),
                qualified: "ab".repeat(32),
            },
            ..inventory()
        },
    ] {
        let tx = Transfer {
            store: &lab.store,
            selection: &current,
            writers: &writers,
            helper: &Never,
        };
        assert!(matches!(tx.inspect(), Err(handoff::Error::Writers)));
    }
    current
        .users
        .get_mut(&current.id)
        .unwrap()
        .insert("second".into());
    let tx = Transfer {
        store: &lab.store,
        selection: &current,
        writers: &inventory(),
        helper: &Never,
    };
    assert!(matches!(tx.inspect(), Err(handoff::Error::Stale)));
}

fn persist<T: serde::Serialize + serde::de::DeserializeOwned>(lab: &Lab, value: &T) -> T {
    let path = lab.dir.path().join("approved.json");
    fs::write(&path, serde_json::to_vec(value).unwrap()).unwrap();
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

const FILES: [(&str, &str); 5] = [
    (COMPILER, COMPILER),
    (SCHEMA, SCHEMA),
    ("d3d12.dll", "overtone-d3d12.dll"),
    ("dxgi.dll", "overtone-dxgi.dll"),
    ("version.dll", "overtone-start.dll"),
];

// Accept an identity, never an arbitrary source path. The deployment
// slots and the engine config are data in a synthetic game.
const COPY_ID: &str = "STAGEHAND_WUWA_COPY_ID";

fn fixture_dir() -> &'static str {
    if std::env::var_os("STAGEHAND_LANDED_FIXTURE").is_some() {
        "pilot"
    } else {
        "wp"
    }
}

fn copy_name(id: &str) -> Option<String> {
    (id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then(|| format!("{}/copy-{id}", fixture_dir()))
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, bytes))
}

fn check_copy(bin: &Path, config: &Path, id: &str) {
    let mut hashes = String::new();
    for (name, _) in FILES {
        let file = bin.join(name);
        assert!(file.symlink_metadata().unwrap().is_file());
        hashes.push_str(&digest(&fs::read(file).unwrap()));
    }
    hashes.push_str(&digest(&fs::read(config).unwrap()));
    assert_eq!(
        digest(hashes.as_bytes()),
        id,
        "detached deployment or config changed"
    );
}

#[test]
fn copy_selector_is_a_digest_only() {
    assert!(copy_name(&"a".repeat(64)).is_some());
    for invalid in [
        "",
        "..",
        "abcd",
        &"G".repeat(64),
        &format!("../{}", "a".repeat(61)),
    ] {
        assert!(copy_name(invalid).is_none());
    }
}

fn legacy(lab: &Lab, private: bool) {
    for (slot, source) in FILES {
        let mut bytes = fs::read(signed().join(source)).unwrap();
        if private && slot != SCHEMA && slot != COMPILER {
            *bytes.last_mut().unwrap() ^= 1;
        }
        fs::write(lab.bin.join(slot), bytes).unwrap();
    }
}

fn return_saved(tx: &Transfer<'_>) {
    let review = tx.take_back(Back::Saved).unwrap();
    assert!(
        review.plan.ready && review.plan.recoverable,
        "{:?}",
        review.plan
    );
    let response = tx
        .apply(&review, &review.revision().unwrap(), None)
        .unwrap();
    assert_eq!(response.status.phase, Phase::Returned);
    assert!(response.status.writable);
}

fn reserve(lab: &Lab, tx: &Transfer<'_>) {
    let target = lab.store.target(&lab.current.id).unwrap();
    assert!(tx.prepare_current(VERSION, &["-dx11".into()]).is_err());
    let reservation = tx
        .prepare_current(VERSION, &["-dx12".into(), "-krqlv=sd".into()])
        .unwrap();
    assert!(reservation.report.changed.is_empty());
    target.cancel(&reservation.token).unwrap();
}

const CHILD: &str = "STAGEHAND_TRANSFER_CASE";
fn run_case(case: &str) {
    // A separate process keeps Backline's profile API away from real profiles.
    let home = tempfile::Builder::new()
        .prefix("handoff-home-")
        .tempdir_in(scratch())
        .unwrap();
    // The opt-in cases share a disposable builder publication. Serialize
    // the outer drivers, including their crash/restart children.
    let serial = fs::File::create(scratch().join(fixture_dir()).join("cases.lock")).unwrap();
    serial.lock().unwrap();
    fs::create_dir(home.path().join("Stagehand")).unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    home::configure(&mut command, home.path());
    let status = command
        .args([
            "--exact",
            "transfer::ownership_roundtrip",
            "--ignored",
            "--nocapture",
        ])
        .current_dir(home.path())
        .env(CHILD, case)
        .status()
        .unwrap();
    assert!(status.success(), "{case}");
}

#[test]
#[ignore = "also requires the detached five-file WuWa snapshot"]
fn detached_copy() {
    run_case("detached");
    run_case("adapter_copy");
}

#[test]
#[ignore = "requires local overtone-handoff.exe and signed Proxy import"]
fn adopt_signed_proxy_without_displaced_compiler() {
    run_case("adapter_signed");
}

#[test]
#[ignore = "requires local overtone-handoff.exe and detached signed import"]
fn ownership_roundtrip() {
    let Ok(case) = std::env::var(CHILD) else {
        for case in ["private", "signed", "delegated", "adapter", "returned"] {
            run_case(case);
        }
        return;
    };
    let home = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(home.parent().unwrap(), scratch().canonicalize().unwrap());
    if case == "adapter_interrupt" {
        adapter::interrupt(&home);
    }
    if case == "interrupt" {
        assert!(
            home.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("native-wuwa-")
        );
        let (current, review, approved): (Selection, handoff::Review, String) =
            serde_json::from_slice(&fs::read("interrupt.json").unwrap()).unwrap();
        let tx = Transfer {
            store: &home::store(),
            selection: &current,
            writers: &inventory(),
            helper: &Program {
                base: &home,
                lose_reply: Cell::new(false),
            },
        };
        let proxy = Package::stage(tx.store, VERSION, &signed()).unwrap();
        tx.apply_claim(&review, &proxy, &approved, |step| {
            if step.completed == 1 {
                process::exit(42);
            }
            true
        })
        .unwrap();
        panic!("no interruption");
    }
    assert!(
        home.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("handoff-home-")
    );
    assert_eq!(
        Path::new(&std::env::var_os("OVERTONE_HOME").unwrap())
            .canonicalize()
            .unwrap(),
        home
    );
    // The test authority was independently pinned when preparing this lab.
    // Apply the same first-use policy review a host must perform before
    // executing the actual handoff program. Crash children reuse that file.
    let policy = fs::read(scratch().join(fixture_dir()).join("trust.json")).unwrap();
    let builders = adapter::builds();
    let first = stagehand::wuwa::execution::FirstEnrollment::review(&builders, &policy).unwrap();
    assert!(first.projected.eligible);
    let approved = first.revision().unwrap();
    first.install(&builders, &approved).unwrap();
    builders.verify().unwrap();
    let profile = home.join("Roaming/Overtone/settings.ini");
    fs::create_dir_all(profile.parent().unwrap()).unwrap();
    fs::write(&profile, "[Game.wuwa]\r\nKeep=fixture\r\n").unwrap();
    let lab = Lab::new();
    let target = lab.store.target(&lab.current.id).unwrap();
    let private = matches!(case.as_str(), "private" | "adapter" | "returned");
    let detached = matches!(case.as_str(), "detached" | "adapter_copy");
    let delegated = case == "delegated";
    let signed_proxy = case == "adapter_signed";
    let origin = lab.bin.join("overtone-chain/kept/game/dxcompiler.dll");
    let config = lab.current.target.root.join("Client/Config/UserEngine.ini");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    let ini = if signed_proxy {
        "[ConsoleVariables]\r\nr.Shadow=1\r\n; Overtone: faces under ray tracing\r\nr.MorphTarget.Mode=1\r\n"
    } else {
        "[ConsoleVariables]\r\nr.Shadow=1\r\n"
    };
    fs::write(&config, ini).unwrap();
    let settings = target.settings(stagehand::backline::Edit::Paths).unwrap();
    target.configure(settings.edit, &settings.revision).unwrap();
    let preferences = fs::read(&profile).unwrap();
    if delegated {
        fs::write(lab.bin.join(COMPILER), b"game compiler").unwrap();
        target
            .plan(Intent::Delegate {
                owner: PROVIDER.into(),
            })
            .unwrap()
            .apply(&target)
            .unwrap();
    }
    let copy_id = std::env::var_os(COPY_ID)
        .filter(|_| detached)
        .map(|s| s.into_string().expect("expected an ASCII copy id"));
    if detached {
        let relative = match &copy_id {
            Some(id) => copy_name(id).expect("expected lowercase SHA-256 copy id"),
            None => "copy-review/baseline/wuwa".into(),
        };
        let snapshot = scratch().join(&relative);
        assert_eq!(
            snapshot.canonicalize().unwrap(),
            scratch().canonicalize().unwrap().join(&relative)
        );
        for (name, _) in FILES {
            let file = snapshot.join(name);
            assert!(file.symlink_metadata().unwrap().is_file());
            fs::copy(file, lab.bin.join(name)).unwrap();
        }
        if let Some(id) = &copy_id {
            let input = snapshot.join("UserEngine.ini");
            assert!(input.symlink_metadata().unwrap().is_file());
            fs::copy(input, &config).unwrap();
            check_copy(&lab.bin, &config, id);
        }
    } else {
        legacy(&lab, private);
        if !signed_proxy {
            fs::create_dir_all(origin.parent().unwrap()).unwrap();
            fs::write(&origin, b"game compiler").unwrap();
        }
    }
    let current = pending(&lab);
    let helper = Program {
        base: lab.dir.path(),
        lose_reply: Cell::new(false),
    };
    let tx = Transfer {
        store: &lab.store,
        selection: &current,
        writers: &inventory(),
        helper: &helper,
    };
    let package = if case.starts_with("adapter") {
        adapter::pilot(&lab.store)
    } else {
        Package::stage(&lab.store, VERSION, &signed()).unwrap()
    };
    let adopt = Intent::Migrate {
        release: VERSION.into(),
        addons: vec![],
    };
    assert!(target.plan(adopt.clone()).is_err());
    let before = tx.inspect().unwrap();
    assert_eq!(before.status.phase, Phase::Untouched);
    let original = serde_json::to_value(&before.files).unwrap();
    if case.starts_with("adapter") {
        if signed_proxy {
            assert!(before.config_lines);
            assert_eq!(before.compiler, "unproven");
        }
        adapter::cycle(&lab, &package, &case);
        if let Some(id) = &copy_id {
            check_copy(&lab.bin, &config, id);
        }
        let returned = tx.inspect().unwrap();
        assert_eq!(returned.status.phase, Phase::Returned);
        assert!(returned.status.writable);
        assert_eq!(serde_json::to_value(returned.files).unwrap(), original);
        assert_eq!(fs::read(&profile).unwrap(), preferences);
        if copy_id.is_none() {
            assert_eq!(fs::read_to_string(&config).unwrap(), ini);
        }
        // The returned folder belongs to Overtone. Even unregister is
        // refused. The disposable user owns cleanup of the entire store.
        assert!(matches!(target.unregister(), Err(Error::OwnedElsewhere)));
        lab.check_preserved_files();
        return;
    }
    let mut review = tx.release(&package, vec![]).unwrap();
    if detached {
        assert!(
            review
                .plan
                .notes
                .iter()
                .any(|note| note.code == "compiler_origin_unproven")
        );
        review = tx.release(&package, vec![COMPILER.into()]).unwrap();
        assert!(
            review
                .plan
                .steps
                .iter()
                .any(|step| step.name == COMPILER && step.action == "leave")
        );
    }
    assert!(
        review.plan.ready && review.plan.recoverable,
        "{case} {:?}",
        review.plan
    );
    assert_eq!(
        matches!(review.plan.request, Request::Restore { .. }),
        private || delegated || detached
    );
    if detached {
        assert_eq!(review.plan.config_lines, before.config_lines);
        let mut mismatches = FILES
            .into_iter()
            .filter_map(|(name, asset)| {
                (fs::read(lab.bin.join(name)).unwrap() != fs::read(signed().join(asset)).unwrap())
                    .then_some(name)
            })
            .collect::<Vec<_>>();
        let mut blocked = review
            .adoption_blocks
            .iter()
            .map(|reason| {
                assert_eq!(reason.code, "not_the_release");
                reason.file.as_deref().unwrap()
            })
            .collect::<Vec<_>>();
        mismatches.sort_unstable();
        blocked.sort_unstable();
        assert_eq!(blocked, mismatches);
        eprintln!("Verified signed Proxy differences: {blocked:?}");
    } else {
        assert_eq!(review.adoption_blocks.len(), if private { 3 } else { 0 });
    }
    assert!(tx.claim(&review, &package).is_err());
    let approval = review.revision().unwrap();
    let review = persist(&lab, &review);
    if case == "returned" {
        // The older Overtone cross-test expects Delegate to work after
        // take_back(as_it_is). Backline now protects this returned folder.
        tx.apply(&review, &approval, Some(&package)).unwrap();
        let back = tx.take_back(Back::AsItIs).unwrap();
        let report = tx.apply(&back, &back.revision().unwrap(), None).unwrap();
        assert_eq!(report.status.phase, Phase::Returned);
        assert!(report.status.writable);
        assert!(matches!(
            target.plan(Intent::Delegate {
                owner: PROVIDER.into()
            }),
            Err(Error::OwnedElsewhere)
        ));
        assert_eq!(fs::read(lab.bin.join(COMPILER)).unwrap(), b"game compiler");
        lab.check_preserved_files();
        return;
    }
    assert!(tx.apply(&review, "wrong", Some(&package)).is_err());
    if private {
        let slot = lab.bin.join("version.dll");
        let bytes = fs::read(&slot).unwrap();
        fs::write(&slot, b"another writer").unwrap();
        assert!(tx.apply(&review, &approval, Some(&package)).is_err());
        assert_eq!(fs::read(&slot).unwrap(), b"another writer");
        fs::write(slot, bytes).unwrap();
    }
    if private {
        use std::os::windows::fs::OpenOptionsExt;
        // Deny deletion of one managed file while permitting the reviewed reads.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(lab.bin.join("dxgi.dll"))
            .unwrap();
        assert!(tx.apply(&review, &approval, Some(&package)).is_err());
        drop(held);
        assert_eq!(tx.inspect().unwrap().status.phase, Phase::Releasing);
        assert!(tx.claim(&review, &package).is_err());
        assert!(matches!(target.plan(adopt), Err(Error::HandoffUnfinished)));
        tx.recover(&review, &approval).unwrap();
    } else {
        helper.lose_reply.set(true);
        assert!(matches!(
            tx.apply(&review, &approval, Some(&package)),
            Err(handoff::Error::Transport(_))
        ));
    }
    let answer = tx.apply(&review, &approval, Some(&package)).unwrap();
    assert!(answer.already);
    assert_eq!(answer.status.phase, Phase::Released);
    if detached {
        assert!(!tx.inspect().unwrap().config_lines);
    }
    if private {
        let compiler = lab.bin.join(COMPILER);
        fs::write(&compiler, b"changed after release").unwrap();
        assert!(matches!(
            target.plan(Intent::Install {
                layout: Proxy,
                release: VERSION.into()
            }),
            Err(Error::InventoryChanged)
        ));
        assert!(tx.claim(&review, &package).is_err());
        fs::write(compiler, b"game compiler").unwrap();
    }
    if delegated {
        let reclaim = tx.claim(&review, &package).unwrap();
        assert!(matches!(reclaim.intent, Intent::Reclaim { .. }));
        assert_eq!(
            tx.apply_claim(&review, &package, &reclaim.revision().unwrap(), |_| true)
                .unwrap(),
            Phase::Released
        );
    }
    let mut review = review;
    if private {
        let failed = tx.claim(&review, &package).unwrap();
        let cancelled = tx.apply_claim(&review, &package, &failed.revision().unwrap(), |p| {
            p.completed == 0
        });
        assert!(matches!(
            cancelled,
            Err(handoff::Error::Deployment(Error::Cancelled))
        ));
        assert_eq!(tx.inspect().unwrap().status.phase, Phase::Released);
        let unchanged = tx.take_back(Back::AsItIs).unwrap();
        assert!(unchanged.plan.ready && unchanged.plan.steps.iter().all(|s| s.before == s.after));
        return_saved(&tx);
        assert_eq!(
            serde_json::to_value(tx.inspect().unwrap().files).unwrap(),
            original
        );
        review = tx.release(&package, vec![]).unwrap();
        tx.apply(&review, &review.revision().unwrap(), Some(&package))
            .unwrap();
    }
    let claim = tx.claim(&review, &package).unwrap();
    assert_eq!(
        matches!(claim.intent, Intent::Migrate { .. }),
        !private && !delegated && !detached
    );
    let approved = claim.revision().unwrap();
    let claim = persist(&lab, &claim);
    if private {
        fs::write(
            lab.dir.path().join("interrupt.json"),
            serde_json::to_vec(&(&current, &review, &approved)).unwrap(),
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
            .env(CHILD, "interrupt")
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(42));
        assert!(tx.take_back(Back::Saved).is_err());
        assert!(tx.reconcile(&claim, &approved).is_err());
        assert!(tx.recover_claim(&claim, "wrong").is_err());
        let pending = target.pending_deployment().unwrap().unwrap();
        assert_eq!(pending.target.as_deref(), Some(target.id()));
        assert_eq!(pending.directory_identity, review.plan.identity);
        let mut wrong = serde_json::to_value(&claim).unwrap();
        assert_eq!(pending.revision.as_deref().unwrap(), wrong["deployment"]);
        assert!(matches!(
            target.recover_revision(&approved),
            Err(Error::Stale)
        ));
        wrong["deployment"] = approved.clone().into();
        let wrong: handoff::Claim = serde_json::from_value(wrong).unwrap();
        assert!(matches!(
            tx.recover_claim(&wrong, &wrong.revision().unwrap()),
            Err(handoff::Error::Deployment(Error::Stale))
        ));
        assert!(target.pending_deployment().unwrap().is_some());
        tx.recover_claim(&claim, &approved).unwrap();
        assert!(target.pending_deployment().unwrap().is_none());
        assert_eq!(tx.inspect().unwrap().status.phase, Phase::Released);
    }
    assert!(
        tx.apply_claim(&review, &package, "wrong", |_| panic!())
            .is_err()
    );
    assert_eq!(
        tx.apply_claim(&review, &package, &approved, |_| true)
            .unwrap(),
        Phase::Taken
    );
    assert_eq!(tx.reconcile(&claim, &approved).unwrap(), Phase::Taken);
    let status = tx.inspect().unwrap().status;
    assert_eq!(status.phase, Phase::Taken);
    assert!(!status.writable);
    let verify_proxy = || {
        for (slot, source) in FILES {
            assert_eq!(
                fs::read(lab.bin.join(slot)).unwrap(),
                fs::read(signed().join(source)).unwrap()
            );
        }
    };
    verify_proxy();
    assert!(tx.take_back(Back::Saved).is_err());
    reserve(&lab, &tx);
    lab.stage(&MIGRATE);
    lab.apply(&lab.approve(MIGRATE));
    reserve(&lab, &tx);
    assert!(!lab.bin.join("dxgi.dll").exists() && !lab.bin.join("version.dll").exists());
    let runtime = lab.bin.join("d3d12.dll");
    let full = fs::read(signed().join("overtone-d3d12-runtime.dll")).unwrap();
    assert_eq!(fs::read(&runtime).unwrap(), full);
    let unchanged = lab.approve(Operation::Ensure {
        release: VERSION.into(),
    });
    assert_eq!(
        native::apply(&lab.store, &lab.current, &unchanged, |_| panic!()).unwrap(),
        Outcome::Unchanged
    );
    fs::remove_file(&runtime).unwrap();
    lab.apply(&lab.approve(Operation::Repair));
    assert_eq!(fs::read(&runtime).unwrap(), full);
    lab.stage(&Operation::RollbackLayout);
    lab.apply(&lab.approve(Operation::RollbackLayout));
    verify_proxy();
    lab.apply(&lab.approve(remove()));
    if detached {
        assert_eq!(
            fs::read(lab.bin.join(COMPILER)).unwrap(),
            fs::read(signed().join(COMPILER)).unwrap()
        );
    } else {
        assert_eq!(fs::read(lab.bin.join(COMPILER)).unwrap(), b"game compiler");
    }
    return_saved(&tx);
    if let Some(id) = &copy_id {
        check_copy(&lab.bin, &config, id);
    } else {
        assert_eq!(fs::read_to_string(&config).unwrap(), ini);
    }
    assert!(matches!(
        target.plan(Intent::Ensure {
            release: VERSION.into()
        }),
        Err(Error::OwnedElsewhere)
    ));
    assert_eq!(
        serde_json::to_value(tx.inspect().unwrap().files).unwrap(),
        original
    );
    assert_eq!(fs::read(&profile).unwrap(), preferences);
    assert_eq!(
        fs::read(lab.current.target.library.join("archive.zip")).unwrap(),
        b"archive"
    );
    assert_eq!(
        fs::read(lab.current.target.library.join("profile")).unwrap(),
        b"profile"
    );
}
