use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn call(request: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_stagehand"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn helper_accepts_no_caller_key_and_leaves_untrusted_input_untouched() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&base).unwrap();
    let dir = tempfile::tempdir_in(base).unwrap();
    let index = dir.path().join("index.toml");
    let sig = dir.path().join("index.toml.sig");
    let text = "format=1\nsequence=8\nexpires=\"9999-12-31\"\n";
    fs::write(&index, text).unwrap();
    fs::write(&sig, "00".repeat(64)).unwrap();
    let mut request = json!({"command":"select","version":1,"directory":dir.path(),"floors":[],"priority":["runtime","timbre"],"pinned":{},"machine":"windows-x86_64"});
    assert_eq!(call(request.clone())["error"], "release_rejected");
    request["installed"] = json!({
        "runtime":{"kind":"development","contracts":{"profile":2}},
        "timbre":{"kind":"release","version":"26.1226.10"}
    });
    assert_eq!(call(request.clone())["error"], "release_rejected");
    let mut invalid = request.clone();
    invalid["installed"]["runtime"]["trusted"] = json!(true);
    assert_eq!(call(invalid)["error"], "record_invalid");
    assert_eq!(fs::read_to_string(index).unwrap(), text);
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    fs::write(sig, "a".repeat(stagehand::release::MAX_SIGNATURE_BYTES + 1)).unwrap();
    assert_eq!(call(request.clone())["error"], "record_invalid");
    request["key"] = json!("untrusted");
    assert_eq!(call(request)["error"], "record_invalid");
}
