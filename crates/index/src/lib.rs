//! The signed format-1 release catalog. No product, storage or transport dependencies.
use ring::{digest, signature};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use time::{Date, OffsetDateTime, macros::format_description};

pub const MAX_INDEX_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_SIGNATURE_BYTES: usize = 512;
/// The kept catalog starts with the detached signature and a newline.
pub const MAX_KEPT_BYTES: usize = MAX_SIGNATURE_BYTES + 1 + MAX_INDEX_BYTES;

/// The Ed25519 public keys an index is believed by, in hex: the one in use, then
/// the offline spare. This is their only home. A new key ships here, in a released
/// client, before anything is signed with it.
pub const KEYS: [&str; 2] = [
    "a86b5d6075466797f555a237d88d82d699301519b27f589ec3636e32728a7774",
    "2f59419be6d6b483bd9c3bd2cb458d6a73048dad4fee39894b5772825a2e24f1",
];

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("invalid index signature")]
    Signature,
    #[error("malformed or unsupported release index")]
    Format,
    #[error("expired release index")]
    Expired,
    #[error("older index or conflicting digests at the same sequence")]
    Replay,
    #[error("no compatible release set")]
    Incompatible,
    #[error("artifact size or digest mismatch")]
    Artifact,
}

pub type Contracts = BTreeMap<String, u32>;
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Product {
    Runtime,
    Mcp,
    Timbre,
}

impl Product {
    /// Every product, in the order a publication lists them.
    pub const ALL: [Self; 3] = [Self::Runtime, Self::Mcp, Self::Timbre];

    /// The name the catalog spells.
    pub fn name(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Mcp => "mcp",
            Self::Timbre => "timbre",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|product| product.name() == name)
    }
}

/// Trusted observations for the products requested in an update. A missing
/// entry means fresh setup. A development build stays in place.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Installed {
    Release { version: String },
    Development { contracts: Contracts },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Artifact {
    pub name: String,
    pub machine: Option<String>,
    /// Signed platform of the image inside a setup. Never an installer key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_for: Option<String>,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custody: Option<String>,
}

impl Artifact {
    /// Whether a file of `size` bytes with this SHA-256 is the signed one.
    pub fn is(&self, size: u64, sha256: &str) -> bool {
        self.size == size && self.sha256.eq_ignore_ascii_case(sha256)
    }

    pub fn check(&self, bytes: &[u8]) -> Result<(), Error> {
        if !self.is(bytes.len() as u64, &hash(bytes)) {
            return Err(Error::Artifact);
        }
        Ok(())
    }
}

fn hash(bytes: &[u8]) -> String {
    hex::encode(digest::digest(&digest::SHA256, bytes))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Release {
    pub product: Product,
    pub version: String,
    pub commit: String,
    pub published: String,
    #[serde(default)]
    pub withdrawn: bool,
    #[serde(default)]
    pub contracts: Contracts,
    #[serde(default, rename = "file")]
    pub files: Vec<Artifact>,
}

impl Release {
    fn eligible(&self, machine: &str, minimum: [u32; 3]) -> bool {
        !machine.is_empty()
            && version(&self.version).is_ok_and(|v| v >= minimum)
            && match self.product {
                Product::Runtime => self
                    .files
                    .iter()
                    .any(|f| f.machine.as_deref().is_none_or(|m| m == machine)),
                _ => self.installer(machine).is_some(),
            }
    }

    pub fn agrees(&self, other: &Contracts) -> bool {
        self.contracts
            .iter()
            .all(|(name, n)| other.get(name).is_none_or(|m| m == n))
    }

    /// The file of this release with this name.
    pub fn file(&self, name: &str) -> Option<&Artifact> {
        self.files.iter().find(|file| file.name == name)
    }

    /// The current installer rule applies to Timbre and MCP only.
    pub fn installer(&self, machine: &str) -> Option<&Artifact> {
        if self.product == Product::Runtime {
            return None;
        }
        let mut files = self
            .files
            .iter()
            .filter(|a| a.machine.as_deref() == Some(machine));
        let one = files.next()?;
        files.next().is_none().then_some(one)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Stamp {
    pub sequence: u64,
    pub digest: String,
}

impl Stamp {
    /// Compare trusted store observations, including a refusal that advanced a store.
    pub fn reconcile<'a>(
        stores: impl IntoIterator<Item = &'a Stamp>,
    ) -> Result<Option<&'a Stamp>, Error> {
        let mut seen = BTreeMap::new();
        for stamp in stores {
            if stamp.digest.len() != 64
                || !stamp.digest.bytes().all(|b| b.is_ascii_hexdigit())
                || seen
                    .insert(stamp.sequence, stamp)
                    .is_some_and(|s| s != stamp)
            {
                return Err(Error::Replay);
            }
        }
        Ok(seen.last_key_value().map(|(_, s)| *s))
    }
}

#[derive(Deserialize)]
struct Document {
    format: u32,
    sequence: u64,
    expires: String,
    #[serde(default)]
    release: Vec<Release>,
}

#[derive(Debug)]
pub struct Catalog {
    stamp: Stamp,
    expires: Date,
    // As published. `newest` lists places in it, highest version first.
    rows: Vec<Release>,
    newest: Vec<usize>,
    kept: Vec<u8>,
}

fn version(text: &str) -> Result<[u32; 3], Error> {
    let mut parts = text.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        *n = parts
            .next()
            .ok_or(Error::Format)?
            .parse()
            .map_err(|_| Error::Format)?;
    }
    if parts.next().is_some() {
        return Err(Error::Format);
    }
    Ok(numbers)
}

