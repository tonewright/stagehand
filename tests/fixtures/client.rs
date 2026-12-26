//! Inert Windows PE for the isolated Proton test. No graphics, DLLs or network.
use std::{env, fs, path::PathBuf, thread, time::Duration};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    assert_eq!(args.len(), 2);
    assert_eq!(args[0], "-force-d3d12");
    let bundle = PathBuf::from(env::var_os("STAGEHAND_BUNDLE").unwrap());
    let reply = PathBuf::from(env::var_os("STAGEHAND_REPLY").unwrap());
    let challenge = env::var("STAGEHAND_CHALLENGE").unwrap();
    let text = fs::read_to_string(bundle.join("backline-example.txt")).unwrap();
    let manifest = fs::read(bundle.join("manifest.json")).unwrap();
    let mut body = format!("{challenge}\n{}\n{text}\n", args[1]).into_bytes();
    body.extend(manifest);
    let temp = reply.with_extension("tmp");
    fs::write(&temp, body).unwrap();
    fs::rename(temp, reply).unwrap();
    thread::sleep(Duration::from_secs(2));
}
