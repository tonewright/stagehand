//! Cooperating Windows processes for the isolated Proton tests. No graphics or network.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{self, Command},
    thread,
    time::{Duration, Instant},
};

fn wait(reply: &Path, gate: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !reply.with_extension(gate).exists() {
        assert!(Instant::now() < deadline, "timed out waiting for {gate}");
        thread::sleep(Duration::from_millis(25));
    }
}

fn starter(exe: &Path, args: &[String], reply: &Path, mode: &str) {
    let relay = exe.ends_with("relay.exe");
    if relay {
        fs::write(reply.with_extension("relay"), []).unwrap();
        wait(reply, "launch");
    } else {
        fs::write(reply.with_extension("starter"), []).unwrap();
        wait(reply, "advance");
        match mode {
            "missing" => return,
            "failed" => process::exit(37),
            "delayed" => {
                // Outlive this starter without making the client visible yet.
                Command::new(exe.with_file_name("relay.exe"))
                    .args(args)
                    .spawn()
                    .unwrap();
                return;
            }
            "overlap" => (),
            _ => panic!("unexpected handoff mode"),
        }
    }
    let client = if env::var_os("STAGEHAND_BUNDLE").is_some() {
        PathBuf::from(env::var_os("STAGEHAND_CLIENT").unwrap())
    } else {
        exe.parent()
            .unwrap()
            .join(r"Client\Binaries\Win64\Client-Win64-Shipping.exe")
    };
    Command::new(client).args(args).spawn().unwrap();
    if mode == "overlap" {
        wait(reply, "leave");
    }
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let reply = PathBuf::from(env::var_os("STAGEHAND_REPLY").unwrap());
    let exe = env::current_exe().unwrap();
    let mode = env::var("STAGEHAND_MODE").unwrap_or_default();
    if exe.ends_with("Wuthering Waves.exe")
        || exe.ends_with("FixtureStarter.exe")
        || exe.ends_with("relay.exe")
    {
        return starter(&exe, &args, &reply, &mode);
    }
    let body = if exe.ends_with("Client-Win64-Shipping.exe") {
        assert_eq!(args, ["-dx12", "-krqlv=sd", "fixture"]);
        b"wuwa-client".to_vec()
    } else {
        assert!(exe.ends_with("Backline-Example.exe"));
        assert_eq!(args.len(), 2);
        assert_eq!(
            args[0],
            if mode.is_empty() {
                "-force-d3d12"
            } else {
                "-dx12"
            }
        );
        let bundle = PathBuf::from(env::var_os("STAGEHAND_BUNDLE").unwrap());
        let challenge = env::var("STAGEHAND_CHALLENGE").unwrap();
        let text = fs::read_to_string(bundle.join("backline-example.txt")).unwrap();
        let manifest = fs::read(bundle.join("manifest.json")).unwrap();
        let mut body = format!("{challenge}\n{}\n{text}\n", args[1]).into_bytes();
        body.extend(manifest);
        body
    };
    let temp = reply.with_extension("tmp");
    fs::write(&temp, body).unwrap();
    fs::rename(temp, &reply).unwrap();
    if mode.is_empty() {
        thread::sleep(Duration::from_secs(2));
    } else {
        wait(&reply, "finish");
    }
}