impl Catalog {
    /// Signature line and exact signed bytes, compatible with overtone-release's kept.toml.
    /// Save this atomically under the updater lock before requesting a product set.
    pub fn kept(&self) -> &[u8] {
        &self.kept
    }

    /// The exact index and its detached signature for an independent verifier.
    pub fn signed(&self) -> (&[u8], &str) {
        split_kept(&self.kept).expect("catalogs retain the verified signature and index")
    }

    /// Recover the authenticated floor even when the last index has expired.
    /// This does not authorize selecting from an expired catalog.
    pub fn kept_stamp(kept: &[u8]) -> Result<Stamp, Error> {
        let (bytes, sig) = split_kept(kept)?;
        Self::history(bytes, sig, &[]).map(|catalog| catalog.stamp)
    }

    /// Authenticate a catalog to read what it published, even past its expiry.
    /// Selection and writer checks still refuse it once it has expired.
    pub fn history(bytes: &[u8], signature_hex: &str, floors: &[Stamp]) -> Result<Self, Error> {
        let keys = KEYS.map(|key| hex::decode(key).expect("public key"));
        Self::read(bytes, signature_hex, floors, &keys, Date::MIN)
    }

    /// Offline restart. Recheck the signature, freshness and all external floor observations.
    pub fn reopen(kept: &[u8], floors: &[Stamp]) -> Result<Self, Error> {
        let (bytes, sig) = split_kept(kept)?;
        Self::verify(bytes, sig, floors)
    }

    /// Authenticate and check freshness before advancing the local floor. Persist the
    /// stamp and signed bytes under the updater lock before trying to select a release.
    pub fn verify(bytes: &[u8], signature_hex: &str, floors: &[Stamp]) -> Result<Self, Error> {
        let keys = KEYS.map(|key| hex::decode(key).expect("public key"));
        Self::read(
            bytes,
            signature_hex,
            floors,
            &keys,
            OffsetDateTime::now_utc().date(),
        )
    }

