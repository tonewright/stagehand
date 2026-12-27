//! Ephemeral authority for inert fixture bytes only. No signing key on disk.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use serde_json::json;
use stagehand::wuwa::execution::FirstEnrollment;

struct Fixture {
    key: Ed25519KeyPair,
    root: PathBuf,
    policy: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let user = home::root();
        let root = user.join("publication");
        let checkout = user.join("checkout");
        let policy = user.join("Stagehand/writers.json");
        for path in [
            root.join("bin/dev"),
            root.join("current/dev"),
            checkout.clone(),
            user.join("Stagehand"),
        ] {
            fs::create_dir_all(path).unwrap()
        }
        let key = Ed25519KeyPair::from_pkcs8(
            Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
                .unwrap()
                .as_ref(),
        )
        .unwrap();
        let spki = STANDARD.encode(
            [
                hex::decode("302a300506032b6570032100").unwrap().as_slice(),
                key.public_key().as_ref(),
            ]
            .concat(),
        );
        let mut trust: Value = if policy.exists() {
            serde_json::from_slice(&fs::read(&policy).unwrap()).unwrap()
        } else {
            json!({"revision":1,"developers":[]})
        };
        trust["developers"].as_array_mut().unwrap().push(json!({
            "home":root,"checkout":checkout,"spki":spki,"builder":"b".repeat(64),
            "bins":{"overtone-handoff":[],"timbre":[],"overtone-mcp":[],"spike_d3d12":[]},
            "profiles":["dev"],"rustc":"host: x86_64-pc-windows-msvc","allow_dirty":true
        }));
        fs::write(&policy, serde_json::to_vec(&trust).unwrap()).unwrap();
        Self { key, root, policy }
    }
    fn image(&self, bin: &str) -> PathBuf {
        self.root.join("bin").join("dev").join(format!("{bin}.exe"))
    }
    fn record(&self, bin: &str) -> PathBuf {
        self.root.join("current/dev").join(format!("{bin}.json"))
    }
    fn publish(&self, bin: &str, bytes: &[u8], generation: &str) -> Value {
        let path = self.image(bin);
        fs::write(&path, bytes).unwrap();
        let payload = json!({
            "v":1,"custody":1,"profile":"dev","builder":"b".repeat(64),"features":[],
            "target":"x86_64-pc-windows-msvc","rustc":"host: x86_64-pc-windows-msvc",
            "bin":bin,"role":match bin {"overtone-handoff"=>"handoff","spike_d3d12"=>"spike",_=>bin},
            "pkg":if bin=="spike_d3d12"{"overtone-launch"}else{bin},
            "kind":if bin=="spike_d3d12"{"example"}else{"bin"},
            "checkout":home::root().join("checkout"),"path":path,"size":bytes.len(),
            "sha256":hex::encode(ring::digest::digest(&ring::digest::SHA256,bytes)),
            "dirty":true,"tree":"d".repeat(64),"lock":"f".repeat(64),"revision":"1".repeat(40),
            "generation":generation.repeat(64)
        });
        self.sign(bin, &payload.to_string());
        payload
    }
    fn sign(&self, bin: &str, raw: &str) {
        let sig = self
            .key
            .sign(&[b"overtone.writer.dev.v1\0".as_slice(), raw.as_bytes()].concat());
        let envelope = json!({"payload":STANDARD.encode(raw),"sig":STANDARD.encode(sig.as_ref())});
        fs::write(self.record(bin), envelope.to_string()).unwrap();
    }
}

