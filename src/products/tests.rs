use super::*;
use Action::*;
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use std::sync::LazyLock;

pub(super) static KEY: LazyLock<Ed25519KeyPair> = LazyLock::new(|| {
    let bytes = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    Ed25519KeyPair::from_pkcs8(bytes.as_ref()).unwrap()
});

pub(super) fn verify(bytes: &[u8], signature: &str, floors: &[Stamp]) -> Result<Catalog> {
    Ok(release::fixture(
        bytes,
        signature,
        floors,
        KEY.public_key().as_ref(),
    )?)
}

pub(super) fn fixture() -> (tempfile::TempDir, Bin, Context) {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&target).unwrap();
    let dir = tempfile::tempdir_in(target).unwrap();
    let bin = Bin::create(&dir.path().join("bin")).unwrap();
    let context = Context {
        pinned: [("profile".into(), 2)].into(),
        remaining: BTreeSet::new(),
        floors: vec![],
    };
    (dir, bin, context)
}

fn accept(bin: &Bin, sequence: u64, withdrawn: bool) -> Result<Stamp> {
    accept_rows(bin, sequence, |_| withdrawn)
}

fn accept_rows(bin: &Bin, sequence: u64, is_withdrawn: impl Fn(u64) -> bool) -> Result<Stamp> {
    let mut index = format!("format=1\nsequence={sequence}\nexpires=\"9999-12-31\"\n");
    for n in 1..=sequence.min(2) {
        let withdrawn = is_withdrawn(n);
        let data = format!("build {n}");
        index.push_str(&format!(
            r#"
[[release]]
product="mcp"
version="26.1226.{n}"
commit="inert"
published="2026-12-26"
withdrawn={withdrawn}
contracts={{profile=2}}
[[release.file]]
name="overtone-mcp.exe"
machine="{MACHINE}"
url="https://example.invalid/fixture"
size={}
sha256="{}"
"#,
            data.len(),
            digest(data.as_bytes())
        ));
    }
    let sig = hex::encode(KEY.sign(index.as_bytes()));
    assert!(Catalog::verify(index.as_bytes(), &sig, &[]).is_err());
    bin.accept(index.as_bytes(), &sig, &[])
}

fn apply(bin: &Bin, c: &Context, action: Action, data: &[u8]) -> Result<Outcome> {
    let plan = bin.plan(action, c)?;
    bin.apply(action, c, &plan.revision, data, |_| true)
}

#[test]
fn setup_offline_upgrade_rollback_and_retirement() {
    let (_d, bin, mut c) = fixture();
    let root = bin.root.clone();
    let active = root.join(ACTIVE);
    assert!(matches!(Bin::open(&root), Err(Error::Busy)));
    assert!(bin.plan(InstallOrUpdate, &c).is_err());
    let saved = root.join("library/archives");
    fs::create_dir_all(&saved).unwrap();
    fs::write(saved.join("archive"), "keep").unwrap();
    accept(&bin, 1, false).unwrap();
    let first = bin.plan(InstallOrUpdate, &c).unwrap();
    assert!(matches!(
        apply(&bin, &c, InstallOrUpdate, b"build X"),
        Err(Error::Release(release::Error::Artifact))
    ));
    let error = bin
        .apply(InstallOrUpdate, &c, &first.revision, b"build 1", |_| false)
        .unwrap_err();
    assert!(matches!(error, Error::Untrusted));
    assert_eq!(
        error.to_string(),
        "package or installed app could not be verified"
    );
    assert!(!active.exists());
    assert_eq!(
        apply(&bin, &c, InstallOrUpdate, b"build 1").unwrap(),
        Outcome::Committed
    );
    drop(bin);
    let bin = Bin::open(&root).unwrap();
    assert_eq!(
        apply(&bin, &c, InstallOrUpdate, b"").unwrap(),
        Outcome::Unchanged
    );
    accept(&bin, 2, false).unwrap();
    assert!(matches!(
        bin.apply(InstallOrUpdate, &c, &first.revision, b"build 2", |_| true),
        Err(Error::Stale)
    ));
    apply(&bin, &c, InstallOrUpdate, b"build 2").unwrap();
    assert_eq!(fs::read(&active).unwrap(), b"build 2");
    c.pinned.insert("profile".into(), 3);
    assert!(bin.plan(Rollback, &c).is_err());
    c.pinned.insert("profile".into(), 2);
    apply(&bin, &c, Rollback, b"").unwrap();
    assert_eq!(fs::read(&active).unwrap(), b"build 1");
    c.remaining.insert("timbre".into());
    assert!(matches!(bin.plan(Remove, &c), Err(Error::Shared)));
    c.remaining.clear();
    apply(&bin, &c, Remove, b"").unwrap();
    assert!(!active.exists());
    assert_eq!(fs::read(saved.join("archive")).unwrap(), b"keep");
}

