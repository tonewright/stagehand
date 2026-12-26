//! Standalone opt-in contract check linked with Overtone's own build.
//! See docs/KURO.md. No game paths, deployed binaries or real filesystem IO.
use overtone_io::Io;
#[cfg(test)]
use overtone_launch::runtime;
use overtone_launch::{
    Install, deploy,
    native::{self, Modules},
    payload,
};
use std::{path::Path, time::SystemTime};

const COMPILER: &str = "dxcompiler.dll";
const SCHEMA: &str = r#"{"version":1,"groups":[],"settings":[]}"#;
const INPUTS: [(&str, &str); 6] = [
    (COMPILER, "inert compiler"),
    (native::NATIVE_D3D12, "OvertoneD3d12Stub"),
    (native::NATIVE, "OvertoneNativeBackend"),
    (native::NATIVE_START, "OvertoneStartStub"),
    (native::NATIVE_RUNTIME, "OvertoneD3d12Runtime"),
    (payload::SCHEMA, SCHEMA),
];

fn fixture() -> (Io, Install) {
    let io = Io::memory(SystemTime::UNIX_EPOCH);
    let table = overtone_game::install_of("wuwa").unwrap();
    assert_eq!(Modules::of(table).unwrap(), Modules::Proxy);
    let root = Path::new("/game");
    for entry in [&table.start, &table.client] {
        let path = root.join(entry);
        io.files().make_folder(path.parent().unwrap()).unwrap();
        io.files().write(&path, b"inert").unwrap();
    }
    for folder in ["/library", "/release", "/cache"] {
        io.files().make_folder(Path::new(folder)).unwrap();
    }
    io.files()
        .write(Path::new("/library/archive"), b"keep")
        .unwrap();
    let install = Install::at_in(table, root, &io).unwrap();
    (io, install)
}

fn populate(io: &Io, folder: &str, names: &[&str]) {
    for &(name, text) in &INPUTS {
        if names.contains(&name) {
            io.files()
                .write(&Path::new(folder).join(name), text.as_bytes())
                .unwrap();
        }
    }
}

fn place(io: &Io, game: &Install, mode: Modules) -> bool {
    let backend = Path::new("/release").join(native::NATIVE);
    let library = Path::new("/library");
    let cache = Some(Path::new("/cache"));
    let report = match mode {
        Modules::Proxy => deploy::install(game, &backend, library, cache, None, io),
        Modules::D3d12 => deploy::install_as(game, (&backend, library, cache), None, mode, io),
    };
    assert_eq!(io.files().read(&library.join("archive")).unwrap(), b"keep");
    report.ready()
}

// Optional subprocess for tests/one_way.rs. The two workspaces use different
// Rust toolchains. Accept only a history of decisions, never paths or payloads.
#[cfg(not(test))]
fn main() {
    let (io, game) = fixture();
    populate(&io, "/release", &INPUTS.map(|(name, _)| name));
    let bin = game.binaries();
    // The test compiler predates installation. Its inert bytes can't match DXC's pin.
    populate(&io, bin.to_str().unwrap(), &[COMPILER]);
    assert!(place(&io, &game, Modules::Proxy));
    for action in std::env::args().skip(1) {
        match action.as_str() {
            "migrate" => assert!(place(&io, &game, Modules::D3d12)),
            "rollback" => assert!(place(&io, &game, Modules::Proxy)),
            "remove" => {
                deploy::remove(&game, &io).unwrap();
            }
            _ => panic!("unknown fixture action"),
        }
    }
    assert_eq!(
        io.files().read(Path::new("/library/archive")).unwrap(),
        b"keep"
    );
    for entry in io.files().list(&bin).unwrap() {
        if entry.name == game.game().client.file_name().unwrap() {
            continue;
        }
        let text = io.read_text(&bin.join(&entry.name)).unwrap();
        println!("{}\t{text}", entry.name.to_str().unwrap());
    }
}