#[test]
fn first_enrollment_requires_clean_pinned_publications_and_preserves_existing_trust() {
    if home::spawned() {
        return;
    }
    let f = Fixture::new();
    let mut policy: Value = serde_json::from_slice(&fs::read(&f.policy).unwrap()).unwrap();
    fs::remove_file(&f.policy).unwrap();
    let name = "overtone-handoff";
    let mut inventory = builds();
    inventory.helper = f.image(name);
    let mut payload = f.publish(name, b"fixture", "a");
    let review =
        |policy: &Value| FirstEnrollment::review(&inventory, &serde_json::to_vec(policy).unwrap());
    assert!(review(&policy).is_err());
    policy["developers"][0]["allow_dirty"] = json!(false);
    assert!(review(&policy).is_err());
    payload["dirty"] = json!(false);
    f.sign(name, &payload.to_string());
    let mut wrong = policy.clone();
    wrong["developers"][0]["builder"] = json!("c".repeat(64));
    assert!(review(&wrong).is_err());
    let fresh = || review(&policy).unwrap();
    let first = fresh();
    assert!(first.projected.eligible);
    assert!(!inventory.inspect().unwrap().eligible);
    assert!(first.install(&inventory, "wrong revision").is_err());
    let plan = fresh();
    let id = plan.revision().unwrap();
    let lock = f.root.join("inventory.lock");
    fs::write(&lock, "busy").unwrap();
    assert!(plan.install(&inventory, &id).is_err());
    assert_eq!(fs::read(&lock).unwrap(), b"busy");
    fs::remove_file(lock).unwrap();
    let plan = fresh();
    let id = plan.revision().unwrap();
    payload["generation"] = json!("c".repeat(64));
    f.sign(name, &payload.to_string());
    assert!(plan.install(&inventory, &id).is_err());
    assert!(!f.policy.exists());
    let plan = fresh();
    let id = plan.revision().unwrap();
    fs::write(&f.policy, b"another policy").unwrap();
    assert!(plan.install(&inventory, &id).is_err());
    assert_eq!(fs::read(&f.policy).unwrap(), b"another policy");
    fs::remove_file(&f.policy).unwrap();
    let plan = fresh();
    let id = plan.revision().unwrap();
    plan.install(&inventory, &id).unwrap();
    inventory.verify().unwrap();
    assert!(review(&policy).is_err());
    let checkout = home::root().join("checkout");
    fs::rename(&checkout, home::root().join("retired")).unwrap();
    fs::create_dir(&checkout).unwrap();
    assert!(inventory.inspect().is_err());
}

#[test]
fn signed_dirty_rebuilds_require_the_enrolled_scope_and_current_receipt() {
    if home::spawned() {
        return;
    }
    let f = Fixture::new();
    let mut inventory = builds();
    let bin = "overtone-handoff";
    inventory.helper = f.image(bin);
    let baseline = f.publish(bin, b"MZ1", "a");
    for name in ["timbre", "overtone-mcp", "spike_d3d12"] {
        f.publish(name, b"MZ2", "b");
    }
    let report = inventory.inspect().unwrap();
    assert!(report.eligible, "{report:?}");
    assert_eq!(report.candidates.len(), 3);
    inventory.verify().unwrap();
    let policy = fs::read(&f.policy).unwrap();
    let mut restricted: Value = serde_json::from_slice(&policy).unwrap();
    restricted["developers"][0]["allow_dirty"] = json!(false);
    fs::write(&f.policy, restricted.to_string()).unwrap();
    assert!(inventory.verify().is_err());
    fs::write(&f.policy, &policy).unwrap();
    for unknown in ["renamed.exe", "overtone.exe.old-42", "timbre-simulate.exe"] {
        let extra = inventory.helper.with_file_name(unknown);
        fs::write(&extra, b"MZ1").unwrap();
        assert!(inventory.verify().is_err());
        fs::remove_file(extra).unwrap();
    }
    for (field, wrong) in [
        ("v", json!(2)),
        ("custody", json!(0)),
        ("extra", json!(false)),
        ("dirty", json!("false")),
        ("revision", json!("F".repeat(40))),
        ("tree", json!("?")),
        ("builder", json!("0".repeat(64))),
        ("target", json!("wrong")),
        ("rustc", json!("other")),
        ("checkout", json!(home::root())),
        ("role", json!("cli")),
        ("bin", json!("overtone")),
        ("pkg", json!("timbre")),
        ("kind", json!("example")),
        ("profile", json!("fast")),
        ("path", json!(f.image("timbre"))),
        ("size", json!(1)),
        ("features", json!(["unknown"])),
        ("generation", json!("0")),
    ] {
        let mut value = baseline.clone();
        value[field] = wrong;
        f.sign(bin, &value.to_string());
        assert!(!inventory.inspect().unwrap().eligible, "{field}");
    }
    f.sign(bin, &baseline.to_string().replacen('{', "{\"v\":1,", 1));
    assert!(inventory.verify().is_err());
    f.sign(bin, &baseline.to_string());
    let receipt = f.record(bin);
    let saved = fs::read_to_string(&receipt).unwrap();
    let mut bad: Value = serde_json::from_str(&saved).unwrap();
    bad["sig"] = json!(STANDARD.encode([0; 64]));
    fs::write(&receipt, bad.to_string()).unwrap();
    assert!(inventory.verify().is_err());
    fs::write(&receipt, &saved).unwrap();
    fs::write(f.image(bin), b"MZ3").unwrap();
    assert!(inventory.verify().is_err());
    f.publish(bin, b"MZ3", "c");
    inventory.verify().unwrap();
    assert_ne!(report, inventory.inspect().unwrap());
    let lock = f.root.join("inventory.lock");
    fs::write(&lock, "held").unwrap();
    assert!(inventory.verify().is_err());
    assert_eq!(fs::read_to_string(&lock).unwrap(), "held");
    fs::remove_file(lock).unwrap();
    fs::remove_file(f.image("timbre")).unwrap();
    assert!(!inventory.inspect().unwrap().eligible);
    f.publish("timbre", b"MZ2", "b");
    fs::remove_file(receipt).unwrap();
    assert!(inventory.verify().is_err());
    f.publish(bin, b"MZ1", "a");
    inventory.verify().unwrap();
    fs::remove_file(f.policy).unwrap();
    assert!(!inventory.inspect().unwrap().eligible);
}

