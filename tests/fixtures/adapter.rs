use super::*;
use stagehand::wuwa::execution::{Executor, Inventory, KuroRoute, Proposal, State, Verdict};
#[path = "publications.rs"]
mod publications;

fn writer() -> PathBuf {
    helper().with_file_name("overtone.exe")
}

fn route() -> handoff::Result<KuroRoute> {
    let dir = home::root();
    if dir.join("update.pending").try_exists()? {
        return Err(handoff::Error::Stale);
    }
    Ok(KuroRoute {
        launcher: dir.join("Kuro/launcher.exe"),
        user: "fixture".into(),
        route: "manual Kuro".into(),
        tier_source: "operator".into(),
        tools_revision: "none".into(),
        update_revision: "idle-1".into(),
        options: vec!["-krqlv=uhd".into()],
    })
}

fn test_host(selected: &Selection, inventory: &Inventory) -> Executor {
    let inventory = inventory.clone();
    Executor::open_observed(selected, move || Ok(inventory.clone()))
        .unwrap()
        .with_kuro(route)
}

fn bundles(root: &Path, uhd: &str) {
    fs::write(
        root.join("launcherDownloadConfig.json"),
        serde_json::json!({"bundles":{
            "HD":{"version":"4.0.0"}, "UHD":{"version":uhd}
        }})
        .to_string(),
    )
    .unwrap();
}

fn prepare_route(lab: &Lab) {
    fs::create_dir(home::root().join("Kuro")).unwrap();
    fs::write(route().unwrap().launcher, b"inert launcher").unwrap();
    let root = &lab.current.target.root;
    fs::create_dir_all(root.join("Client/Content/UHD")).unwrap();
    bundles(root, "4.0.0");
}

pub(super) fn pilot(lab: &Lab) -> Package {
    prepare_route(lab);
    Package::stage_for_standalone(
        &lab.store,
        VERSION,
        &signed(),
        &lab.current.id,
        &route().unwrap(),
    )
    .unwrap()
}

#[test]
fn kuro_uhd_external_trial_does_not_relax_direct_launch() {
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    let root = &lab.current.target.root;
    let install = lab.store.target(&lab.current.id).unwrap();
    let settings = install.settings(stagehand::backline::Edit::Paths).unwrap();
    install
        .configure(settings.edit, &settings.revision)
        .unwrap();
    let listing = root.join("launcherDownloadConfig.json");
    let explicit = ["-dx12".into(), "-krqlv=uhd".into()];
    use stagehand::backline::GraphicsSelection::*;
    let implicit = ["-krqlv=uhd".into()];
    assert!(install.preflight_external(&implicit).is_err());
    fs::create_dir_all(root.join("Client/Content/UHD")).unwrap();
    assert!(install.preflight_external(&implicit).is_err());
    fs::write(&listing, b"broken").unwrap();
    assert!(install.preflight_external(&implicit).is_err());
    bundles(root, "3.9.9");
    assert!(install.preflight_external(&implicit).is_err());
    bundles(root, "4.0.0");
    install.preflight(&explicit).unwrap();
    assert!(install.preflight(&implicit).is_err());
    let trial = install.preflight_external(&implicit).unwrap();
    assert_eq!(trial.graphics, ImplicitUnconfirmed);
    assert_eq!(trial.options, implicit);
    for dx in ["-DX12", "-d3d12"] {
        let options = [dx.into(), "-krqlv=UHD".into()];
        assert_eq!(
            install.preflight_external(&options).unwrap().graphics,
            ExplicitDx12
        );
    }
    for line in [
        "",
        "-dx12",
        "-dx11",
        "-dx11 -krqlv=uhd",
        "-d3d11 -krqlv=uhd",
        "-dx12 -dx11 -krqlv=uhd",
        "-dx12 -d3d12 -krqlv=uhd",
        "-krqlv=uhd -krqlv=uhd",
        "-krqlv=ultra",
        "-unknown -krqlv=uhd",
    ] {
        let options = line
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert!(install.preflight_external(&options).is_err(), "{line}");
    }
    bundles(root, "4.0.1");
    assert_ne!(trial, install.preflight_external(&implicit).unwrap());
    assert!(!home::root().join("backline/accepted.json").exists());
}

