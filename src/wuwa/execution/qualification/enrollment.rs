//! First enrollment only, for a host that has independently verified the
//! public builder identity and already protected the policy directory.
use super::*;
use std::io::Write;
use tempfile::NamedTempFile;

#[derive(Serialize)]
pub struct FirstEnrollment {
    destination: PathBuf,
    parent: [u64; 2],
    policy: String,
    sources: Inventory,
    /// Projected result. Other installed writers may still block deployment.
    pub projected: Qualification,
}

impl FirstEnrollment {
    /// Trusted host API only. Never accept a policy from a client, a build
    /// output, a receipt or the builder's own policy.json. No key material
    /// other than the independently pinned public key belongs here.
    pub fn review(sources: &Inventory, independent_policy: &[u8]) -> Result<Self> {
        if independent_policy.len() > 1024 * 1024 {
            return Err(Error::Writers);
        }
        let bytes = Trust::initial(independent_policy)?;
        let policy = String::from_utf8(bytes).map_err(|_| Error::Writers)?;
        Ok(Self::inspect(sources, &policy, None)?.0)
    }

    fn inspect(
        sources: &Inventory,
        policy: &str,
        locked: Option<&Publications>,
    ) -> Result<(Self, Vec<File>)> {
        let local = local()?;
        let root = local.join("Stagehand");
        directory(&root, true)?;
        let parent = crate::identity(&root)?;
        let destination = root.join("writers.json");
        match destination.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            _ => return Err(Error::Stale),
        }
        let trust = Trust::parse(policy.as_bytes())?;
        let dev = &trust.developers[0];
        let home = dev.home.clone();
        let base = root.canonicalize()?;
        for dir in [&home, &dev.checkout] {
            let path = dir.canonicalize()?;
            if base.starts_with(&path) || path.starts_with(&base) {
                return Err(Error::Writers);
            }
        }
        let (projected, pins) = sources.scan_with(locked, trust, local)?;
        let publication = |e: &Evidence| {
            e.verdict == Verdict::Qualified && matches!(e.proof, Some(Proof::Dev { .. }))
        };
        if !sources.helper.starts_with(&home)
            || !publication(&projected.helper)
            || projected
                .candidates
                .iter()
                .any(|e| e.path.starts_with(&home) && !publication(e))
        {
            return Err(Error::Writers);
        }
        Ok((
            Self {
                destination,
                parent,
                policy: policy.to_owned(),
                sources: sources.clone(),
                projected,
            },
            pins,
        ))
    }

    pub fn revision(&self) -> Result<String> {
        Ok(revision(&("wuwa/first-enrollment/1", self))?)
    }

    /// Recollect sources under the host's inventory lock. Keep the builder
    /// and publication files pinned through an atomic, no-replace creation.
    /// This grants no deployment approval and never launches a program.
    pub fn install(self, current: &Inventory, approved: &str) -> Result<()> {
        if self.revision()? != approved || *current != self.sources {
            return Err(Error::Stale);
        }
        let trust = Trust::parse(self.policy.as_bytes())?;
        let locks = Publications::lock(&trust, &[])?;
        let (fresh, _pins) = Self::inspect(current, &self.policy, Some(&locks))?;
        if fresh.revision()? != approved {
            return Err(Error::Stale);
        }
        let root = self.destination.parent().ok_or(Error::Stale)?;
        let mut file = NamedTempFile::new_in(root)?;
        file.write_all(self.policy.as_bytes())?;
        file.as_file().sync_all()?;
        directory(root, true)?;
        if crate::identity(root)? != self.parent {
            return Err(Error::Stale);
        }
        file.persist_noclobber(&self.destination)
            .map_err(|e| e.error)?
            .sync_all()?;
        if Trust::load(&local()?)?.digest != locks.digest {
            return Err(Error::Stale);
        }
        Ok(())
    }
}