#[test]
fn independent_profiles_and_revisions_can_share_custody() {
    if home::spawned() {
        return;
    }
    let f = Fixture::new();
    let mut policy: Value = serde_json::from_slice(&fs::read(&f.policy).unwrap()).unwrap();
    policy["developers"][0]["profiles"] = json!(["dev", "fast"]);
    fs::write(&f.policy, policy.to_string()).unwrap();
    let mut inventory = builds();
    inventory.helper = f.image("overtone-handoff");
    f.publish("overtone-handoff", b"helper", "a");
    fs::create_dir(f.root.join("bin").join("fast")).unwrap();
    fs::create_dir(f.root.join("current").join("fast")).unwrap();
    for bin in ["timbre", "overtone-mcp"] {
        let mut newer = f.publish(bin, b"fast", "b");
        let fast = f.root.join("bin").join("fast").join(format!("{bin}.exe"));
        newer["profile"] = json!("fast");
        newer["revision"] = json!("2".repeat(40));
        newer["tree"] = json!("3".repeat(64));
        newer["path"] = json!(fast);
        f.sign(bin, &newer.to_string());
        fs::rename(f.image(bin), &fast).unwrap();
        fs::rename(
            f.record(bin),
            f.root
                .join("current")
                .join("fast")
                .join(format!("{bin}.json")),
        )
        .unwrap();
        f.publish(bin, b"development", "c");
        if bin == "overtone-mcp" {
            inventory.running.extend([fast, f.image(bin)]);
        }
    }
    let review = inventory.inspect().unwrap();
    assert!(review.eligible, "{review:?}");
    assert_eq!(review.candidates.len(), 4);
    assert_eq!(review.candidates.iter().filter(|e| e.running).count(), 2);
    policy["developers"][0]["profiles"] = json!(["dev"]);
    fs::write(f.policy, policy.to_string()).unwrap();
    assert!(!inventory.inspect().unwrap().eligible);
}

