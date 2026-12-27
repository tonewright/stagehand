//! Run one test per disposable OS user environment. Process-local environment
//! changes would race other tests, especially when a child dies mid-commit.
use stagehand::backline::Deployment;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const MARKER: &str = "STAGEHAND_DISPOSABLE_USER";

fn scratch() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("target")
}

pub fn configure(command: &mut Command, home: &Path) {
    for name in [
        MARKER,
        "LOCALAPPDATA",
        "HOME",
        "USERPROFILE",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "OVERTONE_HOME",
        "TEMP",
        "TMP",
        "TMPDIR",
    ] {
        command.env(name, home);
    }
    let roaming = home.join("Roaming");
    fs::create_dir_all(&roaming).unwrap();
    command
        .env("APPDATA", &roaming)
        .env("XDG_CONFIG_HOME", &roaming);
}

pub fn root() -> PathBuf {
    let path = env::var_os(MARKER).expect("fixture process needs its own home");
    for key in [
        "LOCALAPPDATA",
        "XDG_STATE_HOME",
        "XDG_DATA_HOME",
        "OVERTONE_HOME",
    ] {
        assert_eq!(env::var_os(key).as_ref(), Some(&path), "{key}");
    }
    let path = PathBuf::from(path);
    assert!(
        path.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("handoff-home-")
    );
    assert_eq!(
        path.canonicalize().unwrap(),
        scratch()
            .canonicalize()
            .unwrap()
            .join(path.file_name().unwrap())
    );
    path
}

pub fn store() -> Deployment {
    root();
    Deployment::open_user().unwrap()
}

/// True in the parent after the isolated test completed.
pub fn spawned() -> bool {
    if env::var_os(MARKER).is_some() {
        root();
        return false;
    }
    fs::create_dir_all(scratch()).unwrap();
    let home = tempfile::Builder::new()
        .prefix("handoff-home-")
        .tempdir_in(scratch())
        .unwrap();
    run_in(home.path());
    true
}

/// Run this test in a fresh process against the same disposable user state.
pub fn run_in(home: &Path) {
    let mut command = Command::new(env::current_exe().unwrap());
    configure(&mut command, home);
    let name = std::thread::current();
    let output = command
        .args([
            "--exact",
            name.name().unwrap(),
            "--include-ignored",
            "--nocapture",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
}
