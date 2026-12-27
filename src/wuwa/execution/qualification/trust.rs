use super::*;
use dev::Enrollment;
use stagehand_index::{Catalog, Contracts, Stamp};
use std::process::Command;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Releases {
    kept: PathBuf,
    floors: Vec<Stamp>,
    contracts: Contracts,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    revision: u64,
    developers: Vec<Enrollment>,
    release: Option<Releases>,
}

pub(super) struct Trust {
    pub revision: u64,
    pub digest: String,
    pub developers: Vec<Enrollment>,
    catalog: Option<Catalog>,
    contracts: Contracts,
}

// A product-owned, protected file, never taken from the request or the
// builder's own policy.json. A missing enrollment grants no capabilities.
impl Trust {
    pub fn load(local: &Path) -> Result<Self> {
        let path = local.join("Stagehand").join("writers.json");
        let bytes = match limited(&path, 1024 * 1024) {
            Ok((_, bytes)) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    revision: 0,
                    digest: String::new(),
                    developers: vec![],
                    catalog: None,
                    contracts: Contracts::new(),
                });
            }
            Err(e) => return Err(e.into()),
        };
        Self::parse(&bytes)
    }

    pub(super) fn initial(bytes: &[u8]) -> Result<Vec<u8>> {
        let mut policy: Policy = serde_json::from_slice(bytes)?;
        let [dev] = policy.developers.as_mut_slice() else {
            return Err(Error::Writers);
        };
        if policy.revision != 1 || dev.allow_dirty || dev.key().is_none() {
            return Err(Error::Writers);
        }
        dev.identity = Some(dev.roots()?);
        Ok(serde_json::to_vec_pretty(&policy)?)
    }

    pub(super) fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 1024 * 1024 {
            return Err(Error::Writers);
        }
        let mut policy: Policy = serde_json::from_slice(bytes)?;
        if policy.revision == 0 {
            return Err(Error::Writers);
        }
        policy.developers.sort_by(|a, b| a.home.cmp(&b.home));
        let mut keys = BTreeSet::new();
        let mut roots = Vec::new();
        for dev in &policy.developers {
            if !keys.insert(dev.key().ok_or(Error::Writers)?) {
                return Err(Error::Writers);
            }
            for path in [&dev.home, &dev.checkout] {
                if roots
                    .iter()
                    .any(|other: &&PathBuf| path.starts_with(other) || other.starts_with(path))
                {
                    return Err(Error::Writers);
                }
                roots.push(path);
            }
        }
        let mut catalog = None;
        let mut contracts = Contracts::new();
        if let Some(releases) = policy.release {
            if !releases.kept.is_absolute() {
                return Err(Error::Writers);
            }
            let (_, kept) = limited(&releases.kept, 16 * 1024 * 1024 + 514)?;
            let index = Catalog::reopen(&kept, &releases.floors).map_err(|_| Error::Writers)?;
            // Qualification cannot advance a durable floor. Only use an
            // already accepted index, authenticated again on every scan.
            if !releases.floors.contains(index.stamp()) || index.stamp().sequence == 0 {
                return Err(Error::Writers);
            }
            contracts = releases.contracts;
            catalog = Some(index);
        }
        Ok(Self {
            revision: policy.revision,
            digest: sha(bytes),
            developers: policy.developers,
            catalog,
            contracts,
        })
    }

    pub fn qualify(
        &mut self,
        path: &Path,
        size: u64,
        digest: &str,
        pins: &mut Vec<File>,
    ) -> Option<Proof> {
        if let Some(dev) = self.developers.iter().find(|d| path.starts_with(&d.home)) {
            // Never fall back to release trust for a broken publication.
            return dev.verify(path, size, digest, pins);
        }
        release(
            self.catalog.as_ref()?,
            &mut self.contracts,
            path,
            size,
            digest,
            authenticode,
        )
    }
}

fn release(
    catalog: &Catalog,
    contracts: &mut Contracts,
    path: &Path,
    size: u64,
    digest: &str,
    platform: impl FnOnce(&Path) -> bool,
) -> Option<Proof> {
    let (row, file) = catalog
        .windows_writer(path.file_name()?.to_str()?, size, digest, contracts)
        .ok()?;
    if !platform(path) {
        return None;
    }
    contracts.extend(row.contracts.clone());
    Some(Proof::Release {
        index: catalog.stamp().clone(),
        product: row.product,
        version: row.version.clone(),
        commit: row.commit.clone(),
        contracts: row.contracts.clone(),
        file: Box::new(file.clone()),
    })
}

// Check the pinned image by literal path. Never interpolate a candidate
// into script text, run its code or search PATH for the verifier.
fn authenticode(path: &Path) -> bool {
    let Some(root) = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|r| r.is_absolute())
    else {
        return false;
    };
    let ps = root.join("System32/WindowsPowerShell/v1.0");
    Command::new(ps.join("powershell.exe")).current_dir(&ps)
        .env("PSModulePath",ps.join("Modules"))
        .env("STAGEHAND_IMAGE",path)
        .args(["-NonInteractive","-NoProfile","-Command",
            "$ErrorActionPreference='Stop'; $s=Microsoft.PowerShell.Security\\Get-AuthenticodeSignature -LiteralPath $env:STAGEHAND_IMAGE; if ($s.Status -eq 'Valid' -and $null -ne $s.SignerCertificate) {exit 0}; exit 1"])
        .output().is_ok_and(|out|out.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    #[test]
    fn release_requires_platform_trust_and_compatible_contracts() {
        let digest = sha(b"fake");
        let index = format!(
            r#"format=1
sequence=7
expires="9999-12-31"
[[release]]
product="runtime"
version="1.0.0"
published="2026-01-01"
contracts={{ game=2 }}
commit="{}"
[[release.file]]
name="overtone.exe"
url="unused"
custody="v1/cli"
size=4
sha256="{digest}"
"#,
            "a".repeat(40)
        );
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let raw = index.as_bytes();
        let catalog = stagehand_index::fixture(
            raw,
            &hex::encode(key.sign(raw)),
            &[],
            key.public_key().as_ref(),
        )
        .unwrap();
        let path = Path::new("overtone.exe");
        let mut contracts = Contracts::new();
        assert!(release(&catalog, &mut contracts, path, 4, &digest, |_| false).is_none());
        assert!(contracts.is_empty());
        assert!(
            matches!(release(&catalog,&mut contracts,path,4,&digest,|_|true),Some(Proof::Release{index,..}) if index.sequence==7)
        );
        assert_eq!(contracts["game"], 2);
        contracts.insert("game".into(), 3);
        assert!(release(&catalog, &mut contracts, path, 4, &digest, |_| true).is_none());
    }
}