    fn read(
        bytes: &[u8],
        sig: &str,
        floors: &[Stamp],
        keys: &[Vec<u8>],
        today: Date,
    ) -> Result<Self, Error> {
        if bytes.len() > MAX_INDEX_BYTES || sig.len() > MAX_SIGNATURE_BYTES {
            return Err(Error::Format);
        }
        let sig = hex::decode(sig.trim()).map_err(|_| Error::Signature)?;
        if !keys.iter().any(|key| {
            signature::UnparsedPublicKey::new(&signature::ED25519, key)
                .verify(bytes, &sig)
                .is_ok()
        }) {
            return Err(Error::Signature);
        }
        let doc: Document = toml::from_slice(bytes).map_err(|_| Error::Format)?;
        if doc.format != 1 {
            return Err(Error::Format);
        }
        let expires = Date::parse(&doc.expires, format_description!("[year]-[month]-[day]"))
            .map_err(|_| Error::Format)?;
        if expires < today {
            return Err(Error::Expired);
        }
        let stamp = Stamp {
            sequence: doc.sequence,
            digest: hash(bytes),
        };
        if Stamp::reconcile(floors.iter().chain([&stamp]))? != Some(&stamp) {
            return Err(Error::Replay);
        }
        let mut unique = BTreeSet::new();
        let rows = doc.release;
        for row in &rows {
            if !unique.insert((row.product, version(&row.version)?)) {
                return Err(Error::Format);
            }
            let mut names = BTreeSet::new();
            for f in &row.files {
                if f.name.is_empty()
                    || f.name.contains(['/', '\\', ':'])
                    || f.size == 0
                    || !names.insert(f.name.to_ascii_lowercase())
                    || f.sha256.len() != 64
                    || !f.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err(Error::Format);
                }
            }
        }
        let mut newest: Vec<usize> = (0..rows.len()).collect();
        newest.sort_by_cached_key(|&at| {
            std::cmp::Reverse(version(&rows[at].version).expect("validated version"))
        });
        let mut kept = hex::encode(sig).into_bytes();
        kept.push(b'\n');
        kept.extend_from_slice(bytes);
        Ok(Self {
            stamp,
            expires,
            rows,
            newest,
            kept,
        })
    }

    pub fn stamp(&self) -> &Stamp {
        &self.stamp
    }

    pub fn current(&self) -> Result<(), Error> {
        if self.expires < OffsetDateTime::now_utc().date() {
            return Err(Error::Expired);
        }
        Ok(())
    }

    /// The last day the catalog is current, as `YYYY-MM-DD`.
    pub fn expires(&self) -> String {
        self.expires.to_string()
    }

    /// Releases not withdrawn, highest version first.
    pub fn releases(&self) -> impl Iterator<Item = &Release> {
        self.newest
            .iter()
            .map(|&at| &self.rows[at])
            .filter(|row| !row.withdrawn)
    }

    /// Every row in the order it was published, withdrawn ones included. For
    /// history alone. Use a selection to choose what to install.
    pub fn published(&self) -> &[Release] {
        &self.rows
    }

    /// Select a runtime alone. An exact pin never permits a downgrade or
    /// a substitution. Backline still verifies the game-specific artifacts.
    pub fn runtime(
        &self,
        machine: &str,
        pin: Option<&str>,
        installed: Option<&str>,
    ) -> Result<&Release, Error> {
        self.current()?;
        let floor = installed.map(version).transpose()?.unwrap_or_default();
        self.releases()
            .find(|row| {
                row.product == Product::Runtime
                    && pin.is_none_or(|v| row.version == v)
                    && row.eligible(machine, floor)
            })
            .ok_or(Error::Incompatible)
    }

    /// Lookup includes withdrawn and ambiguous matches so neither can silently
    /// fall through to a different release. Platform trust is checked by the host.
    pub fn windows_writer(
        &self,
        name: &str,
        size: u64,
        sha256: &str,
        pinned: &Contracts,
    ) -> Result<(&Release, &Artifact), Error> {
        self.current()?;
        let (product, role) = match name {
            "overtone.exe" => (Product::Runtime, "v1/cli"),
            "overtone-elevated.exe" => (Product::Runtime, "v1/elevated"),
            "overtone-mcp.exe" => (Product::Mcp, "v1/overtone-mcp"),
            "timbre.exe" => (Product::Timbre, "v1/timbre"),
            _ => return Err(Error::Artifact),
        };
        let mut matches = self
            .rows
            .iter()
            .flat_map(|r| r.files.iter().map(move |f| (r, f)))
            .filter(|(_, f)| f.name.eq_ignore_ascii_case(name) && f.is(size, sha256));
        let (r, f) = matches.next().ok_or(Error::Artifact)?;
        if self.stamp.sequence == 0
            || matches.next().is_some()
            || r.withdrawn
            || r.product != product
            || !r.agrees(pinned)
            || r.commit.len() != 40
            || !r.commit.bytes().all(|b| b.is_ascii_hexdigit())
            || f.name != name
            || f.custody.as_deref() != Some(role)
            || !writer_platform(r, f)
        {
            return Err(Error::Incompatible);
        }
        Ok((r, f))
    }

    /// The Timbre release whose Windows setup this is. Only one release may ship
    /// it, and that release must qualify the program its setup installs.
    pub fn windows_setup(&self, size: u64, sha256: &str) -> Result<(&Release, &Artifact), Error> {
        let mut matches = self
            .rows
            .iter()
            .filter(|r| r.product == Product::Timbre)
            .filter_map(|r| Some((r, r.installer("windows-x86_64")?)))
            .filter(|(_, f)| f.is(size, sha256));
        let (release, setup) = matches.next().ok_or(Error::Artifact)?;
        if matches.next().is_some() {
            return Err(Error::Incompatible);
        }
        let program = release.file("timbre.exe").ok_or(Error::Incompatible)?;
        self.windows_writer(
            "timbre.exe",
            program.size,
            &program.sha256,
            &Contracts::new(),
        )?;
        Ok((release, setup))
    }

    /// Ordered by caller priority, newest numeric version first. The pinned contracts
    /// describe products staying in place. Runtime payload completeness is a separate
    /// check owned by the deployment provider.
    pub fn select(
        &self,
        priority: &[Product],
        machine: &str,
        pinned: &Contracts,
    ) -> Result<Vec<&Release>, Error> {
        self.select_update(priority, machine, pinned, &BTreeMap::new())
    }

    /// Keep development builds and constrain the search before backtracking.
    /// An older signed row can only be chosen by an explicit rollback.
    pub fn select_update(
        &self,
        priority: &[Product],
        machine: &str,
        pinned: &Contracts,
        installed: &BTreeMap<Product, Installed>,
    ) -> Result<Vec<&Release>, Error> {
        self.current()?;
        if priority.is_empty()
            || machine.is_empty()
            || priority.iter().collect::<BTreeSet<_>>().len() != priority.len()
            || installed.keys().any(|key| !priority.contains(key))
        {
            return Err(Error::Incompatible);
        }
        let mut pinned = pinned.clone();
        let mut requested = Vec::new();
        for &product in priority {
            let minimum = match installed.get(&product) {
                Some(Installed::Development { contracts }) => {
                    for (name, &number) in contracts {
                        if pinned
                            .insert(name.clone(), number)
                            .is_some_and(|n| n != number)
                        {
                            return Err(Error::Incompatible);
                        }
                    }
                    continue;
                }
                Some(Installed::Release { version: text }) => version(text)?,
                None => [0; 3],
            };
            requested.push((product, minimum));
        }
        let mut chosen = Vec::new();
        if self.choose(&requested, machine, &pinned, &mut chosen) {
            Ok(chosen)
        } else {
            Err(Error::Incompatible)
        }
    }

    fn choose<'a>(
        &'a self,
        priority: &[(Product, [u32; 3])],
        machine: &str,
        pinned: &Contracts,
        chosen: &mut Vec<&'a Release>,
    ) -> bool {
        let Some(((product, minimum), rest)) = priority.split_first() else {
            return true;
        };
        for r in self.releases().filter(|r| r.product == *product) {
            if r.eligible(machine, *minimum)
                && r.agrees(pinned)
                && chosen.iter().all(|other| r.agrees(&other.contracts))
            {
                chosen.push(r);
                if self.choose(rest, machine, pinned, chosen) {
                    return true;
                }
                chosen.pop();
            }
        }
        false
    }
}

