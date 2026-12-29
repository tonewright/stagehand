use super::tests::{KEY, fixture};
use super::*;
use Product::{Mcp, Timbre};
use std::collections::BTreeMap;

struct Host {
    inventory: Inventory,
    mode: &'static str,
    calls: usize,
    installed: PathBuf,
}

impl Host {
    fn new(base: &Path) -> Self {
        let directory = base.join("selected app");
        fs::create_dir_all(&directory).unwrap();
        Self {
            inventory: Inventory {
                target: "fixture app".into(),
                revision: "one".into(),
                timbre: None,
                library: Contracts::new(),
                remaining: BTreeSet::new(),
                cleanup: None,
            },
            mode: "normal",
            calls: 0,
            installed: directory.join("timbre.exe"),
        }
    }
    fn image(&self, version: &str, bytes: &[u8]) -> AppImage {
        AppImage {
            executable: self.installed.clone(),
            build: Build {
                version: version.into(),
                size: bytes.len() as u64,
                sha256: digest(bytes),
            },
        }
    }
}

impl Platform for Host {
    fn check_mcp_writers(&mut self, bin: &Path) -> Result<()> {
        assert!(bin.join(".lock").is_file());
        if self.mode == "legacy checkout" {
            return Err(Error::Untrusted);
        }
        Ok(())
    }
    fn inspect(&mut self) -> Result<Inventory> {
        if self.mode == "busy" {
            return Err(Error::Active);
        }
        let mut i = self.inventory.clone();
        i.timbre = if regular(&self.installed)? {
            let raw = fs::read_to_string(&self.installed)?;
            Some(self.image(
                raw.split_whitespace().next().unwrap_or_default(),
                raw.as_bytes(),
            ))
        } else {
            None
        };
        Ok(i)
    }
    fn trusted(&mut self, p: Product, path: &Path) -> bool {
        assert!(path.is_file());
        if self.mode == "changed" {
            self.inventory.revision = "two".into();
        }
        if self.mode == "alter copy" && path.extension().is_some_and(|ext| ext == "exe") {
            fs::write(path, "altered").unwrap();
        }
        self.mode != "bad" || p != Timbre
    }
    fn qualify_timbre(&mut self, op: AppOperation, package: &Build) -> Result<AppImage> {
        if self.mode == "unqualified" || self.mode == "no downgrade" && op == AppOperation::Rollback
        {
            return Err(Error::Untrusted);
        }
        if self.mode == "other image" {
            return Ok(self.image(&package.version, b"unrelated executable"));
        }
        Ok(self.image(&package.version, package.version.as_bytes()))
    }
    fn timbre(&mut self, setup: AppTask<'_>) -> Result<()> {
        self.calls += 1;
        if self.mode == "before" {
            return Err(Error::Recovery);
        }
        match setup {
            AppTask::Setup {
                review,
                package,
                file,
                cwd,
                expected,
            } => {
                assert_eq!(expected.executable, self.installed);
                assert_eq!(file.parent(), Some(cwd));
                assert!(
                    cwd.file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .starts_with("installing-")
                );
                assert_eq!(
                    file.file_name().unwrap().to_str().unwrap(),
                    format!("Fixture {}.exe", package.version)
                );
                assert_eq!(
                    fs::read_to_string(file)?,
                    format!("setup {}", package.version)
                );
                assert_eq!(
                    review.raw_arguments,
                    (review.operation == AppOperation::Update).then(|| format!(
                        "/P /UPDATE /R /HERE /D={}",
                        self.installed.parent().unwrap().display()
                    ))
                );
                fs::write(&self.installed, &package.version)?;
            }
            AppTask::RemoveApp(image) => {
                assert_eq!(&self.installed, &image.executable);
                fs::remove_file(&self.installed)?;
            }
        }
        if self.mode == "after" {
            return Err(Error::Recovery);
        }
        Ok(())
    }
}

