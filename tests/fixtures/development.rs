//! Read the exact Overtone fixture bytes exported by Backline's test feature.
//! The simulated enrollment lives outside the producer input.
use super::*;
use products::RuntimeChange;
use serde_json::Value;
use std::sync::{Arc, Mutex};

struct Host {
    game: Game,
    enrolled: Mutex<DevelopmentEnrollment>,
}

impl DevelopmentAuthority for Host {
    fn lookup(&self, checkout: &str, game: Game, profile: &str) -> Result<DevelopmentEnrollment> {
        let active = self.enrolled.lock().unwrap();
        if self.game != game
            || profile != "fast"
            || active.trust.checkout != checkout
            || active.current.is_empty()
        {
            return Err(Error::Blocked);
        }
        Ok(DevelopmentEnrollment {
            trust: active.trust.clone(),
            current: active.current.clone(),
        })
    }
}

fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item[key].as_str().unwrap()
}

fn verified(vector: &Value, index: usize, trust: &DevelopmentTrust) -> DevelopmentBuild {
    let entry = &vector["builds"][index];
    let bytes = text(entry, "manifest").as_bytes();
    let signature = hex::decode(text(entry, "signature")).unwrap();
    let build = DevelopmentBuild::verify(trust, bytes, &signature).unwrap();
    assert_eq!(build.id().as_str(), text(entry, "id"));
    assert_eq!(build.profile(), "fast");
    let inputs = &vector["inputs"];
    build
        .verify_provenance(text(inputs, "provenance").as_bytes())
        .unwrap();
    let runtime = text(inputs, "runtime").as_bytes();
    build
        .verify_output(DevelopmentRole::Runtime, runtime)
        .unwrap();
    build
        .verify_output(DevelopmentRole::Schema, text(inputs, "schema").as_bytes())
        .unwrap();
    build
}

fn reject_edits(vector: &Value, index: usize, trust: &DevelopmentTrust, build: &DevelopmentBuild) {
    let entry = &vector["builds"][index];
    let inputs = &vector["inputs"];
    let runtime = text(inputs, "runtime").as_bytes();
    assert!(
        build
            .verify_output(DevelopmentRole::Schema, runtime)
            .is_err()
    );
    let modified = text(vector, "modified_runtime").as_bytes();
    assert_eq!(modified.len(), runtime.len());
    assert!(
        build
            .verify_output(DevelopmentRole::Runtime, modified)
            .is_err()
    );
    // Equivalent JSON with one extra byte is a different provenance document.
    let mut changed_source = text(inputs, "provenance").as_bytes().to_vec();
    changed_source.push(b'\n');
    assert!(build.verify_provenance(&changed_source).is_err());
    // A parse/serialize round trip can change key order. Preserve the signed bytes.
    let signature = hex::decode(text(entry, "signature")).unwrap();
    let mut changed = text(entry, "manifest").as_bytes().to_vec();
    changed.push(b'\n');
    assert!(DevelopmentBuild::verify(trust, &changed, &signature).is_err());
}

#[path = "development_cycle.rs"]
mod cycle;

fn vector(game: Game) -> (Value, DevelopmentTrust) {
    let exchange: Value = serde_json::from_str(DEVELOPMENT_VECTORS).unwrap();
    assert_eq!(exchange["format"], 1);
    let vectors = exchange["vectors"].as_array().unwrap();
    assert_eq!(vectors.len(), 2);

    let vector = vectors
        .iter()
        .find(|row| row["game"] == serde_json::json!(game))
        .unwrap();
    let enrollment = &vector["enrollment"];
    let trust = DevelopmentTrust {
        public_key: hex::decode(text(enrollment, "public_key"))
            .unwrap()
            .try_into()
            .unwrap(),
        builder: text(enrollment, "builder").into(),
        checkout: text(enrollment, "checkout").into(),
    };
    (vector.clone(), trust)
}