#[test]
fn newer_catalog_cannot_turn_update_into_rollback() {
    let (_d, bin, context) = fixture();
    accept(&bin, 1, false).unwrap();
    apply(&bin, &context, InstallOrUpdate, b"build 1").unwrap();
    accept(&bin, 2, false).unwrap();
    apply(&bin, &context, InstallOrUpdate, b"build 2").unwrap();
    // The latest compatible row is now older than the active server.
    accept_rows(&bin, 3, |n| n == 2).unwrap();
    assert!(matches!(
        bin.plan(InstallOrUpdate, &context),
        Err(Error::Release(release::Error::Incompatible))
    ));
    assert_eq!(fs::read(bin.root.join(ACTIVE)).unwrap(), b"build 2");
    apply(&bin, &context, Rollback, b"").unwrap();
    assert_eq!(fs::read(bin.root.join(ACTIVE)).unwrap(), b"build 1");
}

#[test]
fn refused_selection_persists_floor_and_blocks_outdated_or_damaged_cache() {
    let (_d, bin, mut c) = fixture();
    let first = accept(&bin, 1, false).unwrap();
    apply(&bin, &c, InstallOrUpdate, b"build 1").unwrap();
    let root = bin.root.clone();
    let last = accept(&bin, 2, true).unwrap();
    drop(bin);
    let bin = Bin::open(&root).unwrap();
    assert!(matches!(
        bin.plan(InstallOrUpdate, &c),
        Err(Error::Release(release::Error::Incompatible))
    ));
    assert!(matches!(
        accept(&bin, 1, false),
        Err(Error::Release(release::Error::Replay))
    ));
    c.floors.push(Stamp {
        sequence: 3,
        digest: first.digest,
    });
    assert!(matches!(
        bin.plan(InstallOrUpdate, &c),
        Err(Error::Release(release::Error::Replay))
    ));
    c.floors.clear();
    fs::write(root.join(format!("index-{}.toml", last.digest)), b"torn").unwrap();
    assert!(bin.plan(InstallOrUpdate, &c).is_err());
    assert_eq!(fs::read(root.join(ACTIVE)).unwrap(), b"build 1");
}

#[test]
fn interrupted_swap_recovers_before_or_after_each_rename() {
    for phase in 0..=2 {
        let (_d, bin, c) = fixture();
        accept(&bin, 1, false).unwrap();
        apply(&bin, &c, InstallOrUpdate, b"build 1").unwrap();
        accept(&bin, 2, false).unwrap();
        let root = bin.root.clone();
        let mut state = bin.idle().unwrap();
        state.pending = Some(Pending {
            next: bin.plan(InstallOrUpdate, &c).unwrap().after,
        });
        bin.save(&state).unwrap();
        let active = root.join(ACTIVE);
        let old = root.join(backup(state.generation));
        if phase >= 1 {
            fs::rename(&active, &old).unwrap();
        }
        if phase == 2 {
            fs::write(&active, b"build 2").unwrap();
        }
        drop(bin);
        let bin = Bin::open(&root).unwrap();
        assert!(matches!(
            bin.plan(InstallOrUpdate, &c),
            Err(Error::Recovery)
        ));
        if phase == 1 {
            fs::write(&old, b"damaged").unwrap();
            assert!(bin.recover().is_err());
            assert!(bin.state().unwrap().pending.is_some());
            fs::write(&old, b"build 1").unwrap();
        }
        let (result, expected) = if phase == 2 {
            (Outcome::Committed, b"build 2")
        } else {
            (Outcome::Restored, b"build 1")
        };
        assert_eq!(bin.recover().unwrap(), result);
        assert_eq!(fs::read(&active).unwrap(), expected);
        assert_eq!(bin.recover().unwrap(), Outcome::Unchanged);
    }
}