fn writer_platform(row: &Release, image: &Artifact) -> bool {
    const WINDOWS: &str = "windows-x86_64";
    if row.product != Product::Timbre {
        return image.installed_for.is_none()
            && image.machine.as_deref().is_none_or(|m| m == WINDOWS);
    }
    // Both existing installer readers count machine rows. Keep installed
    // evidence out of that set and require distinct signed setup bytes.
    image.machine.is_none()
        && image.installed_for.as_deref() == Some(WINDOWS)
        && row.installer(WINDOWS).is_some_and(|setup| {
            setup.installed_for.is_none()
                && setup.custody.is_none()
                && !setup.sha256.eq_ignore_ascii_case(&image.sha256)
        })
}

/// The signed bytes and signature of a kept catalog, before either is verified.
pub fn split_kept(kept: &[u8]) -> Result<(&[u8], &str), Error> {
    let end = kept
        .iter()
        .take(MAX_SIGNATURE_BYTES + 1)
        .position(|b| *b == b'\n')
        .ok_or(Error::Format)?;
    let signature = std::str::from_utf8(&kept[..end]).map_err(|_| Error::Signature)?;
    Ok((&kept[end + 1..], signature))
}

#[cfg(test)]
mod tests;

/// For isolated consumer tests only. Never changes the pins used by verify or reopen.
#[cfg(feature = "test-support")]
pub fn fixture(bytes: &[u8], sig: &str, floors: &[Stamp], key: &[u8]) -> Result<Catalog, Error> {
    Catalog::read(
        bytes,
        sig,
        floors,
        &[key.to_vec()],
        OffsetDateTime::now_utc().date(),
    )
}

/// [`Catalog::history`] under a test key.
#[cfg(feature = "test-support")]
pub fn history_fixture(
    bytes: &[u8],
    sig: &str,
    floors: &[Stamp],
    key: &[u8],
) -> Result<Catalog, Error> {
    Catalog::read(bytes, sig, floors, &[key.to_vec()], Date::MIN)
}
