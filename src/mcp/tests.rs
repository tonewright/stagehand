use super::*;
use Action::*;
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use std::sync::LazyLock;

static KEY: LazyLock<Ed25519KeyPair> = LazyLock::new(|| {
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

fn fixture() -> (tempfile::TempDir, Bin, Context) {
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
    assert!(matches!(
        bin.apply(InstallOrUpdate, &c, &first.revision, b"build 1", |_| false),
        Err(Error::Untrusted)
    ));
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
    state.format = 2;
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