fn catalog_text(sequence: u32, withdrawn: bool) -> String {
    let mut index = format!("format=1\nsequence={sequence}\nexpires=\"9999-12-31\"\n");
    for n in 1..=sequence.min(2) {
        let name = format!("Fixture 1.0.{n}.exe");
        for (product, name, word) in [
            ("mcp", ACTIVE, "server"),
            ("timbre", name.as_str(), "setup"),
        ] {
            let data = format!("{word} 1.0.{n}");
            index.push_str(&format!(
                r#"
[[release]]
product="{product}"
version="1.0.{n}"
commit="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
published="2026-12-26"
withdrawn={}
contracts={{profile={n}}}
[[release.file]]
name="{name}"
machine="{MACHINE}"
url="https://example.invalid/{name}"
size={}
sha256="{}"
"#,
                withdrawn && n == 1 && product == "timbre",
                data.len(),
                digest(data.as_bytes())
            ));
            if product == "timbre" {
                let app = format!("1.0.{n}");
                index.push_str(&format!(
                    r#"
[[release.file]]
name="timbre.exe"
installed_for="{MACHINE}"
custody="v1/timbre"
url="https://example.invalid/timbre.exe"
size={}
sha256="{}"
"#,
                    app.len(),
                    digest(app.as_bytes())
                ));
            }
        }
    }
    index
}

fn catalog(bin: &Bin, sequence: u32, withdrawn: bool) {
    let index = catalog_text(sequence, withdrawn);
    bin.accept(
        index.as_bytes(),
        &hex::encode(KEY.sign(index.as_bytes())),
        &[],
    )
    .unwrap();
}

fn prepare(bin: &Bin, n: u32, h: &mut Host) -> (Request, SetPlan) {
    catalog(bin, n, false);
    let req = Request {
        priority: vec![Timbre, Mcp],
        ..Default::default()
    };
    let selected = bin.resolve_set(&req, None).unwrap();
    let action = SetAction::Activate {
        acquisition: selected.revision.clone(),
    };
    assert!(matches!(
        bin.plan_set(action.clone(), &req, None, h),
        Err(Error::Stale)
    ));
    let data = BTreeMap::from([
        (Timbre, format!("setup 1.0.{n}").into_bytes()),
        (Mcp, format!("server 1.0.{n}").into_bytes()),
    ]);
    bin.stage_set(&req, None, &selected.revision, &bin.root, &data, |_, _| {
        true
    })
    .unwrap();
    let plan = bin.plan_set(action, &req, None, h).unwrap();
    (req, plan)
}
fn run(bin: &Bin, req: &Request, plan: &SetPlan, h: &mut Host) -> Result<Outcome> {
    bin.apply_set(plan.action.clone(), req, None, &plan.revision, h)
}

fn check(bin: &Bin, h: &Host, n: u32) {
    let version = format!("1.0.{n}");
    let status = bin.inspect().unwrap();
    assert!(!status.recovery_required);
    let active = status.products.unwrap().current;
    assert_eq!(active.timbre.unwrap().version, version);
    assert_eq!(active.mcp, status.active);
    assert_eq!(fs::read_to_string(&h.installed).unwrap(), version);
    assert_eq!(
        fs::read_to_string(bin.root.join(ACTIVE)).unwrap(),
        format!("server {version}")
    );
}