#[test]
fn preserve_unknown_occupants_and_future_records() {
    let (_d, bin, c) = fixture();
    let root = bin.root.clone();
    let active = root.join(ACTIVE);
    fs::write(&active, b"foreign").unwrap();
    assert!(bin.plan(Remove, &c).is_err());
    assert_eq!(fs::read(&active).unwrap(), b"foreign");
    let mut state = bin.state().unwrap();
    state.format = SUITE_STATE_FORMAT;
    bin.save(&state).unwrap();
    drop(bin);
    let record = root.join(RECORD);
    let before = fs::read(&record).unwrap();
    assert!(matches!(Bin::open(&root), Err(Error::Conflict)));
    assert_eq!(fs::read(&record).unwrap(), before);
}

#[test]
fn interrupted_removal_keeps_journal_if_another_file_arrived() {
    let (_d, bin, c) = fixture();
    accept(&bin, 1, false).unwrap();
    apply(&bin, &c, InstallOrUpdate, b"build 1").unwrap();
    let mut state = bin.idle().unwrap();
    let old = bin.root.join(backup(state.generation));
    let active = bin.root.join(ACTIVE);
    state.pending = Some(Pending { next: None });
    bin.save(&state).unwrap();
    fs::rename(&active, &old).unwrap();
    fs::write(&active, b"unrelated").unwrap();
    assert!(matches!(bin.recover(), Err(Error::Conflict)));
    assert!(bin.state().unwrap().pending.is_some());
    assert_eq!(fs::read(&active).unwrap(), b"unrelated");
    assert_eq!(fs::read(&old).unwrap(), b"build 1");
    fs::remove_file(active).unwrap();
    assert_eq!(bin.recover().unwrap(), Outcome::Committed);
}

#[test]
fn reentrant_updates_are_rejected_during_platform_verification() {
    let (_d, bin, c) = fixture();
    accept(&bin, 1, false).unwrap();
    let plan = bin.plan(InstallOrUpdate, &c).unwrap();
    let result = bin.apply(InstallOrUpdate, &c, &plan.revision, b"build 1", |_| {
        assert!(matches!(accept(&bin, 2, true), Err(Error::Busy)));
        false
    });
    assert!(result.is_err());
    assert!(!bin.root.join(ACTIVE).exists());
    assert_eq!(bin.state().unwrap().floor.unwrap().sequence, 1);
}

#[test]
fn approval_does_not_follow_a_renamed_product_folder() {
    let (dir, bin, c) = fixture();
    accept(&bin, 1, false).unwrap();
    let plan = bin.plan(InstallOrUpdate, &c).unwrap();
    drop(bin);
    let renamed = dir.path().join("moved");
    fs::rename(dir.path().join("bin"), &renamed).unwrap();
    let bin = Bin::open(&renamed).unwrap();
    assert!(matches!(
        bin.apply(InstallOrUpdate, &c, &plan.revision, b"build 1", |_| true),
        Err(Error::Stale)
    ));
    assert!(!renamed.join(ACTIVE).exists());
}

#[test]
fn approval_needs_a_verifiable_catalog_after_platform_check() {
    let (_d, bin, c) = fixture();
    accept(&bin, 1, false).unwrap();
    apply(&bin, &c, InstallOrUpdate, b"build 1").unwrap();
    let stamp = accept(&bin, 2, false).unwrap();
    let plan = bin.plan(InstallOrUpdate, &c).unwrap();
    let before = fs::read(bin.root.join(RECORD)).unwrap();
    let result = bin.apply(InstallOrUpdate, &c, &plan.revision, b"build 2", |_| {
        fs::write(
            bin.root.join(format!("index-{}.toml", stamp.digest)),
            b"torn",
        )
        .unwrap();
        true
    });
    assert!(result.is_err());
    assert_eq!(fs::read(bin.root.join(ACTIVE)).unwrap(), b"build 1");
    assert_eq!(fs::read(bin.root.join(RECORD)).unwrap(), before);
}