#[test]
#[ignore = "requires the signed WuWa import"]
fn proxy_alone_cannot_start_a_standalone_handoff() {
    if home::spawned() {
        return;
    }
    let lab = Lab::new();
    prepare_route(&lab);
    let install = lab.store.target(&lab.current.id).unwrap();
    let settings = install.settings(stagehand::backline::Edit::Paths).unwrap();
    install
        .configure(settings.edit, &settings.revision)
        .unwrap();
    let import = lab.dir.path().join("proxy-only");
    fs::create_dir(&import).unwrap();
    for file in ["index.toml", "index.toml.sig"]
        .into_iter()
        .chain(FILES.map(|(_, asset)| asset))
    {
        fs::copy(signed().join(file), import.join(file)).unwrap();
    }
    let legacy = Package::stage(&lab.store, VERSION, &import).unwrap();
    let resolved = lab
        .store
        .source(Game::Wuwa, Some(Proxy))
        .unwrap()
        .resolve(VERSION, &import)
        .unwrap();
    assert_eq!(
        serde_json::to_vec(&legacy).unwrap(),
        serde_json::to_vec(&resolved).unwrap()
    );
    assert!(
        Package::stage_for_standalone(
            &lab.store,
            VERSION,
            &import,
            &lab.current.id,
            &route().unwrap()
        )
        .is_err()
    );
    assert!(
        Package::stage_for_standalone(
            &lab.store,
            VERSION,
            &signed(),
            &lab.current.id,
            &KuroRoute {
                options: vec!["-dx11".into(), "-krqlv=uhd".into()],
                ..route().unwrap()
            }
        )
        .is_err()
    );
    assert!(!lab.bin.join("version.dll").exists());
    assert!(!home::root().join("Stagehand").exists());
}

pub(super) fn helper() -> PathBuf {
    scratch()
        .join(fixture_dir())
        .join("auth")
        .join("bin")
        .join("dev")
        .join("overtone-handoff.exe")
}

pub(super) fn builds() -> Inventory {
    Inventory {
        helper: helper(),
        directories: Default::default(),
        required: Default::default(),
        development: Default::default(),
        running: Default::default(),
    }
}