#[test]
fn paired_install_upgrade_offline_rollback_and_final_removal() {
    let (d, bin, context) = fixture();
    let mut h = Host::new(d.path());
    let (req, first) = prepare(&bin, 1, &mut h);
    assert_eq!(run(&bin, &req, &first, &mut h).unwrap(), Outcome::Committed);
    check(&bin, &h, 1);
    assert!(run(&bin, &req, &first, &mut h).is_err());
    assert!(matches!(
        bin.plan(Action::Remove, &context),
        Err(Error::Shared)
    ));
    let (req, second) = prepare(&bin, 2, &mut h);
    run(&bin, &req, &second, &mut h).unwrap();
    check(&bin, &h, 2);
    drop(bin);
    let bin = Bin::open(&d.path().join("bin")).unwrap();
    h.inventory.library.insert("profile".into(), 2);
    assert!(matches!(
        bin.plan_set(SetAction::Rollback, &req, None, &mut h),
        Err(Error::Release(release::Error::Incompatible))
    ));
    h.inventory.library.clear();
    let back = bin
        .plan_set(SetAction::Rollback, &req, None, &mut h)
        .unwrap();
    run(&bin, &req, &back, &mut h).unwrap();
    check(&bin, &h, 1);
    let again = bin
        .plan_set(SetAction::Rollback, &req, None, &mut h)
        .unwrap();
    run(&bin, &req, &again, &mut h).unwrap();
    check(&bin, &h, 2);
    catalog(&bin, 3, true);
    assert!(
        bin.plan_set(SetAction::Rollback, &req, None, &mut h)
            .is_err()
    );
    h.inventory.remaining.insert("other".into());
    assert!(matches!(
        bin.plan_set(SetAction::Remove, &req, None, &mut h),
        Err(Error::Shared)
    ));
    h.inventory.remaining.clear();
    h.inventory.cleanup = Some(crate::removal::Cleanup::Complete);
    let remove = bin.plan_set(SetAction::Remove, &req, None, &mut h).unwrap();
    run(&bin, &req, &remove, &mut h).unwrap();
    assert!(!h.installed.exists() && !bin.root.join(ACTIVE).exists());
    assert!(bin.inspect().unwrap().active.is_none());
}

#[test]
fn rollback_reads_the_runtime_cache_only_for_a_different_runtime() {
    let (d, bin, _) = fixture();
    let mut h = Host::new(d.path());
    for n in 1..=2 {
        let (req, plan) = prepare(&bin, n, &mut h);
        run(&bin, &req, &plan, &mut h).unwrap();
    }
    let mut text = catalog_text(3, false);
    for n in 1..=2 {
        text.push_str(&format!(
            r#"
[[release]]
product="runtime"
version="1.0.{n}"
commit="inert"
published="2026-12-26"
contracts={{}}
"#
        ));
    }
    let signature = hex::encode(KEY.sign(text.as_bytes()));
    bin.accept(text.as_bytes(), &signature, &[]).unwrap();
    let index = super::tests::verify(text.as_bytes(), &signature, &[]).unwrap();
    let record = bin.root.join(RECORD);
    let hold = |versions: [&str; 2]| {
        let mut state: serde_json::Value =
            serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
        for (set, version) in ["current", "previous"].into_iter().zip(versions) {
            let runtime = RuntimeBuild::selected(&index, version).unwrap();
            state["suite"][set]["runtime"] = serde_json::to_value(runtime).unwrap();
        }
        fs::write(&record, serde_json::to_vec(&state).unwrap()).unwrap();
        bin.inspect().unwrap().products.unwrap().current
    };
    let current = hold(["1.0.2", "1.0.2"]);
    let req = Request::whole(&current, crate::backline::Game::Zzz);
    let back = bin
        .plan_set(SetAction::Rollback, &req, None, &mut h)
        .unwrap();
    assert_eq!(back.after.runtime, back.before.runtime);
    hold(["1.0.2", "1.0.1"]);
    assert!(matches!(
        bin.plan_set(SetAction::Rollback, &req, None, &mut h),
        Err(Error::Conflict)
    ));
}

#[test]
fn setup_only_catalog_allows_acquisition_but_cannot_authorize_an_app() {
    let (d, bin, _) = fixture();
    let mut host = Host::new(d.path());
    let text = catalog_text(1, false);
    let (packages, _) = text.rsplit_once("[[release.file]]").unwrap();
    bin.accept(
        packages.as_bytes(),
        &hex::encode(KEY.sign(packages.as_bytes())),
        &[],
    )
    .unwrap();
    let req = Request {
        priority: vec![Timbre],
        ..Default::default()
    };
    let selected = bin.resolve_set(&req, None).unwrap();
    let data = [(Timbre, b"setup 1.0.1".to_vec())].into();
    bin.stage_set(&req, None, &selected.revision, d.path(), &data, |_, _| true)
        .unwrap();
    let action = SetAction::Activate {
        acquisition: selected.revision,
    };
    assert!(matches!(
        bin.plan_set(action, &req, None, &mut host),
        Err(Error::Release(release::Error::Artifact))
    ));
    fs::write(&host.installed, "1.0.1").unwrap();
    assert!(
        bin.stage_adoption(&req, None, b"setup 1.0.1", &mut host)
            .is_err()
    );
    assert!(
        bin.plan_set(SetAction::AdoptTimbre, &req, None, &mut host)
            .is_err()
    );
    assert!(bin.inspect().unwrap().products.is_none());
    assert_eq!(host.calls, 0);
}