#[test]
fn ordinary_outputs_are_distinct_from_publications_and_cannot_borrow_their_trust() {
    if home::spawned() {
        return;
    }
    use stagehand::wuwa::execution::Output;
    let f = Fixture::new();
    let mut inventory = builds();
    inventory.helper = f.image("overtone-handoff");
    f.publish("overtone-handoff", b"helper", "a");
    f.publish("overtone-mcp", b"library tools", "b");
    f.publish("timbre", b"writer", "c");
    inventory.running.insert(f.image("overtone-mcp"));
    let root = home::root().join("pooled/target");
    inventory.development.insert(root.clone());
    let other = home::root().join("other/target");
    inventory.development.insert(other.clone());
    let absent = inventory.inspect().unwrap();
    assert!(absent.eligible);
    fs::create_dir_all(root.join("debug/deps")).unwrap();
    let object = root.join("debug/deps/history.rlib");
    fs::write(&object, b"old compiler data").unwrap();
    let before = inventory.inspect().unwrap();
    assert!(before.eligible);
    assert_ne!(before, absent);
    fs::write(object, b"ordinary rebuild").unwrap();
    assert_eq!(before, inventory.inspect().unwrap());
    fs::rename(&root, root.with_file_name("retired")).unwrap();
    fs::create_dir(&root).unwrap();
    assert_ne!(before, inventory.inspect().unwrap());
    inventory.running.insert(f.image("timbre"));
    let active = inventory.inspect().unwrap();
    assert!(!active.eligible);
    assert!(
        active
            .candidates
            .iter()
            .any(|e| e.verdict == Verdict::ActiveWriter && e.proof.is_some())
    );
    inventory.running.remove(&f.image("timbre"));
    for (relative, origin, verdict) in [
        (
            "ready/timbre@older/timbre.exe",
            Output::Ready,
            Verdict::Unrecognized,
        ),
        (
            "ready/timbre@other/timbre.exe.next",
            Output::Ready,
            Verdict::Replacement,
        ),
        (
            "x86_64-pc-windows-msvc/measure/examples/spike_d3d12.exe",
            Output::Example,
            Verdict::Unrecognized,
        ),
        ("fast/timbre.exe", Output::Cargo, Verdict::Unrecognized),
        (
            "release/deps/innocent-123.exe",
            Output::Cache,
            Verdict::Unrecognized,
        ),
    ] {
        let path = other.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::hard_link(f.image("timbre"), &path).unwrap();
        let review = inventory.inspect().unwrap();
        assert!(!review.eligible);
        let found = review.candidates.iter().find(|e| e.path == path).unwrap();
        assert_eq!(found.output, Some(origin));
        assert_eq!(found.verdict, verdict);
        let original = review
            .candidates
            .iter()
            .find(|e| e.path == f.image("timbre"))
            .unwrap();
        assert_eq!(
            found.physical.as_ref().unwrap().1,
            original.physical.as_ref().unwrap().1
        );
        assert!(found.proof.is_none());
    }
}

// Exercise a second enrolled checkout across a persistent approval, without
// touching the real builder's publication or running a synthetic writer.
pub(super) fn rebuild(selected: &Selection, pkg: &Package) {
    let config = home::root().join("Stagehand/writers.json");
    let saved = fs::read(&config).unwrap();
    let f = Fixture::new();
    f.publish("timbre", b"MZ1", "a");
    let mut sources = builds();
    let root = home::root().join("new/target");
    sources.development.insert(root.clone());
    let open = || Executor::open(selected, &sources).unwrap();
    let mut session = open();
    let review = session.release(pkg).unwrap();
    let approved = approve(&mut session, review);
    let cache = root.join("ready/timbre@new");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("timbre.exe"), b"stale").unwrap();
    assert!(session.apply(&approved, Some(pkg), |_| panic!()).is_err());
    drop(session);
    fs::remove_file(cache.join("timbre.exe")).unwrap();
    let mut session = open();
    assert!(matches!(
        session.apply(&approved, Some(pkg), |_| panic!()),
        Err(handoff::Error::Stale)
    ));
    session.cancel(&approved).unwrap();
    drop(session);
    for (bytes, generation) in [(b"MZ2", "b"), (b"MZ2", "c")] {
        let mut executor = open();
        let review = executor.release(pkg).unwrap();
        let approved = approve(&mut executor, review);
        assert!(
            fs::File::options()
                .write(true)
                .open(f.record("timbre"))
                .is_err()
        );
        assert!(fs::File::create_new(f.root.join("inventory.lock")).is_err());
        drop(executor);
        f.publish("timbre", bytes, generation);
        let mut executor = open();
        assert!(matches!(
            executor.apply(&approved, Some(pkg), |_| panic!()),
            Err(handoff::Error::Stale)
        ));
        assert_eq!(executor.latest().unwrap().unwrap().state(), State::Approved);
        executor.cancel(&approved).unwrap();
    }
    fs::write(config, saved).unwrap();
}
