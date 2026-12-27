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
        Self {
            inventory: Inventory {
                target: "fixture app".into(),
                revision: "one".into(),
                timbre: None,
                library: Contracts::new(),
                remaining: BTreeSet::new(),
            },
            mode: "normal",
            calls: 0,
            installed: base.join("fixture-app"),
        }
    }
}

impl Platform for Host {
    fn inspect(&mut self) -> Result<Inventory> {
        if self.mode == "busy" {
            return Err(Error::Active);
        }
        let mut i = self.inventory.clone();
        i.timbre = if regular(&self.installed)? {
            Some(fs::read_to_string(&self.installed)?)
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
        self.mode != "bad" || p != Timbre
    }
    fn timbre(&mut self, setup: Option<(&Build, &Path)>) -> Result<()> {
        self.calls += 1;
        if self.mode == "before" {
            return Err(Error::Recovery);
        }
        if let Some((b, path)) = setup {
            assert_eq!(fs::read_to_string(path)?, format!("setup {}", b.version));
            fs::write(&self.installed, &b.version)?;
        } else {
            fs::remove_file(&self.installed)?;
        }
        if self.mode == "after" {
            return Err(Error::Recovery);
        }
        Ok(())
    }
}

fn catalog(bin: &Bin, sequence: u32, withdrawn: bool) {
    let mut index = format!("format=1\nsequence={sequence}\nexpires=\"9999-12-31\"\n");
    for n in 1..=sequence.min(2) {
        for (product, name, word) in [
            ("mcp", ACTIVE, "server"),
            ("timbre", "Timbre-setup.exe", "setup"),
        ] {
            let data = format!("{word} 1.0.{n}");
            index.push_str(&format!(
                r#"
[[release]]
product="{product}"
version="1.0.{n}"
commit="inert"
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
        }
    }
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
    let remove = bin.plan_set(SetAction::Remove, &req, None, &mut h).unwrap();
    run(&bin, &req, &remove, &mut h).unwrap();
    assert!(!h.installed.exists() && !bin.root.join(ACTIVE).exists());
    assert!(bin.inspect().unwrap().active.is_none());
}

#[test]
fn failed_prompts_and_stale_inventory_do_not_start_setup() {
    let (d, bin, _) = fixture();
    let mut h = Host::new(d.path());
    let (req, first) = prepare(&bin, 1, &mut h);
    for mode in ["busy", "bad", "changed"] {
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
