//! One fresh manager store and inert game per test. Never start a client.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
#[path = "fixtures/home.rs"]
mod home;

fn exchange(bytes: &[u8]) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_stagehand"))
        .arg("integration")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let output = child.wait_with_output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply["version"], 1);
    assert_eq!(
        output.status.success(),
        reply.get("result").is_some(),
        "{reply}"
    );
    reply
}

fn request(manager: &str, request: Value) -> Value {
    exchange(
        &serde_json::to_vec(&json!({"version":1,"manager":manager,"request":request})).unwrap(),
    )
}

fn call(request_body: Value) -> Value {
    let reply = request("fixture", request_body);
    assert!(reply.get("error").is_none(), "{reply}");
    reply["result"].clone()
}

fn approve(change: Value) -> Value {
    let plan = call(json!({"command":"plan","change":change}));
    assert_eq!(plan["ready"], true, "{plan}");
    call(json!({"command":"apply","change":change,"revision":plan["revision"]}))
}

fn selection(placement: &str) -> Value {
    let base = home::root();
    let root = base.join("game");
    let library = base.join("mods");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&library).unwrap();
    fs::write(root.join("Backline-Example.exe"), b"inert").unwrap();
    fs::write(library.join("mod"), b"user content").unwrap();
    json!({"root":root,"game":"example","library":library,"environment":{"kind":"windows"},"placement":placement})
}

