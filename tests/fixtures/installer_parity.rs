//! Optional signed-reader comparison, compiled only by installer-parity.ps1.
use overtone_release::{Index, Product as Overtone};
use ring::signature::{Ed25519KeyPair, KeyPair};
use stagehand_index::{Catalog, Contracts, Product};
use std::fs;

const WINDOWS: &str = "windows-x86_64";

fn readers(text: &str) -> (Catalog, Index) {
    let signer = Ed25519KeyPair::from_seed_unchecked(&[12; 32]).unwrap();
    let bytes = text.as_bytes();
    let sig = hex::encode(signer.sign(bytes).as_ref());
    let key: [u8; 32] = signer.public_key().as_ref().try_into().unwrap();
    (
        stagehand_index::fixture(bytes, &sig, &[], &key).unwrap(),
        Index::read_signed(bytes, sig.as_bytes(), &[key]).unwrap(),
    )
}

fn compare(stage: &Catalog, overtone: &Index) -> Option<String> {
    let row = stage
        .releases()
        .find(|r| r.product == Product::Timbre)
        .unwrap();
    let peer = overtone
        .releases
        .iter()
        .find(|other| other.product == Overtone::Timbre && other.version.to_string() == row.version)
        .unwrap();
    let ours = row.installer(WINDOWS);
    let theirs = peer.installer(WINDOWS);
    assert_eq!(
        ours.map(|f| (&f.name, &f.url, f.size, &f.sha256)),
        theirs.map(|f| (&f.name, &f.url, f.size, &f.sha256))
    );
    ours.map(|f| f.name.clone())
}

#[test]
fn one_setup_and_one_installed_image() {
    let app = b"app";
    let setup = b"setup";
    let hash = overtone_release::sha256(app);
    let text = format!(
        r#"format = 1
sequence = 69
expires = "9999-12-31"

[[release]]
product = "timbre"
version = "26.1226.1"
commit = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
published = "2026-12-26"
contracts = {{ profile = 1 }}

[[release.file]]
name = "Fixture Setup.exe"
machine = "windows-x86_64"
url = "https://example.invalid/setup"
size = 5
sha256 = "{}"

[[release.file]]
name = "timbre.exe"
installed_for = "windows-x86_64"
custody = "v1/timbre"
url = "https://example.invalid/app"
size = 3
sha256 = "{hash}"
"#,
        overtone_release::sha256(setup)
    );
    let (catalog, index) = readers(&text);
    assert_eq!(
        compare(&catalog, &index).as_deref(),
        Some("Fixture Setup.exe")
    );
    let (release, image) = catalog
        .windows_writer("timbre.exe", 3, &hash, &Contracts::new())
        .unwrap();
    let (other, role) = index.writer("timbre.exe", app, "2026-12-27", 69).unwrap();
    assert_eq!(image.custody.as_deref(), Some(role));
    assert_eq!(release.version, other.version.to_string());
    assert_eq!(image.installed_for.as_deref(), Some(WINDOWS));
    assert!(
        index
            .writer("timbre.exe", setup, "2026-12-27", 69)
            .is_none()
    );
    assert!(
        catalog
            .windows_writer(
                "timbre.exe",
                5,
                &overtone_release::sha256(setup),
                &Contracts::new()
            )
            .is_err()
    );
    let (duplicate, peer) = readers(&text.replace("installed_for =", "machine ="));
    assert_eq!(compare(&duplicate, &peer), None);
    assert!(
        duplicate
            .windows_writer("timbre.exe", 3, &hash, &Contracts::new())
            .is_err()
    );

    // Old serializers drop the new field. Re-signing such a rewrite must
    // never turn a platform-less writer into accepted Stagehand evidence.
    let rewrite = index.text();
    let (next, rewritten) = readers(&rewrite);
    assert_eq!(
        compare(&next, &rewritten).as_deref(),
        Some("Fixture Setup.exe")
    );
    let kept = rewrite.contains("installed_for");
    eprintln!("Overtone preserved installed_for on rewrite: {kept}");
    assert_eq!(
        next.windows_writer("timbre.exe", 3, &hash, &Contracts::new())
            .is_ok(),
        kept
    );
}

#[test]
fn original_setup_only_index_has_no_installed_claim() {
    let import = std::path::PathBuf::from(std::env::var_os("PARITY_IMPORT").unwrap());
    let bytes = fs::read(import.join("index.toml")).unwrap();
    let sig = fs::read_to_string(import.join("index.toml.sig")).unwrap();
    let catalog = Catalog::verify(&bytes, &sig, &[]).unwrap();
    let index = overtone_release::read(&bytes, sig.as_bytes()).unwrap();
    assert_eq!(catalog.stamp().sequence, 68);
    assert_eq!(index.sequence, 68);
    let name = compare(&catalog, &index).unwrap();
    assert_ne!(name, "timbre.exe");
    let row = catalog
        .releases()
        .find(|r| r.product == Product::Timbre)
        .unwrap();
    let file = row.installer(WINDOWS).unwrap();
    assert!(!row.files.iter().any(|f| f.name == "timbre.exe"));
    assert!(
        catalog
            .windows_writer("timbre.exe", file.size, &file.sha256, &Contracts::new())
            .is_err()
    );
}