#[test]
fn all_payload_subsets() {
    for mode in [Modules::Proxy, Modules::D3d12] {
        let required: &[&str] = match mode {
            Modules::Proxy => &[COMPILER, native::NATIVE, native::NATIVE_D3D12],
            Modules::D3d12 => &[COMPILER, native::NATIVE_RUNTIME],
        };
        let mut accepted = 0;
        for mask in 0..1usize << INPUTS.len() {
            let (io, game) = fixture();
            let names: Vec<_> = INPUTS
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, (name, _))| *name)
                .collect();
            populate(&io, "/release", &names);
            let ready = place(&io, &game, mode);
            assert_eq!(
                ready,
                required.iter().all(|n| names.contains(n)),
                "{mode:?} {names:?}"
            );
            if !ready {
                continue;
            }
            accepted += 1;
            let bin = game.binaries();
            assert!(deploy::deployed(&game, &io));
            let proxy = mode == Modules::Proxy;
            let mut expected = vec![
                (COMPILER, COMPILER),
                (
                    native::D3D12_TARGET,
                    if proxy {
                        native::NATIVE_D3D12
                    } else {
                        native::NATIVE_RUNTIME
                    },
                ),
            ];
            if proxy {
                expected.push((native::TARGET, native::NATIVE));
                if names.contains(&native::NATIVE_START) {
                    expected.push((native::START_TARGET, native::NATIVE_START));
                }
            }
            if names.contains(&payload::SCHEMA) {
                expected.push((payload::SCHEMA, payload::SCHEMA));
            }
            assert_eq!(io.files().list(&bin).unwrap().len(), expected.len() + 1);
            for (dest, source) in expected {
                assert_eq!(
                    io.files().read(&bin.join(dest)).unwrap(),
                    io.files()
                        .read(&Path::new("/release").join(source))
                        .unwrap()
                );
            }
        }
        eprintln!("{mode:?}: {accepted}/64 accepted, requires {required:?}");
    }
}

#[test]
fn cache_is_a_copy_source_and_the_schema_can_be_read_separately() {
    let (io, game) = fixture();
    populate(&io, "/cache", &[COMPILER, native::NATIVE_RUNTIME]);
    assert!(place(&io, &game, Modules::D3d12));
    let bin = game.binaries();
    assert_eq!(
        io.files().read(&bin.join(COMPILER)).unwrap(),
        b"inert compiler"
    );
    assert_eq!(
        io.files().read(&bin.join(native::D3D12_TARGET)).unwrap(),
        b"OvertoneD3d12Runtime"
    );
    // A settings screen can read the cached descriptor without another deploy.
    populate(&io, "/cache", &[payload::SCHEMA]);
    assert_eq!(
        runtime::schema_to_come(game.game(), None, Some(Path::new("/cache")), &io).as_deref(),
        Some(SCHEMA)
    );
    assert!(!io.is_file(&bin.join(payload::SCHEMA)));
    assert!(place(&io, &game, Modules::D3d12));
    assert_eq!(io.read_text(&bin.join(payload::SCHEMA)).unwrap(), SCHEMA);
}

#[test]
fn ordinary_wuwa_redeployment_reverts_an_explicit_standalone_selection() {
    let (io, game) = fixture();
    populate(&io, "/release", &INPUTS.map(|(name, _)| name));
    let bin = game.binaries();
    let snapshot = || {
        let mut files = std::collections::BTreeMap::new();
        for entry in io.files().list(&bin).unwrap() {
            let bytes = io.files().read(&bin.join(&entry.name)).unwrap();
            files.insert(entry.name, bytes);
        }
        files
    };
    assert!(place(&io, &game, Modules::Proxy));
    let baseline = snapshot();
    assert_eq!(baseline.len(), 6); // five deployment slots and the client
    assert!(place(&io, &game, Modules::D3d12));
    let reduced = snapshot();
    assert_eq!(reduced.len(), 4);
    assert!(!io.is_file(&bin.join(native::START_TARGET)));
    assert!(!io.is_file(&bin.join(native::TARGET)));
    assert!(native::is_runtime(&bin.join(native::D3D12_TARGET), &io));
    for name in [COMPILER, payload::SCHEMA] {
        assert_eq!(
            io.read_text(&bin.join(name)).unwrap(),
            io.read_text(&Path::new("/release").join(name)).unwrap()
        );
    }
    assert!(place(&io, &game, Modules::Proxy));
    assert_eq!(snapshot(), baseline);
}
