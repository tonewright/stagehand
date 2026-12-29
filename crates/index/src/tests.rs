use super::*;
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use time::macros::date;

fn row(product: &str, version: u32, contracts: &str) -> String {
    format!(
        r#"
[[release]]
product="{product}"
version="26.1226.{version}"
commit="fixture"
published="2026-12-26"
contracts={{ {contracts} }}
[[release.file]]
name="file"
machine="windows-x86_64"
url="https://example.invalid/file"
size=4
sha256="{}"
"#,
        hash(b"test")
    )
}

fn document(rows: &str) -> String {
    format!("format=1\nsequence=8\nexpires=\"9999-12-31\"\n{rows}")
}

fn sign(text: &str) -> (String, Vec<Vec<u8>>) {
    let key = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(key.as_ref()).unwrap();
    (
        hex::encode(pair.sign(text.as_bytes())),
        vec![pair.public_key().as_ref().to_vec()],
    )
}

fn read(text: &str, floors: &[Stamp]) -> Result<Catalog, Error> {
    let (sig, keys) = sign(text);
    Catalog::read(text.as_bytes(), &sig, floors, &keys, date!(2026 - 12 - 26))
}

#[test]
fn kept_signature_must_end_within_the_limit() {
    let line = "a".repeat(MAX_SIGNATURE_BYTES);
    let at_limit = format!("{line}\nindex");
    assert_eq!(
        split_kept(at_limit.as_bytes()).unwrap(),
        (b"index".as_slice(), line.as_str())
    );
    let over = format!("{line}a\nindex");
    assert_eq!(split_kept(over.as_bytes()).unwrap_err(), Error::Format);
}

#[test]
fn signed_input_expiry_and_artifacts() {
    let text = document(&row("mcp", 1, ""));
    let (sig, keys) = sign(&text);
    assert_eq!(
        Catalog::verify(text.as_bytes(), &sig, &[]).unwrap_err(),
        Error::Signature
    );
    assert_eq!(
        Catalog::read(b"changed", &sig, &[], &keys, date!(2026 - 12 - 26)).unwrap_err(),
        Error::Signature
    );
    assert_eq!(
        read(&text.replace("9999-12-31", "2026-12-25"), &[]).unwrap_err(),
        Error::Expired
    );
    assert!(read(&text.replace("9999-12-31", "2026-12-26"), &[]).is_ok());
    let index = read(&text, &[]).unwrap();
    let file = index
        .releases()
        .next()
        .unwrap()
        .installer("windows-x86_64")
        .unwrap();
    file.check(b"test").unwrap();
    assert!(file.check(b"edit").is_err());
    assert!(file.check(b"x").is_err());
}

#[test]
fn runtime_pin_is_exact_and_never_relaxes_the_installed_floor() {
    let rows = [
        row("runtime", 2, ""),
        row("runtime", 10, ""),
        row("runtime", 11, "").replace("commit=", "withdrawn=true\ncommit="),
    ]
    .concat();
    let catalog = read(&document(&rows), &[]).unwrap();
    let select = |pin, old| catalog.runtime("windows-x86_64", pin, old);
    assert_eq!(select(None, None).unwrap().version, "26.1226.10");
    assert_eq!(
        select(Some("26.1226.2"), None).unwrap().version,
        "26.1226.2"
    );
    for (pin, old) in [
        (Some("26.1226.11"), None),
        (Some("26.1226.9"), None),
        (Some("26.1226.2"), Some("26.1226.10")),
        (None, Some("26.1226.12")),
    ] {
        assert_eq!(select(pin, old).unwrap_err(), Error::Incompatible);
    }
}

#[test]
fn newest_compatible_whole_set_checks_every_pair() {
    use Product::*;
    let rows = [
        row("runtime", 2, "profile=1"),
        row("runtime", 10, "profile=2"),
        row("runtime", 11, "profile=3"),
        row("timbre", 9, "profile=2, paint=1"),
        row("mcp", 5, "paint=2"),
        row("mcp", 3, "paint=1"),
    ]
    .concat();
    let index = read(&document(&rows), &[]).unwrap();
    let priority = [Runtime, Mcp, Timbre];
    let set = index
        .select(&priority, "windows-x86_64", &Contracts::new())
        .unwrap();
    assert_eq!(
        set.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(),
        ["26.1226.10", "26.1226.3", "26.1226.9"]
    );
    assert!(
        index
            .select(&priority, "windows-x86_64", &[("profile".into(), 1)].into())
            .is_err()
    );
    assert!(
        index
            .select(&priority, "linux-x86_64", &Contracts::new())
            .is_err()
    );
    assert!(read(&document(&rows.repeat(2)), &[]).is_err());
}

