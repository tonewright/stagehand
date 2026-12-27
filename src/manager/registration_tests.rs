//! Reopen the private registry at each durable cut. No fault switches in the CLI.
use super::*;
use crate::manager::{Manager, Task};
#[path = "../../tests/fixtures/home.rs"]
mod home;
#[cfg(target_os = "linux")]
#[path = "../../tests/fixtures/prefix.rs"]
mod prefix;

#[test]
fn registration_boundaries() {
    if home::spawned() {
        return;
    }
    for game in [Game::Wuwa, Game::Zzz] {
        let base = home::root().join(format!("{game:?}"));
        let root = base.join("root");
        let library = base.join("mods");
        for entry in [prelude::Entry::Starter, prelude::Entry::Client] {
            let file = root.join(game.description().unwrap().path(entry));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"inert").unwrap();
        }
        fs::create_dir(&library).unwrap();
        let loc = Location {
            root: root.clone(),
            game,
            #[cfg(windows)]
            environment: Environment::Windows,
            #[cfg(target_os = "linux")]
            environment: prefix::prefix(&base, "prefix"),
        };
        let target = Target {
            game,
            root,
            environment: loc.environment.clone(),
            library,
            placement: Placement::GameLocal,
        };
        let manager = Manager::new("one", loc.clone()).unwrap();
        let rival = Manager::new("two", loc.clone()).unwrap();
        let open = || Registry::open(home::store(), "one".into()).unwrap();
        let reserve = || {
            let registry = open();
            let approval = registry.registration(&target).unwrap().0.revision;
            registry.reserve(target.clone(), approval).unwrap()
        };
        let recover = || manager.plan(Task::Recover {});
        reserve();
        assert_eq!(manager.status().unwrap()["state"], "recovery_required");
        assert_eq!(rival.status().unwrap()["state"], "unmanaged");
        assert!(rival.plan(Task::Recover {}).is_err());
        // A trailing separator gives the same physical slot a different
        // spelling, and therefore a different serialized checkpoint key.
        let mut alias = target.clone();
        alias.root.push("");
        let alias_manager = Manager::new(
            "two",
            Location {
                root: alias.root.clone(),
                ..loc
            },
        )
        .unwrap();
        assert_eq!(alias_manager.status().unwrap()["state"], "unmanaged");
        assert!(open().registration(&alias).is_err());
        let stale = recover().unwrap();
        assert_eq!(stale.preview["effect"], "clear_unbound");
        stale.apply().unwrap();
        let start = reserve();
        assert!(matches!(stale.apply(), Err(Error::Stale)));
        // A separate Backline caller can create even an identical binding. Our
        // earlier approval alone must never let this manager take it over.
        let unrelated = home::store()
            .register_reviewed(target.clone(), &start.approval)
            .unwrap();
        assert_eq!(manager.status().unwrap()["state"], "registration_uncertain");
        assert!(matches!(recover(), Err(Error::RegistrationUncertain)));
        unrelated.unregister().unwrap();
        recover().unwrap().apply().unwrap();

        let mut start = reserve();
        open().bind(&mut start).unwrap();
        assert_eq!(manager.status().unwrap()["operation"]["action"], "register");
        assert!(matches!(
            manager.plan(Task::Configure {}),
            Err(Error::RecoveryRequired)
        ));
        let plan = recover().unwrap();
        assert_eq!(plan.preview["effect"], "finish_registration");
        assert!(matches!(
            manager.run(Task::Recover {}, |_| false),
            Err(Error::Cancelled)
        ));
        assert_eq!(plan.apply().unwrap()["target"], start.id.unwrap());
        assert_eq!(manager.status().unwrap()["state"], "registered");
        assert!(plan.apply().is_err());
        assert_eq!(rival.status().unwrap()["state"], "unmanaged");
    }
}