#[test]
fn failed_prompts_and_stale_inventory_do_not_start_setup() {
    let (d, bin, _) = fixture();
    let mut h = Host::new(d.path());
    let (req, first) = prepare(&bin, 1, &mut h);
    for mode in [
        "busy",
        "bad",
        "unqualified",
        "other image",
        "alter copy",
        "changed",
    ] {
        h.mode = mode;
        assert!(run(&bin, &req, &first, &mut h).is_err());
        assert!(!bin.inspect().unwrap().recovery_required);
        assert!(!bin.root.join(ACTIVE).exists());
        assert_eq!(h.calls, 0);
    }
    h.mode = "normal";
    assert!(matches!(run(&bin, &req, &first, &mut h), Err(Error::Stale)));
    h.inventory.revision = "one".into();
    fs::write(
        bin.package(&first.after.mcp.as_ref().unwrap().sha256),
        b"bad",
    )
    .unwrap();
    assert!(run(&bin, &req, &first, &mut h).is_err());
    assert_eq!(h.calls, 0);
}

#[test]
fn setup_interruption_or_lost_reply_never_relaunches() {
    for mode in ["before", "after"] {
        let (d, bin, _) = fixture();
        let mut h = Host::new(d.path());
        let (req, first) = prepare(&bin, 1, &mut h);
        run(&bin, &req, &first, &mut h).unwrap();
        let (req, second) = prepare(&bin, 2, &mut h);
        h.mode = mode;
        assert!(matches!(
            run(&bin, &req, &second, &mut h),
            Err(Error::Recovery)
        ));
        drop(bin);
        let bin = Bin::open(&d.path().join("bin")).unwrap();
        assert!(bin.inspect().unwrap().recovery_required);
        assert!(matches!(bin.resolve_set(&req, None), Err(Error::Recovery)));
        assert!(matches!(bin.recover(), Err(Error::Recovery)));
        assert!(matches!(
            bin.recover_set(&first.revision, &mut h),
            Err(Error::Stale)
        ));
        let saved = fs::read(&h.installed).unwrap();
        fs::write(&h.installed, "unidentified").unwrap();
        assert!(bin.recover_set(&second.revision, &mut h).is_err());
        assert!(bin.inspect().unwrap().recovery_required);
        fs::write(&h.installed, saved).unwrap();
        let result = bin.recover_set(&second.revision, &mut h).unwrap();
        if mode == "before" {
            assert_eq!(result, Outcome::Restored);
            check(&bin, &h, 1);
        } else {
            assert_eq!(result, Outcome::Committed);
            check(&bin, &h, 2);
        }
        assert_eq!(
            bin.recover_set(&second.revision, &mut h).unwrap(),
            Outcome::Unchanged
        );
        assert_eq!(h.calls, 2);
    }
}