fn pair(bin: &Bin, sequence: u64) -> Request {
    let mut index = format!("format=1\nsequence={sequence}\nexpires=\"9999-12-31\"\n");
    for (product, name, data) in [
        ("mcp", ACTIVE, "server"),
        ("timbre", "Timbre-setup.exe", "setup"),
    ] {
        index.push_str(&format!(
            r#"
[[release]]
product="{product}"
version="26.1226.1"
commit="inert"
published="2026-12-26"
contracts={{profile=2}}
[[release.file]]
name="{name}"
machine="{MACHINE}"
url="https://example.invalid/{name}"
size={}
sha256="{}"
"#,
            data.len(),
            digest(data.as_bytes())
        ));
    }
    bin.accept(
        index.as_bytes(),
        &hex::encode(KEY.sign(index.as_bytes())),
        &[],
    )
    .unwrap();
    Request {
        priority: vec![Product::Mcp, Product::Timbre],
        ..Default::default()
    }
}

#[test]
fn shared_cache_resumes_then_only_places_the_approved_server() {
    use Product::{Mcp, Timbre};
    let (dir, bin, context) = fixture();
    let request = pair(&bin, 1);
    let review = bin.resolve_set(&request, None).unwrap();
    assert_eq!(review.missing_installers, [Mcp, Timbre]);
    let first = [(Mcp, b"server".to_vec())].into();
    assert!(matches!(
        bin.stage_set(
            &request,
            None,
            &review.revision,
            dir.path(),
            &first,
            |_, _| true
        ),
        Err(Error::Conflict)
    ));
    assert!(bin.inspect().unwrap().active.is_none());
    drop(bin);
    let bin = Bin::open(&dir.path().join("bin")).unwrap();
    let resumed = bin.resolve_set(&request, None).unwrap();
    assert_eq!(resumed.revision, review.revision);
    assert_eq!(resumed.missing_installers, [Timbre]);
    let second = [(Timbre, b"setup".to_vec())].into();
    let mut checks = vec![];
    let ready = bin
        .stage_set(
            &request,
            None,
            &review.revision,
            dir.path(),
            &second,
            |p, path| {
                assert!(path.is_file());
                checks.push(p);
                true
            },
        )
        .unwrap();
    assert_eq!(checks, [Mcp, Timbre]);
    assert_eq!(fs::read(&ready.installers[&Timbre]).unwrap(), b"setup");
    assert!(!bin.root.join("Timbre-setup.exe").exists());
    assert!(!bin.root.join(ACTIVE).exists());
    assert!(matches!(
        bin.apply_cached_mcp(&context, &review.revision, |_| panic!()),
        Err(Error::Stale)
    ));
    let plan = bin.plan(InstallOrUpdate, &context).unwrap();
    assert_eq!(
        bin.apply_cached_mcp(&context, &plan.revision, |_| true)
            .unwrap(),
        Outcome::Committed
    );
    assert_eq!(fs::read(bin.root.join(ACTIVE)).unwrap(), b"server");
    assert_eq!(bin.inspect().unwrap().active, plan.after);
    assert!(matches!(
        bin.stage_set(
            &request,
            None,
            &review.revision,
            dir.path(),
            &first,
            |_, _| panic!()
        ),
        Err(Error::Stale)
    ));
    let mut other = Request {
        priority: vec![Timbre],
        ..Default::default()
    };
    assert_eq!(bin.resolve_set(&other, None).unwrap().installers.len(), 1);
    other.pinned.insert("profile".into(), 3);
    assert!(bin.resolve_set(&other, None).is_err());
    apply(&bin, &context, Remove, b"").unwrap();
    assert!(bin.inspect().unwrap().active.is_none());
}