#[test]
fn update_search_preserves_local_builds_and_backtracks_before_downgrading() {
    use Product::*;
    let rows = [
        row("runtime", 12, "link=1"),
        row("runtime", 11, "link=2"),
        row("mcp", 9, "link=1"),
        row("mcp", 10, "link=2"),
        row("timbre", 42, "profile=1"),
    ]
    .concat();
    let catalog = read(&document(&rows), &[]).unwrap();
    let select = |installed: &BTreeMap<Product, Installed>| {
        catalog.select_update(
            &[Runtime, Timbre, Mcp],
            "windows-x86_64",
            &Contracts::new(),
            installed,
        )
    };
    let mut installed = BTreeMap::from([
        (
            Mcp,
            Installed::Release {
                version: "26.1226.10".into(),
            },
        ),
        (
            Timbre,
            Installed::Development {
                contracts: [("profile".into(), 2)].into(),
            },
        ),
    ]);
    let set = select(&installed).unwrap();
    assert_eq!(
        set.iter()
            .map(|r| (r.product, r.version.as_str()))
            .collect::<Vec<_>>(),
        [(Runtime, "26.1226.11"), (Mcp, "26.1226.10")]
    );
    installed.insert(
        Runtime,
        Installed::Release {
            version: "26.1226.12".into(),
        },
    );
    assert_eq!(select(&installed).unwrap_err(), Error::Incompatible);
    installed.insert(
        Runtime,
        Installed::Development {
            contracts: [("link".into(), 1)].into(),
        },
    );
    assert_eq!(select(&installed).unwrap_err(), Error::Incompatible);
    installed.insert(
        Mcp,
        Installed::Development {
            contracts: [("link".into(), 1)].into(),
        },
    );
    assert!(select(&installed).unwrap().is_empty());
    installed.insert(
        Mcp,
        Installed::Development {
            contracts: [("profile".into(), 3)].into(),
        },
    );
    assert_eq!(select(&installed).unwrap_err(), Error::Incompatible);
}

#[test]
fn refusal_advances_floor_and_neither_store_can_go_back() {
    let text = document(&row("runtime", 1, "")).replace("commit=", "withdrawn=true\ncommit=");
    let refused = read(&text, &[]).unwrap();
    assert!(
        refused
            .select(&[Product::Runtime], "windows-x86_64", &Contracts::new())
            .is_err()
    );
    let high = refused.stamp().clone();
    let older = text.replace("sequence=8", "sequence=7");
    let low = read(&older, &[]).unwrap().stamp().clone();
    for stores in [[low.clone(), high.clone()], [high.clone(), low.clone()]] {
        assert_eq!(read(&older, &stores).unwrap_err(), Error::Replay);
        assert!(read(&text, &stores).is_ok());
        assert_eq!(
            read(&text.replace("true", "false"), &stores).unwrap_err(),
            Error::Replay
        );
    }
    let conflict = Stamp {
        sequence: 8,
        digest: low.digest,
    };
    assert_eq!(
        Stamp::reconcile([&high, &conflict]).unwrap_err(),
        Error::Replay
    );
}

#[test]
fn cached_text_round_trips_verbatim_and_cannot_reset_an_expired_floor() {
    let text = document(&row("mcp", 1, ""))
        .replace("9999-12-31", "2026-12-26")
        .replace('\n', "\r\n");
    let (sig, keys) = sign(&text);
    let index = Catalog::read(
        text.as_bytes(),
        &sig.to_uppercase(),
        &[],
        &keys,
        date!(2026 - 12 - 26),
    )
    .unwrap();
    let (bytes, signature) = split_kept(index.kept()).unwrap();
    assert_eq!(bytes, text.as_bytes());
    assert_eq!(signature, sig);
    assert_eq!(
        Catalog::read(bytes, signature, &[], &keys, Date::MIN)
            .unwrap()
            .stamp(),
        index.stamp()
    );
    assert_eq!(
        Catalog::read(bytes, signature, &[], &keys, date!(2026 - 12 - 27)).unwrap_err(),
        Error::Expired
    );
    assert_eq!(
        Catalog::kept_stamp(index.kept()).unwrap_err(),
        Error::Signature
    );
    assert_eq!(Catalog::reopen(b"torn", &[]).unwrap_err(), Error::Format);
    let mut broken = index.kept().to_vec();
    broken.pop();
    let (bytes, signature) = split_kept(&broken).unwrap();
    assert_eq!(
        Catalog::read(bytes, signature, &[], &keys, Date::MIN).unwrap_err(),
        Error::Signature
    );
}