#[test]
fn rollback_and_removal_reconcile_the_actual_setup_result_on_restart() {
    for action in [SetAction::Rollback, SetAction::Remove] {
        for mode in ["before", "after"] {
            let (d, bin, _) = fixture();
            let mut h = Host::new(d.path());
            for n in 1..=2 {
                let (req, plan) = prepare(&bin, n, &mut h);
                run(&bin, &req, &plan, &mut h).unwrap();
            }
            let req = Request::default();
            if matches!(action, SetAction::Remove) {
                h.inventory.cleanup = Some(crate::removal::Cleanup::Complete);
            }
            let plan = bin.plan_set(action.clone(), &req, None, &mut h).unwrap();
            h.mode = mode;
            assert!(matches!(
                run(&bin, &req, &plan, &mut h),
                Err(Error::Recovery)
            ));
            drop(bin);
            let bin = Bin::open(&d.path().join("bin")).unwrap();
            h.mode = "busy";
            assert!(matches!(
                bin.recover_set(&plan.revision, &mut h),
                Err(Error::Active)
            ));
            h.mode = "normal";
            if matches!(action, SetAction::Remove) {
                h.inventory.cleanup = Some(crate::removal::Cleanup::ReportUnavailable);
                assert!(matches!(
                    bin.recover_set(&plan.revision, &mut h),
                    Err(Error::Stale)
                ));
                h.inventory.cleanup = Some(crate::removal::Cleanup::Complete);
            }
            h.inventory.remaining.insert("new binding".into());
            assert!(matches!(
                bin.recover_set(&plan.revision, &mut h),
                Err(Error::Stale)
            ));
            assert!(bin.inspect().unwrap().recovery_required);
            h.inventory.remaining.clear();
            let result = bin.recover_set(&plan.revision, &mut h).unwrap();
            if mode == "before" {
                assert_eq!(result, Outcome::Restored);
                check(&bin, &h, 2);
            } else {
                assert_eq!(result, Outcome::Committed);
                if matches!(action, SetAction::Remove) {
                    assert!(!h.installed.exists() && !bin.root.join(ACTIVE).exists());
                    let set = bin.inspect().unwrap().products.unwrap();
                    assert_eq!(set.current, ProductSet::default());
                    assert!(set.previous.is_none());
                } else {
                    check(&bin, &h, 1);
                }
            }
            assert_eq!(h.calls, 3);
        }
    }
}

#[test]
fn tampered_journal_and_changed_server_are_preserved() {
    let (d, bin, _) = fixture();
    let mut h = Host::new(d.path());
    let (req, first) = prepare(&bin, 1, &mut h);
    h.mode = "before";
    assert!(matches!(
        run(&bin, &req, &first, &mut h),
        Err(Error::Recovery)
    ));
    let record = bin.root.join(RECORD);
    let bytes = fs::read(&record).unwrap();
    let mut state: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(state["format"], 2);
    state["suite"]["pending"]["after"]["mcp"]["version"] = "9.0.0".into();
    fs::write(&record, serde_json::to_vec(&state).unwrap()).unwrap();
    assert!(matches!(
        bin.recover_set(&first.revision, &mut h),
        Err(Error::Conflict)
    ));
    fs::write(&record, bytes).unwrap();
    let active = bin.root.join(ACTIVE);
    fs::write(&active, b"foreign").unwrap();
    assert!(bin.recover_set(&first.revision, &mut h).is_err());
    assert_eq!(fs::read(&active).unwrap(), b"foreign");
    assert!(bin.inspect().unwrap().recovery_required);
    fs::write(&active, b"server 1.0.1").unwrap();
    assert_eq!(
        bin.recover_set(&first.revision, &mut h).unwrap(),
        Outcome::Restored
    );
    assert!(!active.exists());
}

#[test]
fn unchanged_pair_and_held_development_build_do_not_trigger_setup() {
    let (d, bin, _) = fixture();
    let mut h = Host::new(d.path());
    let (req, first) = prepare(&bin, 1, &mut h);
    run(&bin, &req, &first, &mut h).unwrap();
    let selection = bin.resolve_set(&req, None).unwrap();
    let plan = bin
        .plan_set(
            SetAction::Activate {
                acquisition: selection.revision,
            },
            &req,
            None,
            &mut h,
        )
        .unwrap();
    assert_eq!(run(&bin, &req, &plan, &mut h).unwrap(), Outcome::Unchanged);
    assert_eq!(h.calls, 1);
    catalog(&bin, 2, false);
    let dev = Request {
        priority: vec![Mcp, Timbre, Product::Runtime],
        installed: [(
            Product::Runtime,
            release::Installed::Development {
                contracts: [("profile".into(), 1)].into(),
            },
        )]
        .into(),
        ..Default::default()
    };
    let selection = bin.resolve_set(&dev, None).unwrap();
    assert!(selection.installers.iter().all(|i| i.version == "1.0.1"));
    let plan = bin
        .plan_set(
            SetAction::Activate {
                acquisition: selection.revision,
            },
            &dev,
            None,
            &mut h,
        )
        .unwrap();
    assert_eq!(run(&bin, &dev, &plan, &mut h).unwrap(), Outcome::Unchanged);
    assert_eq!(h.calls, 1);
}

