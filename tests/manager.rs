//! Signed end-to-end checks for the public Rust manager. No client is launched.
#![cfg(any(windows, target_os = "linux"))]

#[path = "fixtures/home.rs"]
mod home;
#[cfg(target_os = "linux")]
#[path = "fixtures/prefix.rs"]
mod prefix;

use stagehand::{
    backline::{Environment, Error, Game, prelude::Entry},
    manager::{Input, Location, Manager, Task},
};
use std::{
    fs,
    io::{self, Cursor, Read},
    path::Path,
};

#[test]
fn download_is_explicit() {
    let task: Task = serde_json::from_str(r#"{"kind":"install","source":"official"}"#).unwrap();
    assert!(matches!(
        task,
        Task::Install {
            source: Input::Official,
            ..
        }
    ));
    assert_eq!(serde_json::to_value(task).unwrap()["source"], "official");
    let task: Task =
        serde_json::from_str(r#"{"kind":"install","source":"https://other.invalid"}"#).unwrap();
    assert!(matches!(
        task,
        Task::Install {
            source: Input::Directory(_),
            ..
        }
    ));
}

fn mirror(url: &str) -> stagehand::backline::Result<Box<dyn Read>> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/copy-review/signed");
    let name = url.rsplit('/').next().unwrap();
    if name.ends_with(".zip") {
        assert!(url.starts_with("https://github.com/microsoft/DirectXShaderCompiler/"));
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file(
                "bin/x64/dxcompiler.dll",
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
        io::copy(
            &mut fs::File::open(source.join("dxcompiler.dll"))?,
            &mut archive,
        )?;
        return Ok(Box::new(Cursor::new(
            archive.finish().unwrap().into_inner(),
        )));
    }
    assert!(matches!(
        name,
        "index.toml" | "index.toml.sig" | "overtone-d3d12-runtime.dll" | "overtone.settings.json"
    ));
    Ok(Box::new(fs::File::open(source.join(name))?))
}

#[test]
fn fresh_locations_have_no_implicit_authority() {
    if home::spawned() {
        return;
    }
    let root = home::root();
    let location = Location {
        root: root.clone(),
        game: Game::Wuwa,
        environment: Environment::Windows,
    };
    assert!(Manager::new("", location.clone()).is_err());
    let manager = Manager::new("manager.one", location).unwrap();
    assert!(manager.status().is_err());
    assert!(manager.plan(Task::Remove {}).is_err());
    assert!(
        fs::read_dir(root.join("stagehand-integrations"))
            .unwrap()
            .all(|e| e.unwrap().file_name() == "manager.lock")
    );
    let _ = home::store();
}

#[test]
#[ignore = "requires detached signed fixtures under target/copy-review/signed"]
fn signed_manager_both_games() {
    if home::spawned() {
        return;
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/copy-review/signed");
    for game in [Game::Wuwa, Game::Zzz] {
        let base = home::root().join(format!("{game:?}"));
        let root = base.join("game");
        let library = base.join("mods");
        let description = game.description().unwrap();
        let starter = root.join(description.path(Entry::Starter));
        let client = root.join(description.path(Entry::Client));
        let bin = client.parent().unwrap();
        fs::create_dir_all(bin).unwrap();
        fs::write(starter, "inert").unwrap();
        fs::write(&client, "inert").unwrap();
        fs::create_dir(&library).unwrap();
        let compiler = bin.join("dxcompiler.dll");
        fs::write(&compiler, b"original").unwrap();
        let location = Location {
            root: root.clone(),
            game,
            #[cfg(windows)]
            environment: Environment::Windows,
            #[cfg(target_os = "linux")]
            environment: prefix::prefix(&base, "prefix"),
        };
        let manager = Manager::new("org.example.manager", location.clone()).unwrap();
        let rival = Manager::new("other", location).unwrap();
        let install = Task::Install {
            source: source.clone().into(),
            version: None,
            library: Some(library.clone()),
        };
        assert!(matches!(
            manager.run(install.clone(), |_| false),
            Err(Error::Cancelled)
        ));
        assert_eq!(manager.status().unwrap()["state"], "unregistered");
        let old = manager.plan(install.clone()).unwrap();
        let saved = base.join("old");
        fs::rename(&root, &saved).unwrap();
        fs::create_dir_all(bin).unwrap();
        fs::write(root.join(description.path(Entry::Starter)), "inert").unwrap();
        fs::write(&client, "inert").unwrap();
        fs::write(&compiler, b"original").unwrap();
        assert!(matches!(old.apply(), Err(Error::Stale)));
        assert_eq!(manager.status().unwrap()["state"], "unregistered");
        let runtime = bin.join("d3d12.dll");
        let approved = manager.plan(install.clone()).unwrap();
        assert!(approved.ready && approved.changed);
        // A dropped apply result is resolved through status, never a repeated write.
        drop(approved.apply().unwrap());
        let installed = manager.status().unwrap();
        assert_eq!(installed["state"], "installed");
        assert_eq!(installed["status"]["generation"], 1);
        assert!(matches!(approved.apply(), Err(Error::Stale)));
        assert_eq!(rival.status().unwrap()["state"], "unmanaged");
        assert!(rival.run(install.clone(), |_| true).is_err());
        assert_eq!(
            manager.run(install, |_| panic!("no change")).unwrap()["changed"],
            false
        );
        fs::remove_file(&runtime).unwrap();
        assert!(manager.run(Task::Repair { source: None }, |_| true).is_ok());
        assert!(runtime.is_file());
        assert!(manager.run(Task::Remove {}, |_| true).is_ok());
        assert_eq!(fs::read(compiler).unwrap(), b"original");
        assert!(library.exists() && !runtime.exists());
    }
}

#[test]
#[ignore = "requires detached signed fixtures under target/copy-review/signed"]
fn signed_download_and_cached_apply() {
    if home::spawned() {
        return;
    }
    for (i, game) in [Game::Wuwa, Game::Zzz].into_iter().enumerate() {
        let base = home::root().join(format!("{game:?}"));
        let root = base.join("root");
        let library = base.join("mods");
        let description = game.description().unwrap();
        for entry in [Entry::Starter, Entry::Client] {
            let file = root.join(description.path(entry));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"inert").unwrap();
        }
        fs::create_dir(&library).unwrap();
        let loc = Location {
            root,
            game,
            #[cfg(windows)]
            environment: Environment::Windows,
            #[cfg(target_os = "linux")]
            environment: prefix::prefix(&base, "prefix"),
        };
        let manager = Manager::new("manager.one", loc).unwrap();
        let install = Task::Install {
            source: Input::Official,
            version: None,
            library: Some(library),
        };
        // A bad signature cannot even trigger an asset request.
        assert!(
            manager
                .plan_with(install.clone(), |url| {
                    if url.ends_with(".sig") {
                        return Ok(Box::new(Cursor::new(vec![b'0'; 128])));
                    }
                    assert!(url.ends_with("/index.toml"));
                    mirror(url)
                })
                .is_err()
        );
        if i == 0 {
            for bad in ["overtone-d3d12-runtime.dll", ".zip"] {
                assert!(
                    manager
                        .plan_with(install.clone(), |url| {
                            if url.ends_with(bad) {
                                return Ok(Box::new(Cursor::new(b"short")));
                            }
                            mirror(url)
                        })
                        .is_err()
                );
            }
        }
        assert_eq!(manager.status().unwrap()["state"], "unregistered");
        let mut calls = Vec::new();
        let plan = manager
            .plan_with(install, |url| {
                assert_eq!(manager.status().unwrap()["state"], "unregistered");
                calls.push(url.to_string());
                mirror(url)
            })
            .unwrap();
        // Both games share the verified blobs.
        assert_eq!(calls.len(), if i == 0 { 5 } else { 2 }, "{calls:?}");
        assert!(plan.ready && plan.changed);
        assert_eq!(plan.apply().unwrap()["changed"], true);
        let update = manager
            .plan_with(
                Task::Update {
                    source: Input::Official,
                    version: None,
                },
                |url| {
                    assert!(url.contains("/index.toml"));
                    mirror(url)
                },
            )
            .unwrap();
        assert!(update.ready && !update.changed);
        manager.run(Task::Remove {}, |_| true).unwrap();
    }
}