#[test]
fn package_staging_rechecks_catalog_trust_and_all_cached_bytes() {
    use Product::{Mcp, Timbre};
    let (dir, bin, _) = fixture();
    let request = pair(&bin, 1);
    let old = bin.resolve_set(&request, None).unwrap();
    pair(&bin, 2);
    let plan = bin.resolve_set(&request, None).unwrap();
    let mut files = [(Mcp, b"tamper".to_vec()), (Timbre, b"setup".to_vec())].into();
    assert!(matches!(
        bin.stage_set(
            &request,
            None,
            &old.revision,
            dir.path(),
            &files,
            |_, _| panic!()
        ),
        Err(Error::Stale)
    ));
    assert!(matches!(
        bin.stage_set(
            &request,
            None,
            &plan.revision,
            dir.path(),
            &files,
            |_, _| panic!()
        ),
        Err(Error::Release(release::Error::Artifact))
    ));
    files.insert(Mcp, b"server".to_vec());
    assert!(matches!(
        bin.stage_set(
            &request,
            None,
            &plan.revision,
            dir.path(),
            &files,
            |_, _| false
        ),
        Err(Error::Untrusted)
    ));

    let result = bin.stage_set(
        &request,
        None,
        &plan.revision,
        dir.path(),
        &files,
        |p, _| {
            assert!(matches!(bin.accept(b"", "", &[]), Err(Error::Busy)));
            if p == Timbre {
                // Damage the first verified installer during the second prompt.
                let package = bin.package(&plan.installers[0].file.sha256);
                fs::write(package, b"tamper").unwrap();
            }
            true
        },
    );
    assert!(matches!(
        result,
        Err(Error::Release(release::Error::Artifact))
    ));
    assert!(!bin.root.join(ACTIVE).exists());
}

#[test]
fn a_whole_set_moves_past_a_contract_and_an_exact_runtime_never_moves() {
    let mut text = String::from("format=1\nsequence=2\nexpires=\"9999-12-31\"\n");
    for (n, contract) in [(1, 1), (2, 1), (3, 2)] {
        for product in ["runtime", "mcp", "timbre"] {
            text.push_str(&format!(
                r#"
[[release]]
product="{product}"
version="1.0.{n}"
commit="inert"
published="2026-12-26"
contracts={{description={contract}}}
[[release.file]]
name="{product}.bin"
machine="{MACHINE}"
url="https://example.invalid/{product}"
size=1
sha256="{}"
"#,
                digest(product.as_bytes())
            ));
        }
    }
    let catalog = verify(
        text.as_bytes(),
        &hex::encode(KEY.sign(text.as_bytes())),
        &[],
    )
    .unwrap();
    let versions = |request: &Request, current: &ProductSet| {
        request.preview(&catalog, current).map(|rows| {
            rows.iter()
                .map(|r| r.version.clone())
                .collect::<Vec<_>>()
                .join(" ")
        })
    };
    let build = || Build {
        version: "1.0.1".into(),
        size: 1,
        sha256: digest(b"installed"),
    };
    let mut current = ProductSet {
        timbre: Some(build()),
        ..Default::default()
    };
    let game = crate::backline::Game::Zzz;
    let whole = |current: &ProductSet| versions(&Request::whole(current, game), current).unwrap();
    assert_eq!(whole(&current), "1.0.3");
    current.mcp = Some(build());
    assert_eq!(whole(&current), "1.0.3 1.0.3");
    current.runtime = Some(RuntimeBuild::selected(&catalog, "1.0.1").unwrap());
    assert_eq!(whole(&current), "1.0.3 1.0.3 1.0.3");

    let mut alone = Request {
        priority: vec![Product::Runtime],
        pinned: [("description".into(), 1)].into(),
        ..Default::default()
    };
    assert_eq!(versions(&alone, &current).unwrap(), "1.0.2");
    alone.runtime = Some(Runtime::exact(game, "1.0.1"));
    assert_eq!(versions(&alone, &current).unwrap(), "1.0.1");
    current.runtime = Some(RuntimeBuild::selected(&catalog, "1.0.2").unwrap());
    assert_eq!(versions(&alone, &current).unwrap(), "1.0.1");
    alone.runtime = Some(Runtime::exact(game, "1.0.3"));
    assert!(versions(&alone, &current).is_err());
    current.runtime = None;
    alone.pinned.clear();
    alone.runtime = None;
    assert_eq!(versions(&alone, &current).unwrap(), "1.0.2");
    alone.runtime = Some(Runtime::exact(game, "1.0.1"));
    alone.priority.push(Product::Mcp);
    assert!(matches!(versions(&alone, &current), Err(Error::Conflict)));
}