#[test]
fn format_one_direct_server_can_join_and_roll_back_without_download() {
    let (d, bin, mut context) = fixture();
    context.pinned.clear();
    let mut host = Host::new(d.path());
    catalog(&bin, 1, false);
    let first = bin.plan(Action::InstallOrUpdate, &context).unwrap();
    let saved = bin.package(&first.after.as_ref().unwrap().sha256);
    bin.apply(
        Action::InstallOrUpdate,
        &context,
        &first.revision,
        b"server 1.0.1",
        |_| true,
    )
    .unwrap();
    assert!(!saved.exists());
    catalog(&bin, 2, false);
    let req = Request {
        priority: vec![Mcp],
        ..Default::default()
    };
    let selected = bin.resolve_set(&req, None).unwrap();
    let data = [(Mcp, b"server 1.0.2".to_vec())].into();
    bin.stage_set(&req, None, &selected.revision, d.path(), &data, |_, _| true)
        .unwrap();
    let next = bin
        .plan_set(
            SetAction::Activate {
                acquisition: selected.revision,
            },
            &req,
            None,
            &mut host,
        )
        .unwrap();
    run(&bin, &req, &next, &mut host).unwrap();
    assert_eq!(fs::read(&saved).unwrap(), b"server 1.0.1");
    assert_eq!(fs::read(bin.root.join(ACTIVE)).unwrap(), b"server 1.0.2");
    let rollback = bin
        .plan_set(SetAction::Rollback, &req, None, &mut host)
        .unwrap();
    run(&bin, &req, &rollback, &mut host).unwrap();
    assert_eq!(fs::read(bin.root.join(ACTIVE)).unwrap(), b"server 1.0.1");
    assert_eq!(host.calls, 0);
}

#[test]
fn existing_app_requires_reviewed_adoption_then_update_can_roll_back() {
    let (d, bin, _) = fixture();
    let mut host = Host::new(d.path());
    fs::write(&host.installed, "1.0.1").unwrap();
    catalog(&bin, 2, false);
    let req = Request {
        priority: vec![Timbre],
        ..Default::default()
    };
    let selected = bin.resolve_set(&req, None).unwrap();
    let activate = SetAction::Activate {
        acquisition: selected.revision,
    };
    assert!(matches!(
        bin.plan_set(activate, &req, None, &mut host),
        Err(Error::Stale)
    ));
    let adopt = SetAction::AdoptTimbre;
    assert!(bin.plan_set(adopt.clone(), &req, None, &mut host).is_err());
    host.mode = "unqualified";
    assert!(matches!(
        bin.stage_adoption(&req, None, b"setup 1.0.1", &mut host),
        Err(Error::Untrusted)
    ));
    host.mode = "normal";
    assert!(
        bin.stage_adoption(&req, None, b"setup 1.0.2", &mut host)
            .is_err()
    );
    let saved = bin
        .stage_adoption(&req, None, b"setup 1.0.1", &mut host)
        .unwrap();
    assert_eq!(saved.version, "1.0.1");
    let plan = bin.plan_set(adopt.clone(), &req, None, &mut host).unwrap();
    assert_eq!(plan.setup.as_ref().unwrap().operation, AppOperation::Adopt);
    assert_ne!(
        plan.after.image.as_ref().unwrap().build.sha256,
        saved.sha256
    );
    fs::write(&host.installed, "1.0.1 modified").unwrap();
    assert!(run(&bin, &req, &plan, &mut host).is_err());
    assert!(bin.inspect().unwrap().products.is_none());
    fs::write(&host.installed, "1.0.1").unwrap();
    assert_eq!(
        run(&bin, &req, &plan, &mut host).unwrap(),
        Outcome::Committed
    );
    assert!(bin.plan_set(adopt, &req, None, &mut host).is_err());
    assert_eq!(host.calls, 0);
    assert!(bin.inspect().unwrap().products.unwrap().previous.is_none());

    let selection = bin.resolve_set(&req, None).unwrap();
    let data = [(Timbre, b"setup 1.0.2".to_vec())].into();
    bin.stage_set(&req, None, &selection.revision, d.path(), &data, |_, _| {
        true
    })
    .unwrap();
    let update = bin
        .plan_set(
            SetAction::Activate {
                acquisition: selection.revision,
            },
            &req,
            None,
            &mut host,
        )
        .unwrap();
    let setup = update.setup.as_ref().unwrap();
    assert_eq!(setup.operation, AppOperation::Update);
    assert_eq!(setup.filename.as_deref(), Some("Fixture 1.0.2.exe"));
    assert_eq!(
        setup.raw_arguments.as_ref().unwrap(),
        &format!(
            "/P /UPDATE /R /HERE /D={}",
            d.path().join("selected app").display()
        )
    );
    run(&bin, &req, &update, &mut host).unwrap();
    assert_eq!(host.calls, 1);
    let undo = bin
        .plan_set(SetAction::Rollback, &req, None, &mut host)
        .unwrap();
    assert_eq!(
        undo.setup.as_ref().unwrap().operation,
        AppOperation::Rollback
    );
    assert!(undo.setup.as_ref().unwrap().raw_arguments.is_none());
    host.mode = "no downgrade";
    assert!(matches!(
        run(&bin, &req, &undo, &mut host),
        Err(Error::Untrusted)
    ));
    assert_eq!(fs::read_to_string(&host.installed).unwrap(), "1.0.2");
    host.mode = "normal";
    run(&bin, &req, &undo, &mut host).unwrap();
    assert_eq!(fs::read_to_string(&host.installed).unwrap(), "1.0.1");
    assert_eq!(host.calls, 2);
}

