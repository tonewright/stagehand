use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::signature::{ED25519, UnparsedPublicKey};
use std::collections::BTreeMap;

const TARGET: &str = "x86_64-pc-windows-msvc";
const DOMAIN: &[u8] = b"overtone.writer.dev.v1\0";
const PROFILES: [&str; 4] = ["dev", "fast", "measure", "release"];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Enrollment {
    pub home: PathBuf,
    pub checkout: PathBuf,
    builder: String,
    spki: String,
    profiles: BTreeSet<String>,
    bins: BTreeMap<String, Vec<String>>,
    rustc: String,
    pub(super) allow_dirty: bool,
    /// Physical builder home and checkout, bound at initial enrollment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) identity: Option<[[u64; 2]; 2]>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    sig: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    v: u32,
    custody: u32,
    bin: String,
    pkg: String,
    role: String,
    profile: String,
    kind: String,
    target: String,
    revision: String,
    dirty: bool,
    tree: String,
    checkout: String,
    builder: String,
    lock: String,
    rustc: String,
    features: Vec<String>,
    path: String,
    size: u64,
    pub(super) sha256: String,
    generation: String,
}

fn spec(bin: &str) -> Option<(&str, &str, &str)> {
    Some(match bin {
        "overtone" => ("overtone-launch", "cli", "bin"),
        "overtone-handoff" => (bin, "handoff", "bin"),
        "overtone-elevated" => (bin, "elevated", "bin"),
        "overtone-sound" => (bin, "sound", "bin"),
        "spike_d3d12" => ("overtone-launch", "spike", "example"),
        "timbre" => (bin, "timbre", "bin"),
        "timbre-mcp" | "overtone-mcp" => (bin, bin, "bin"),
        _ => return None,
    })
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(text).ok()?;
    (STANDARD.encode(&bytes) == text).then_some(bytes)
}

fn hex_lower(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// Node realpathSync.native uses the DOS spelling. Refuse aliases, links,
// relative paths, device paths and non-local enrollment roots.
fn canonical(path: &Path) -> bool {
    path.is_absolute()
        && path.canonicalize().ok().and_then(|p| {
            let local = p.to_str()?.strip_prefix(r"\\?\")?;
            Some(local.as_bytes().get(1) == Some(&b':') && Some(local) == path.to_str())
        }) == Some(true)
}

impl Enrollment {
    pub(super) fn roots(&self) -> io::Result<[[u64; 2]; 2]> {
        Ok([
            crate::identity(&self.home)?,
            crate::identity(&self.checkout)?,
        ])
    }

    pub(super) fn key(&self) -> Option<Vec<u8>> {
        let der = decode(&self.spki)?;
        // Ed25519 SubjectPublicKeyInfo, absent parameters, 32-byte BIT STRING.
        if der.len() != 44
            || !der.starts_with(&[48, 42, 48, 5, 6, 3, 43, 101, 112, 3, 33, 0])
            || !canonical(&self.home)
            || !canonical(&self.checkout)
            || !self.home.is_dir()
            || !self.checkout.is_dir()
            || self
                .identity
                .is_some_and(|ids| self.roots().ok() != Some(ids))
            || self.home.starts_with(&self.checkout)
            || self.checkout.starts_with(&self.home)
            || !hex_lower(&self.builder, 64)
            || self.profiles.is_empty()
            || !self.profiles.iter().all(|s| PROFILES.contains(&s.as_str()))
            || self.bins.is_empty()
            || !self.bins.keys().all(|s| spec(s).is_some())
            || !self
                .rustc
                .lines()
                .any(|s| s == "host: x86_64-pc-windows-msvc")
        {
            return None;
        }
        Some(der)
    }

    pub(super) fn discover(
        &self,
        dirs: &mut BTreeSet<PathBuf>,
        paths: &mut BTreeSet<PathBuf>,
    ) -> Result<()> {
        // Include all published profiles. An orphaned receipt must make
        // its corresponding binary required, even if its directory vanished.
        for root in ["bin", "current"] {
            let base = self.home.join(root);
            if !directory(&base, false)? {
                continue;
            }
            for entry in base.read_dir()? {
                let profile = entry?.path();
                let p = profile
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or(Error::Writers)?;
                if !PROFILES.contains(&p) || !directory(&profile, true)? {
                    return Err(Error::Writers);
                }
                if root == "bin" {
                    dirs.insert(profile);
                } else {
                    for row in profile.read_dir()? {
                        let path = row?.path();
                        let bin = path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .and_then(|s| s.strip_suffix(".json"))
                            .ok_or(Error::Writers)?;
                        if spec(bin).is_none() {
                            return Err(Error::Writers);
                        }
                        paths.insert(self.home.join("bin").join(p).join(format!("{bin}.exe")));
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn verify(
        &self,
        path: &Path,
        size: u64,
        digest: &str,
        pins: &mut Vec<File>,
    ) -> Option<Proof> {
        let bin = path.file_name()?.to_str()?.strip_suffix(".exe")?;
        let (pkg, role, kind) = spec(bin)?;
        let profile = path.parent()?.file_name()?.to_str()?;
        let features = self.bins.get(bin)?;
        if !self.profiles.contains(profile)
            || !canonical(path)
            || path.as_os_str()
                != self
                    .home
                    .join("bin")
                    .join(profile)
                    .join(format!("{bin}.exe"))
                    .as_os_str()
        {
            return None;
        }
        let current = self
            .home
            .join("current")
            .join(profile)
            .join(format!("{bin}.json"));
        if !canonical(&current) {
            return None;
        }
        let (file, bytes) = limited(&current, 65536).ok()?;
        let envelope: Envelope = serde_json::from_slice(&bytes).ok()?;
        if serde_json::to_vec(&envelope).ok()? != bytes {
            return None;
        }
        let raw = decode(&envelope.payload)?;
        let signature = decode(&envelope.sig)?;
        let key = self.key()?;
        UnparsedPublicKey::new(&ED25519, &key[12..])
            .verify(&[DOMAIN, &raw].concat(), &signature)
            .ok()?;
        // Deserialize the authenticated bytes directly. A JSON map would lose duplicate keys.
        let p: Publication = serde_json::from_slice(&raw).ok()?;
        if p.v != 1
            || p.custody != 1
            || p.bin != bin
            || p.pkg != pkg
            || p.role != role
            || p.kind != kind
            || p.target != TARGET
            || p.profile != profile
            || p.rustc != self.rustc
            || &p.features != features
            || p.builder != self.builder
            || p.checkout != self.checkout.to_str()?
            || p.path != path.to_str()?
            || p.size != size
            || size == 0
            || p.sha256 != digest
            || p.dirty && !self.allow_dirty
            || !hex_lower(&p.revision, 40)
            || ![&p.tree, &p.lock, &p.generation]
                .iter()
                .all(|s| hex_lower(s, 64))
        {
            return None;
        }
        pins.push(file);
        Some(Proof::Dev {
            publication: Box::new(p),
            receipt: sha(&bytes),
            signer: sha(&key),
        })
    }
}