#[test]
fn handshake_and_malformed_requests_never_touch_the_store() {
    if home::spawned() {
        return;
    }
    let version = Command::new(env!("CARGO_BIN_EXE_stagehand"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    assert_eq!(
        version.stdout,
        concat!("stagehand ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
    let caps = call(json!({"command":"capabilities"}));
    assert_eq!(caps["integration"], 1);
    assert_eq!(caps["workflow"], 1);
    assert_eq!(caps["official_download"], 1);
    assert_eq!(caps["launch"], false);
    assert_eq!(caps["presentation"], json!([1]));
    for request_body in [
        json!({"command":"capabilities","store":"."}),
        json!({"command":"workflow","location":{"game":"wuwa","root":"ignored","environment":{"kind":"windows"}},"task":{"kind":"remove","confirm":false}}),
        json!({"command":"workflow","location":{"game":"zzz","root":"ignored","environment":{"kind":"windows"}},"task":{"kind":"install","source":"ignored","layout":"proxy"}}),
        json!({"command":"plan","change":{"action":"deploy","target":"x","intent":{"action":"remove","layout":"proxy"}}}),
        json!({"command":"plan","change":{"action":"deploy","target":"x","intent":{"action":"install","release":"1","layout":"standalone"}}}),
        json!({"command":"apply","change":{"action":"paths","target":"x"},"owner":"backline","revision":"r"}),
        json!({"command":"begin_dispatch","target":"x","token":"t"}),
        json!({"command":"register","selection":{}}),
    ] {
        assert_eq!(
            request("fixture", request_body.clone())["error"],
            "record_invalid",
            "{request_body}"
        );
    }
    for input in [
        r#"{"version":2,"manager":"f","request":{"command":"capabilities"}}"#,
        r#"{"version":1,"manager":"f","manager":"f","request":{"command":"capabilities"}}"#,
    ] {
        assert_eq!(exchange(input.as_bytes())["error"], "record_invalid");
    }
    // A valid request at the documented 64 KiB limit must not be silently truncated above it.
    let mut bytes = br#"{"version":1,"manager":"f","request":{"command":"capabilities"}}"#.to_vec();
    bytes.resize(64 * 1024, b' ');
    assert_eq!(exchange(&bytes)["result"], caps);
    bytes.push(b' ');
    assert_eq!(exchange(&bytes)["error"], "record_invalid");
    assert!(!home::root().join("backline").exists());
}

#[test]
fn no_adoption_or_forged_product_inventory() {
    if home::spawned() {
        return;
    }
    let selection = selection("game_local");
    let store = home::store();
    let existing = store
        .register(serde_json::from_value(selection.clone()).unwrap())
        .unwrap();
    let change = json!({"action":"register","selection":selection});
    assert_eq!(
        request("fixture", json!({"command":"plan","change":change}))["error"],
        "conflict"
    );
    assert_eq!(
        request(
            "fixture",
            json!({"command":"inspect","target":existing.id()})
        )["error"],
        "conflict"
    );
    existing.unregister().unwrap();
    let id = approve(change.clone())["target"].clone();
    for intent in [
        json!({"action":"select_development","build":"1".repeat(64)}),
        json!({"action":"return_to_signed","release":"26.1224.0"}),
    ] {
        let change = json!({"action":"deploy","target":id,"intent":intent});
        assert_eq!(
            request("fixture", json!({"command":"plan","change":change}))["error"],
            "conflict"
        );
    }
    let survey = call(
        json!({"command":"discover","game":"example","sources":{"manual":[selection["root"]]}}),
    );
    assert_eq!(survey["candidates"][0]["bindings"], json!([id]), "{survey}");
    assert_eq!(
        request("another", json!({"command":"plan","change":change}))["error"],
        "conflict"
    );
    assert_eq!(
        request(
            "another",
            json!({"command":"plan","change":{"action":"unregister","target":id}})
        )["error"],
        "conflict"
    );
    let lock = fs::File::open(home::root().join("stagehand-integrations/manager.lock")).unwrap();
    lock.try_lock().unwrap();
    assert_eq!(
        request("fixture", json!({"command":"inspect","target":id}))["error"],
        "busy"
    );
    drop(lock);
    let path = home::root()
        .join("stagehand-integrations")
        .join(format!("{}.json", id.as_str().unwrap()));
    fs::write(path, b"{}").unwrap();
    assert_eq!(
        request("fixture", json!({"command":"inspect","target":id}))["error"],
        "record_invalid"
    );
    assert!(store.target(id.as_str().unwrap()).is_ok());
}

#[test]
fn deploy_recheck_and_remove_without_a_runner() {
    if home::spawned() {
        return;
    }
    let selection = selection("game_local");
    let target = approve(json!({"action":"register","selection":selection}))["target"].clone();
    let base = home::root();
    let slot = base.join("game/backline-example.txt");
    let preview = || {
        call(json!({"command":"preview","target":target,
        "profile":{"arguments":[],"tools":[]}}))
    };
    assert_eq!(preview(), json!({"ready":false,"reason":"not_installed"}));
    let mut stage =
        json!({"command":"resolve","game":"example","release":"demo-1","directory":base});
    let source = call(stage.clone());
    stage["command"] = json!("stage");
    stage["revision"] = json!("other");
    assert_eq!(request("fixture", stage.clone())["error"], "stale_plan");
    stage["revision"] = source["revision"].clone();
    assert_eq!(call(stage)["missing"], json!([]));
    let change =
        json!({"action":"deploy","target":target,"intent":{"action":"ensure","release":"demo-1"}});
    let plan = call(json!({"command":"plan","change":change}));
    fs::write(&slot, b"other").unwrap();
    assert_eq!(
        request(
            "fixture",
            json!({"command":"apply","change":change,"revision":plan["revision"]})
        )["error"],
        "stale_plan"
    );
    assert_eq!(fs::read(&slot).unwrap(), b"other");
    fs::remove_file(&slot).unwrap();
    approve(change);
    let ready = preview();
    assert_eq!(ready["ready"], true);
    assert_eq!(ready["release"], "demo-1");
    assert_eq!(ready["generation"], 1);
    assert_eq!(
        call(json!({"command":"inspect","target":target}))["status"]["release"],
        "demo-1"
    );
    assert_eq!(
        call(json!({"command":"plan","change":{"action":"unregister","target":target}}))["ready"],
        false
    );
    fs::remove_file(&slot).unwrap();
    let missing = preview();
    assert_eq!(missing["ready"], false);
    assert_eq!(missing["reason"], "deployment_conflict");
    assert!(!slot.exists());
    approve(json!({"action":"deploy","target":target,"intent":{"action":"repair"}}));
    assert_eq!(preview()["ready"], true);
    assert_eq!(fs::read(&slot).unwrap(), b"demo-1");
    approve(json!({"action":"deploy","target":target,"intent":{"action":"remove"}}));
    approve(json!({"action":"unregister","target":target}));
    assert!(!slot.exists());
    assert_eq!(fs::read(base.join("mods/mod")).unwrap(), b"user content");
}

#[test]
fn existing_runner_only_releases_one_matching_dispatch() {
    if home::spawned() {
        return;
    }
    let target =
        approve(json!({"action":"register","selection":selection("managed_external")}))["target"]
            .clone();
    let base = home::root();
    let release =
        call(json!({"command":"resolve","game":"example","release":"demo-1","directory":base}));
    call(
        json!({"command":"stage","game":"example","release":"demo-1","directory":base,"revision":release["revision"]}),
    );
    approve(
        json!({"action":"deploy","target":target,"intent":{"action":"ensure","release":"demo-1"}}),
    );
    let profile = json!({"arguments":[],"tools":[]});
    let preview = call(json!({"command":"preview","target":target,"profile":profile}));
    let presentation = json!({"v":1,"sha256":"aa".repeat(32)});
    let prepare = json!({"command":"prepare","target":target,"release":"demo-1","profile":profile,"presentation":presentation});
    let hold = call(prepare.clone());
    assert_eq!(hold["activation"], preview["activation"]);
    call(json!({"command":"cancel","target":target,"token":hold["token"]}));
    let hold = call(prepare);
    let begin = json!({"command":"begin","target":target,"profile":profile,"presentation":presentation,"token":hold["token"]});
    let mut changed_runner = begin.clone();
    changed_runner["presentation"]["sha256"] = json!("bb".repeat(32));
    assert_eq!(request("fixture", changed_runner)["error"], "stale_plan");
    let mut changed = begin.clone();
    changed["profile"]["arguments"] = json!(["--different"]);
    assert_eq!(request("fixture", changed)["error"], "stale_plan");
    let sent = call(begin.clone());
    assert_eq!(sent["dispatch_once"], true);
    assert_eq!(request("fixture", begin)["error"], "stale_plan");
    assert_eq!(
        call(json!({"command":"observe","target":target,"session":sent["session"]}))["activity"],
        "unknown"
    );
    let status = call(json!({"command":"inspect","target":target}));
    let mut abandon = json!({"command":"reconcile_cancelled","target":target,"hold_revision":status["status"]["hold_revision"],"owner_stopped":false});
    assert_eq!(request("fixture", abandon.clone())["error"], "conflict");
    abandon["owner_stopped"] = json!(true);
    let mut stale = abandon.clone();
    stale["hold_revision"] = json!("cc".repeat(32));
    assert_eq!(request("fixture", stale)["error"], "stale_plan");
    call(abandon);
}