#[test]
fn same_version_wrong_image_or_destination_keeps_the_recovery_record() {
    let (d, bin, _) = fixture();
    let mut h = Host::new(d.path());
    let (req, plan) = prepare(&bin, 1, &mut h);
    assert_eq!(plan.setup.as_ref().unwrap().operation, AppOperation::Fresh);
    h.mode = "after";
    assert!(matches!(
        run(&bin, &req, &plan, &mut h),
        Err(Error::Recovery)
    ));
    drop(bin);
    let bin = Bin::open(&d.path().join("bin")).unwrap();
    fs::write(&h.installed, "1.0.1 foreign").unwrap();
    assert!(bin.recover_set(&plan.revision, &mut h).is_err());
    assert!(bin.inspect().unwrap().recovery_required);
    let original = h.installed.clone();
    h.installed = d.path().join("other.exe");
    fs::write(&h.installed, "1.0.1").unwrap();
    assert!(bin.recover_set(&plan.revision, &mut h).is_err());
    assert!(bin.inspect().unwrap().recovery_required);
    h.installed = original;
    assert_eq!(fs::read_to_string(&h.installed).unwrap(), "1.0.1 foreign");
    fs::write(&h.installed, "1.0.1").unwrap();
    assert_eq!(
        bin.recover_set(&plan.revision, &mut h).unwrap(),
        Outcome::Committed
    );
    assert_eq!(h.calls, 1);
    check(&bin, &h, 1);
}

#[test]
fn rollback_refuses_an_incomplete_saved_set_before_any_setup() {
    let (d, bin, _) = fixture();
    let mut h = Host::new(d.path());
    for n in 1..=2 {
        let (req, plan) = prepare(&bin, n, &mut h);
        run(&bin, &req, &plan, &mut h).unwrap();
    }
    let record = bin.root.join(RECORD);
    let mut state: serde_json::Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    state["suite"]["previous"]["mcp"] = serde_json::Value::Null;
    fs::write(&record, serde_json::to_vec(&state).unwrap()).unwrap();
    assert!(matches!(
        bin.plan_set(SetAction::Rollback, &Request::default(), None, &mut h),
        Err(Error::Conflict)
    ));
    assert_eq!(
        fs::read_to_string(bin.root.join(ACTIVE)).unwrap(),
        "server 1.0.2"
    );
    assert_eq!(fs::read_to_string(&h.installed).unwrap(), "1.0.2");
    assert_eq!(h.calls, 2);
}

