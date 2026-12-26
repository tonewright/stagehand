use stagehand::backline::Environment;
use std::{fs, os::unix::fs::symlink, path::Path};

pub fn prefix(base: &Path, name: &str) -> Environment {
    let prefix = base.join(name);
    for folder in ["Roaming", "Local"] {
        fs::create_dir_all(prefix.join("drive_c/users/fixture/AppData").join(folder)).unwrap();
    }
    let drives = prefix.join("dosdevices");
    fs::create_dir(&drives).unwrap();
    symlink("../drive_c", drives.join("c:")).unwrap();
    symlink(base, drives.join("d:")).unwrap();
    Environment::Proton {
        prefix,
        guest_user: "fixture".into(),
    }
}