#[test]
fn read_only_producer_exchange() {
    if home::spawned() {
        return;
    }
    let store = home::store();
    let bin = Bin::create(&home::root().join("products")).unwrap();
    let prior = serde_json::to_value(bin.inspect().unwrap()).unwrap();
    for game in [Game::Wuwa, Game::Zzz] {
        let (vector, trust) = vector(game);
        let first = verified(&vector, 0, &trust);
        let next = verified(&vector, 1, &trust);
        reject_edits(&vector, 0, &trust, &first);
        reject_edits(&vector, 1, &trust, &next);
        assert_eq!(first.game(), game);
        assert_eq!(next.game(), game);
        assert_eq!(first.source_digest(), next.source_digest());
        assert_ne!(first.id(), next.id());
        assert_ne!(first.generation(), next.generation());
        let host = Arc::new(Host {
            game,
            enrolled: Mutex::new(DevelopmentEnrollment {
                trust: trust.clone(),
                current: first.id().as_str().into(),
            }),
        });
        let mut req = Request {
            priority: vec![Product::Runtime],
            runtime: Some(Runtime::fresh(game)),
            ..Default::default()
        };
        req.pinned.insert("settings".into(), 4);
        assert!(
            bin.check_development(&req, &store, &first, host.as_ref())
                .is_err()
        );
        req.pinned.insert("settings".into(), 3);
        let other = if game == Game::Wuwa {
            Game::Zzz
        } else {
            Game::Wuwa
        };
        req.runtime = Some(Runtime::fresh(other));
        assert!(
            bin.check_development(&req, &store, &first, host.as_ref())
                .is_err()
        );
        req.runtime = Some(Runtime::fresh(game));
        req.floors.push(stagehand::release::Stamp {
            sequence: 1,
            digest: "a".repeat(64),
        });
        assert!(matches!(
            bin.check_development(&req, &store, &first, host.as_ref()),
            Err(products::Error::Stale)
        ));
        req.floors.clear();
        let check =
            |build: &DevelopmentBuild| bin.check_development(&req, &store, build, host.as_ref());
        check(&first).unwrap();
        assert!(check(&next).is_err());
        let old = first.authorize(host.clone()).unwrap();
        host.enrolled.lock().unwrap().current = next.id().as_str().to_owned();
        assert!(check(&old).is_err());
        assert!(old.authorize(host.clone()).is_err());
        let current = next.authorize(host.clone()).unwrap();
        check(&current).unwrap();
        let (selection, folder) = signed_binding(&store, game);
        let binding = native::Bindings::open_user()
            .unwrap()
            .open_binding(&selection.id)
            .unwrap();
        // Verified bytes alone cannot authorize an operation.
        assert_blocked(&store, &bin, &req, &binding, &folder, &next);
        host.enrolled.lock().unwrap().trust.builder = "0".repeat(64);
        assert!(check(&current).is_err());
        host.enrolled.lock().unwrap().trust = trust.clone();
        host.enrolled.lock().unwrap().trust.public_key[0] ^= 1;
        assert!(check(&current).is_err());
        host.enrolled.lock().unwrap().trust = trust.clone();
        host.enrolled.lock().unwrap().trust.checkout = text(&vector, "invalidated_checkout").into();
        assert!(check(&current).is_err());
        host.enrolled.lock().unwrap().trust = trust;
        host.enrolled.lock().unwrap().current.clear();
        // Retirement invalidates previously authorized handles as well as fresh requests.
        for build in [&old, &current] {
            assert!(check(build).is_err());
            assert!(build.authorize(host.clone()).is_err());
            assert_blocked(&store, &bin, &req, &binding, &folder, build);
        }
    }
    assert_eq!(serde_json::to_value(bin.inspect().unwrap()).unwrap(), prior);
    assert!(store.accepted_catalog().unwrap().is_none());
}

fn assert_blocked(
    store: &Deployment,
    bin: &Bin,
    req: &Request,
    binding: &native::Binding,
    folder: &Path,
    build: &DevelopmentBuild,
) {
    let scoped = store.with_development(build);
    let install = scoped.target(binding.id()).unwrap();
    let before = install.status(&Snapshot::capture()).unwrap();
    for change in [
        RuntimeChange::SelectDevelopment(build),
        RuntimeChange::RepairDevelopment(build),
    ] {
        assert!(bin.review_runtime_change(req, binding, change).is_err());
    }
    assert!(matches!(
        scoped.source(build.game()).stage_development(build, folder),
        Err(Error::Blocked)
    ));
    assert!(matches!(
        install.plan(Intent::SelectDevelopment {
            build: build.id().clone()
        }),
        Err(Error::Blocked)
    ));
    assert!(install.prepare_development(build.id()).is_err());
    assert!(
        install
            .review_development_play(&["-krqlv=sd".into()])
            .is_err()
    );
    let after = install.status(&Snapshot::capture()).unwrap();
    assert_eq!(after.generation, before.generation);
    assert!(after.origin().is_none() && after.hold_revision.is_none());
    assert!(!folder.join("d3d12.dll").exists());
    assert!(install.pending_deployment().unwrap().is_none());
}