#[test]
fn partial_cleanup_never_authorizes_app_or_server_removal() {
    use crate::removal::{Check, Cleanup, Scope};
    let (d, bin, _) = fixture();
    let mut h = Host::new(d.path());
    let (req, first) = prepare(&bin, 1, &mut h);
    run(&bin, &req, &first, &mut h).unwrap();
    let scope = Scope::Everything {
        blender: Check::Absent,
        clients: Check::Ready,
    };
    let result = |code, bytes: Option<&[u8]>| Cleanup::from_timbre(&scope, Some(code), bytes);
    let bytes: Vec<_> = "mods\\楽譜\r\narchive.zip\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let partial = result(0, Some(&bytes));
    assert_eq!(
        partial,
        Cleanup::Leftovers(vec!["mods\\楽譜".into(), "archive.zip".into()])
    );
    assert_eq!(result(3, None), Cleanup::GameBusy);
    assert_eq!(result(4, None), Cleanup::BlenderBusy);
    assert_eq!(result(5, Some(&[])), Cleanup::ReportUnavailable);
    assert_eq!(result(2, None), Cleanup::Usage);
    let games = Cleanup::from_timbre(&Scope::Games, Some(0), Some(&[]));
    assert_eq!(games, Cleanup::GamesOnly);
    for report in [
        None,
        Some(games),
        Some(partial),
        Some(result(0, None)),
        Some(result(0, Some(&[1]))),
        Some(result(0, Some(&[0, 216]))),
        Some(result(0, Some(&bytes[..bytes.len() - 4]))),
        Some(result(1, Some(&[]))),
        Some(result(2, None)),
        Some(result(3, None)),
        Some(result(4, None)),
        Some(result(5, None)),
    ] {
        h.inventory.cleanup = report;
        assert!(bin.plan_set(SetAction::Remove, &req, None, &mut h).is_err());
        check(&bin, &h, 1);
    }
    h.inventory.cleanup = Some(result(0, Some(&[])));
    let plan = bin.plan_set(SetAction::Remove, &req, None, &mut h).unwrap();
    assert_eq!(
        plan.setup.as_ref().unwrap().operation,
        AppOperation::RemoveApp
    );
    h.inventory.cleanup = Some(Cleanup::BlenderBusy);
    assert!(run(&bin, &req, &plan, &mut h).is_err());
    check(&bin, &h, 1);
    assert_eq!(h.calls, 1);
}

#[test]
fn legacy_checkout_refresh_blocks_even_under_the_bin_lock_and_on_restart() {
    let (d, bin, _) = fixture();
    let mut host = Host::new(d.path());
    let (req, plan) = prepare(&bin, 1, &mut host);
    host.mode = "legacy checkout";
    assert!(matches!(
        run(&bin, &req, &plan, &mut host),
        Err(Error::Untrusted)
    ));
    assert_eq!(host.calls, 0);
    assert!(!bin.root.join(ACTIVE).exists());

    host.mode = "before";
    assert!(matches!(
        run(&bin, &req, &plan, &mut host),
        Err(Error::Recovery)
    ));
    drop(bin);
    let bin = Bin::open(&d.path().join("bin")).unwrap();
    host.mode = "legacy checkout";
    assert!(matches!(
        bin.recover_set(&plan.revision, &mut host),
        Err(Error::Untrusted)
    ));
    assert!(bin.inspect().unwrap().recovery_required);
    let active = bin.root.join(ACTIVE);
    assert_eq!(fs::read(&active).unwrap(), b"server 1.0.1");
    // Simulate an old checkout having replaced the server between sessions.
    fs::write(&active, b"checkout").unwrap();
    host.mode = "normal";
    assert!(bin.recover_set(&plan.revision, &mut host).is_err());
    assert_eq!(fs::read(&active).unwrap(), b"checkout");
    assert!(bin.inspect().unwrap().recovery_required);
    assert_eq!(host.calls, 1);
}