#[test]
fn unknown_writer_or_changed_helper_fails_preflight() {
    if home::spawned() {
        return;
    }
    let mut inventory = builds();
    inventory.helper = home::root().join("overtone-handoff.exe");
    fs::write(&inventory.helper, b"inert").unwrap();
    let inert = home::root().join("Overtone/bin/overtone.exe");
    fs::create_dir_all(inert.parent().unwrap()).unwrap();
    fs::write(inert, b"inert").unwrap();
    let report = inventory.inspect().unwrap();
    assert!(!report.eligible);
    assert_eq!(report.helper.verdict, Verdict::Unrecognized);
    assert_eq!(report.candidates.len(), 1);
    assert_eq!(report.candidates[0].verdict, Verdict::Unrecognized);
    let diagnostic = |request: Value| {
        let mut cli = Command::new(env!("CARGO_BIN_EXE_stagehand"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        cli.stdin
            .take()
            .unwrap()
            .write_all(request.to_string().as_bytes())
            .unwrap();
        let output = cli.wait_with_output().unwrap();
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let mut request = serde_json::json!({"version":1,"command":"qualify","inventory":inventory});
    assert_eq!(
        diagnostic(request.clone())["result"],
        serde_json::to_value(&report).unwrap()
    );
    request["inventory"]["sha256"] = report.helper.sha256.clone().unwrap().into();
    assert!(diagnostic(request).get("error").is_some());
    assert!(matches!(inventory.verify(), Err(handoff::Error::Writers)));
    inventory.required.insert(home::root().join("timbre.exe"));
    assert!(
        inventory
            .inspect()
            .unwrap()
            .candidates
            .iter()
            .any(|e| e.verdict == Verdict::Missing)
    );
    inventory
        .directories
        .insert(home::root().join("missing-root"));
    assert!(inventory.inspect().is_err());
    let linked = home::root().join("another");
    fs::create_dir(&linked).unwrap();
    let mut extra = builds();
    extra.helper = inventory.helper;
    extra.directories.insert(linked.clone());
    fs::write(linked.join("TIMBRE.EXE"), b"inert").unwrap();
    assert_eq!(extra.inspect().unwrap().candidates.len(), 2);
    assert!(!home::root().join("Stagehand").exists());
    assert!(!home::root().join("backline").exists());
}

// Only the qualified CLI copy can run here. The private process environment
// has one synthetic profile, pointing at this lab and no other installation.
fn check_cli_during_custody(lab: &Lab) {
    let home = home::root();
    assert_eq!(
        lab.dir.path().canonicalize().unwrap().parent().unwrap(),
        scratch().canonicalize().unwrap()
    );
    assert!(
        lab.current
            .target
            .root
            .canonicalize()
            .unwrap()
            .starts_with(lab.dir.path().canonicalize().unwrap())
    );
    let fixture = home.join("cli");
    fs::create_dir_all(fixture.join("roaming/Overtone")).unwrap();
    fs::write(
        fixture.join("roaming/Overtone/settings.ini"),
        format!(
            "[Overtone]\r\nAddon={}\r\n[Game.wuwa]\r\nInstall={}\r\nLibrary={}\r\n",
            signed().join("overtone-dxgi.dll").display(),
            lab.current.target.root.display(),
            lab.current.target.library.display()
        ),
    )
    .unwrap();
    let run = |action: &str| {
        Command::new(writer())
            .args(["--game", "wuwa", action])
            .env_clear()
            .env("SystemRoot", std::env::var_os("SystemRoot").unwrap())
            .env("OVERTONE_HOME", &fixture)
            .env("APPDATA", home.join("Roaming"))
            .env("LOCALAPPDATA", &home)
            .env("TEMP", &home)
            .env("TMP", &home)
            .env("USERPROFILE", &home)
            .current_dir(&home)
            .output()
            .unwrap()
    };
    for action in ["deploy", "remove"] {
        let output = run(action);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let reason = String::from_utf8_lossy(&output.stderr);
        assert!(
            reason.contains("looks after the runtime"),
            "{action}: {reason}"
        );
    }
    let output = run("status");
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("library"));
}
fn approve(session: &mut Executor, proposal: Proposal) -> String {
    let id = proposal.revision().unwrap();
    session.approve(proposal, &id).unwrap();
    assert_eq!(session.latest().unwrap().unwrap().state(), State::Approved);
    id
}

// Model a Kuro handoff that crashes before any observable client. No
// process is launched. The operator must explicitly clear the exact hold.
fn failed_external_start(lab: &Lab, committed: &str) {
    use stagehand::backline::{Activity, Snapshot};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let active = Arc::new(AtomicBool::new(false));
    let observed = active.clone();
    let pending = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = pending.clone();
    let host = Executor::open_observed(&lab.current, move || {
        let mut inventory = builds();
        if observed.load(Ordering::SeqCst) {
            inventory.running.insert(writer());
        }
        Ok(inventory)
    })
    .unwrap()
    .with_kuro(move || {
        if count.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)) == Ok(1) {
            return Err(handoff::Error::Stale);
        }
        route()
    });
    let binding = lab.store.target(&lab.current.id).unwrap();
    let status = || binding.status(&Snapshot::capture()).unwrap();
    assert!(host.review_standalone_test("other").is_err());
    let play = || host.review_standalone_test(committed).unwrap();
    let proposal = play();
    assert!(
        host.begin_standalone_test(proposal, "another approval")
            .is_err()
    );
    let proposal = play();
    let approval = proposal.revision().unwrap();
    active.store(true, Ordering::SeqCst);
    assert!(matches!(
        host.begin_standalone_test(proposal, &approval),
        Err(handoff::Error::Writers)
    ));
    active.store(false, Ordering::SeqCst);
    let launcher = route().unwrap().launcher;
    let proposal = play();
    let approval = proposal.revision().unwrap();
    fs::write(&launcher, b"other launcher").unwrap();
    assert!(host.begin_standalone_test(proposal, &approval).is_err());
    fs::write(&launcher, b"inert launcher").unwrap();
    let root = &lab.current.target.root;
    let proposal = play();
    let approval = proposal.revision().unwrap();
    bundles(root, "4.0.1");
    assert!(host.begin_standalone_test(proposal, &approval).is_err());
    bundles(root, "4.0.0");
    let proposal = play();
    let approval = proposal.revision().unwrap();
    let object = home::root().join("backline/objects").join(digest(
        &fs::read(signed().join("overtone-start.dll")).unwrap(),
    ));
    let saved = lab.dir.path().join("saved-object");
    fs::rename(&object, &saved).unwrap();
    assert!(host.begin_standalone_test(proposal, &approval).is_err());
    fs::rename(&saved, &object).unwrap();
    let proposal = play();
    let approval = proposal.revision().unwrap();
    // Refresh once during review, then report an update after reservation.
    pending.store(2, Ordering::SeqCst);
    assert!(host.begin_standalone_test(proposal, &approval).is_err());
    assert_eq!(pending.load(Ordering::SeqCst), 0);
    assert!(status().hold_revision.is_none());
    let proposal = play();
    let approval = proposal.revision().unwrap();
    let dispatch = host.begin_standalone_test(proposal, &approval).unwrap();
    for _ in 0..3 {
        assert_eq!(
            binding.observe(&dispatch.session).unwrap(),
            Activity::Unknown
        );
    }
    let hold = status().hold_revision.unwrap();
    assert!(host.review_standalone_test(committed).is_err());
    assert!(host.native(Operation::RollbackLayout).is_err());
    assert!(binding.reconcile_cancelled("another hold").is_err());
    assert_eq!(status().hold_revision.as_deref(), Some(hold.as_str()));
    binding.reconcile_cancelled(&hold).unwrap();
    assert!(binding.observe(&dispatch.session).is_err());
    assert_eq!(status().activity, Activity::Idle);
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
    let mut session = test_host(&selection, &builds());
    let saved = session.latest().unwrap().unwrap();
    assert_eq!(saved.state(), State::Approved);
    let pkg = Package::stage_for_standalone(
        &home::store(),
        VERSION,
        &signed(),
        &selection.id,
        &route().unwrap(),
    )
    .unwrap();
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
    let interrupt =
        case == "adapter" || (case == "adapter_copy" && std::env::var_os(COPY_ID).is_some());
    fs::create_dir_all(home::root().join("Overtone/bin")).unwrap();
    let report = builds().inspect().unwrap();
    assert!(report.eligible);
    assert_eq!(report.candidates.len(), 1);
    let mut swapped = builds();
    swapped.helper = writer();
    assert!(!swapped.inspect().unwrap().eligible);
    let foreign = home::root().join("Overtone/bin/timbre.exe");
    fs::copy(writer(), &foreign).unwrap();
    assert!(matches!(builds().verify(), Err(handoff::Error::Writers)));
    fs::remove_file(&foreign).unwrap();
    let selected = pending(lab);
    if adoption {
        publications::rebuild(&selected, pkg);
    }
    let open = || test_host(&selected, &builds());
    let mut session = open();
    assert!(Executor::open(&selected, &builds()).is_err());
    assert!(fs::File::options().write(true).open(writer()).is_err());
    assert!(
        fs::File::create_new(scratch().join(fixture_dir()).join("auth/inventory.lock")).is_err()
    );
    let proposal = session.release(pkg).unwrap();
    let shown = serde_json::to_value(&proposal).unwrap();
    let next = &shown["change"]["overtone"]["standalone"];
    assert_eq!(next["version"], VERSION);
    assert_eq!(
        next["trial"]["preflight"]["options"],
        serde_json::json!(["-krqlv=uhd"])
    );
    assert_eq!(
        next["trial"]["preflight"]["graphics"],
        "implicit_unconfirmed"
    );
    assert_eq!(
        next["files"]["d3d12.dll"],
        digest(&fs::read(signed().join("overtone-d3d12-runtime.dll")).unwrap())
    );
    assert!(!shown.to_string().contains("unrelated-launcher-option"));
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
    if case == "adapter_copy" {
        let legacy = Package::stage(&lab.store, VERSION, &signed()).unwrap();
        assert!(session.apply(&id, Some(&legacy), |_| panic!()).is_err());
        let profile = home::root().join("Roaming/Overtone/settings.ini");
        let original = fs::read(&profile).unwrap();
        fs::write(&profile, "[Game.wuwa]\r\n").unwrap();
        assert!(matches!(
            session.apply(&id, Some(pkg), |_| panic!()),
            Err(handoff::Error::Deployment(Error::Setup(_)))
        ));
        fs::write(&profile, original).unwrap();
        let marker = home::root().join("update.pending");
        fs::write(&marker, b"update").unwrap();
        assert!(session.apply(&id, Some(pkg), |_| panic!()).is_err());
        fs::remove_file(marker).unwrap();
        assert_eq!(session.latest().unwrap().unwrap().state(), State::Approved);
    }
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
    assert_eq!(
        serde_json::to_value(&proposal).unwrap()["qualification"],
        serde_json::to_value(&report).unwrap()
    );
    let fresh = approve(&mut session, proposal);
    fs::write(&foreign, b"new unreviewed writer").unwrap();
    assert!(matches!(
        session.apply(&fresh, Some(pkg), |_| panic!()),
        Err(handoff::Error::Writers)
    ));
    assert_eq!(session.latest().unwrap().unwrap().state(), State::Approved);
    fs::remove_file(&foreign).unwrap();
    assert_ne!(fresh, id);
    drop(session);
    let mut changed = builds();
    changed.directories.insert(home::root());
    assert!(
        test_host(&selected, &changed)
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
    check_cli_during_custody(lab);
    drop(session);
    for (slot, asset) in FILES {
        assert_eq!(
            fs::read(lab.bin.join(slot)).unwrap(),
            fs::read(signed().join(asset)).unwrap()
        );
    }
    for operation in [MIGRATE, Operation::RollbackLayout, remove()] {
        let mut native = test_host(&lab.current, &builds());
        if !matches!(operation, Operation::Retire { .. }) {
            lab.stage(&operation);
        }
        let proposal = native.native(operation.clone()).unwrap();
        let id = approve(&mut native, proposal);
        drop(native);
        let mut native = test_host(&lab.current, &builds());
        if case == "adapter_copy" && matches!(operation, Operation::MigrateLayout { .. }) {
            bundles(&lab.current.target.root, "4.0.1");
            assert!(native.apply(&id, None, |_| panic!()).is_err());
            assert_eq!(native.latest().unwrap().unwrap().state(), State::Approved);
            bundles(&lab.current.target.root, "4.0.0");
        }
        assert_eq!(native.apply(&id, None, |_| true).unwrap(), State::Completed);
        assert!(native.apply(&id, None, |_| panic!()).is_err());
        match operation {
            Operation::MigrateLayout { .. } => {
                assert!(!slot.exists() && !lab.bin.join("dxgi.dll").exists());
                if case == "adapter_copy" {
                    check_cli_during_custody(lab);
                    assert_eq!(
                        fs::read(lab.bin.join("d3d12.dll")).unwrap(),
                        fs::read(signed().join("overtone-d3d12-runtime.dll")).unwrap()
                    );
                    drop(native);
                    failed_external_start(lab, &id);
                }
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