#[test]
fn signed_writer_requires_one_live_role_for_exact_windows_bytes() {
    let claim = |product: &str, bin: &str, role: &str| {
        row(product, 1, "game=2")
            .replace("fixture", &"a".repeat(40))
            .replace(
                "name=\"file\"",
                &format!("name=\"{bin}\"\ncustody=\"v1/{role}\""),
            )
    };
    let accepts = |rows: &str, name: &str| {
        let catalog = read(&document(rows), &[]).unwrap();
        catalog
            .windows_writer(name, 4, &hash(b"test"), &Contracts::new())
            .is_ok()
    };
    for (product, name, role) in [
        ("runtime", "overtone.exe", "cli"),
        ("runtime", "overtone-elevated.exe", "elevated"),
        ("mcp", "overtone-mcp.exe", "overtone-mcp"),
    ] {
        let text = claim(product, name, role);
        assert!(accepts(&text, name));
        let machine = "machine=\"windows-x86_64\"";
        assert!(accepts(&text.replace(machine, ""), name));
        for bad in [
            text.replace(&format!("custody=\"v1/{role}\""), ""),
            text.replace("v1/", "v2/"),
            text.replace(machine, "machine=\"linux-x86_64\""),
            text.replace(&"a".repeat(40), "short"),
            text.replace("size=4", "size=3"),
            text.replace(&hash(b"test"), &hash(b"nope")),
            text.replace("published=", "withdrawn=true\npublished="),
            format!("{text}{}", text.replace("26.1226.1", "26.1226.2")),
        ] {
            assert!(!accepts(&bad, name), "{bad}");
        }
    }
    assert!(!accepts(
        &claim("runtime", "overtone-handoff.exe", "handoff"),
        "overtone-handoff.exe"
    ));
    assert!(!accepts(
        &claim("runtime", "overtone.exe", "handoff"),
        "overtone.exe"
    ));
    assert!(!accepts(
        &claim("mcp", "overtone.exe", "cli"),
        "overtone.exe"
    ));
    assert!(!accepts(
        &claim("timbre", "setup.exe", "timbre"),
        "timbre.exe"
    ));
    assert!(!accepts(
        &claim("timbre", "timbre.exe", "timbre"),
        "timbre.exe"
    ));
}

#[test]
fn installed_image_never_counts_as_a_second_installer() {
    let setup = row("timbre", 1, "profile=1")
        .replace("fixture", &"a".repeat(40))
        .replace("name=\"file\"", "name=\"setup.exe\"");
    let image = format!(
        r#"
[[release.file]]
name="timbre.exe"
installed_for="windows-x86_64"
custody="v1/timbre"
url="https://example.invalid/timbre.exe"
size=3
sha256="{}"
"#,
        hash(b"app")
    );
    let rows = format!("{setup}{image}");
    let catalog = read(&document(&rows), &[]).unwrap();
    let (release, claim) = catalog
        .windows_writer("timbre.exe", 3, &hash(b"app"), &Contracts::new())
        .unwrap();
    assert_eq!(claim.machine, None);
    let installer = release.installer("windows-x86_64").unwrap();
    assert_eq!(installer.name, "setup.exe");
    installer.check(b"test").unwrap();
    let (owner, found) = catalog.windows_setup(4, &hash(b"test")).unwrap();
    assert_eq!((&owner.version, found), (&release.version, installer));
    assert!(catalog.windows_setup(3, &hash(b"app")).is_err());
    assert!(claim.check(b"test").is_err());
    assert!(
        catalog
            .windows_writer("timbre.exe", 4, &hash(b"test"), &Contracts::new())
            .is_err()
    );
    assert!(
        catalog
            .windows_writer(
                "timbre.exe",
                3,
                &hash(b"app"),
                &[("profile".into(), 2)].into()
            )
            .is_err()
    );
    for bad in [
        setup,
        rows.replace("installed_for=\"windows-x86_64\"", ""),
        rows.replace("installed_for=", "machine="),
        rows.replace("installed_for=\"windows", "installed_for=\"linux"),
        rows.replace("machine=\"windows", "machine=\"linux"),
        rows.replace("v1/timbre", "v1/cli"),
        rows.replace(&hash(b"test"), &hash(b"app")),
        rows.replace("published=", "withdrawn=true\npublished="),
        format!("{rows}{}", rows.replace("26.1226.1", "26.1226.2")),
    ] {
        let c = read(&document(&bad), &[]).unwrap();
        assert!(
            c.windows_writer("timbre.exe", 3, &hash(b"app"), &Contracts::new())
                .is_err()
        );
        assert!(c.windows_setup(4, &hash(b"test")).is_err());
    }
}

#[test]
fn history_keeps_publication_order_and_an_expired_catalog_selects_nothing() {
    let rows = [
        row("mcp", 2, ""),
        row("mcp", 10, "").replace("commit=", "withdrawn=true\ncommit="),
        row("mcp", 3, ""),
        row("mcp", 1, ""),
    ]
    .concat();
    let text = document(&rows).replace("9999-12-31", "2026-12-12");
    let (sig, keys) = sign(&text);
    let versions = |rows: Vec<&Release>| {
        rows.into_iter()
            .map(|r| r.version.trim_start_matches("26.1226.").to_owned())
            .collect::<Vec<_>>()
    };
    let past = Catalog::read(text.as_bytes(), &sig, &[], &keys, Date::MIN).unwrap();
    assert_eq!(
        versions(past.published().iter().collect()),
        ["2", "10", "3", "1"]
    );
    assert_eq!(versions(past.releases().collect()), ["3", "2", "1"]);
    assert_eq!(past.expires(), "2026-12-12");
    let select = past.select(&[Product::Mcp], "windows-x86_64", &Contracts::new());
    assert_eq!(select.unwrap_err(), Error::Expired);
    let mut newer = past.stamp().clone();
    newer.sequence += 1;
    assert_eq!(
        Catalog::read(text.as_bytes(), &sig, &[newer], &keys, Date::MIN).unwrap_err(),
        Error::Replay
    );
}
