//! Disposable adapters for an isolated, trusted UMU-Proton test distribution.
//! No general launcher, graphics tools, Steam options or prefix initialization.
use super::Pilot;
use crate::{
    backline::{
        prelude::{Launch, Prefix, Session},
        *,
    },
    digest,
    game::Operation,
    identity, revision,
};
use serde::Serialize;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// The test label is one opaque argument.
#[derive(Clone, PartialEq, Eq)]
pub struct Options {
    pub label: String,
    pub tools: Vec<GraphicsTool>,
}

impl Options {
    fn profile(&self, wrapped: bool) -> Result<LaunchProfile> {
        if self.label.is_empty()
            || !self
                .label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || !self.tools.is_empty()
        {
            return Err(Error::Blocked);
        }
        let profile = LaunchProfile {
            arguments: vec![
                if wrapped { "-dx12" } else { "-force-d3d12" }.into(),
                self.label.clone(),
            ],
            tools: self.tools.clone(),
        };
        if !wrapped {
            Game::Zzz.requirements().validate(&profile.arguments)?;
        }
        Ok(profile)
    }
}

#[derive(Serialize, PartialEq, Eq)]
struct Image {
    path: PathBuf,
    physical: [u64; 2],
    sha256: String,
}
impl Image {
    fn read(path: &Path) -> Result<Self> {
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || path.canonicalize()? != path {
            return Err(Error::Stale);
        }
        Ok(Self {
            path: path.into(),
            physical: [meta.dev(), meta.ino()],
            sha256: digest(&fs::read(path)?),
        })
    }
}

#[derive(Serialize, PartialEq, Eq)]
struct Route {
    runner: Image,
    client: Image,
    wrapper: Option<[Image; 2]>,
    prefix: [u64; 2],
    presentation: &'static str,
}

impl Route {
    fn read(base: &Path, prefix: &Prefix, wrapped: bool) -> Result<Self> {
        let runner = base.join("runner/proton");
        if runner.metadata()?.mode() & 0o111 == 0 {
            return Err(Error::Blocked);
        }
        Ok(Self {
            runner: Image::read(&runner)?,
            client: Image::read(&base.join("game/Backline-Example.exe"))?,
            wrapper: if wrapped {
                Some([
                    Image::read(&base.join("adapter/FixtureStarter.exe"))?,
                    Image::read(&base.join("adapter/relay.exe"))?,
                ])
            } else {
                None
            },
            prefix: identity(prefix.root())?,
            presentation: if wrapped {
                "umu-proton/non-steam/delayed-client/external-env/text-provider/v1"
            } else {
                "umu-proton/non-steam/single-client/external-env/text-provider/v1"
            },
        })
    }
}

/// Public approval material deliberately excludes raw options and capabilities.
#[derive(Serialize)]
pub struct Approval {
    pub revision: String,
    pub target: String,
    pub release: String,
    pub manifest_sha256: String,
    pub runner_sha256: String,
    pub presentation: &'static str,
}

#[must_use]
pub struct Prepared<'a> {
    pilot: &'a Pilot,
    hold: Hold,
    launch: Launch,
    prefix: Prefix,
    route: Route,
    profile: LaunchProfile,
    approval: Approval,
    proof: Proof,
}

struct Hold {
    install: Installation,
    reservation: Reservation,
    pending: bool,
}

impl Hold {
    fn cancel(&mut self) -> Result<()> {
        self.install.cancel(&self.reservation.token)?;
        self.pending = false;
        Ok(())
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if self.pending {
            // A failed cancellation remains a durable Backline hold.
            let _ = self.cancel();
        }
    }
}

struct Proof {
    reply: PathBuf,
    expected_header: String,
    manifest_sha256: String,
}

pub struct Running {
    install: Installation,
    session: Session,
    proof: Proof,
}

/// Retain only the dispatch correlation when handing observation to a reopened
/// store. The owner still needs a recorded client sighting before it can clear
/// this hold. This receipt cannot start a second client.
pub struct Observation {
    target: String,
    session: String,
}

impl Observation {
    pub fn poll(&self, store: &Deployment) -> Result<Activity> {
        store.target(&self.target)?.observe(&self.session)
    }
}

impl Pilot {
    /// Select only an existing disposable compat/pfx and the trusted runner under
    /// this pilot root. The host must provide a private, fixed process environment.
    pub fn reserve_proton(&self, id: &str, options: &Options) -> Result<Prepared<'_>> {
        self.reserve(id, options, false)
    }

    /// Begin through the fixed disposable starter and a gated relay.
    /// Backline still observes only the registered Example client.
    pub fn reserve_delayed(&self, id: &str, options: &Options) -> Result<Prepared<'_>> {
        self.reserve(id, options, true)
    }

    fn reserve(&self, id: &str, options: &Options, wrapped: bool) -> Result<Prepared<'_>> {
        let profile = options.profile(wrapped)?;
        let install = self.store.target(id)?;
        let guard = install.read_guard()?;
        let review = self.review(id, Operation::Repair)?;
        let release = review.status.release.as_deref().ok_or(Error::Stale)?;
        let target = &review.selection.target;
        let Environment::Proton { prefix, guest_user } = &target.environment else {
            return Err(Error::Blocked);
        };
        if prefix != &self.base.join("compat/pfx")
            || prefix.canonicalize()? != *prefix
            || guest_user != "steamuser"
        {
            return Err(Error::Blocked);
        }
        let prefix = Prefix::open(prefix)?;
        let layout = Game::Example.description()?.at(&target.root)?;
        let route = Route::read(&self.base, &prefix, wrapped)?;
        let reply_dir = prefix.guest(&self.base)?;
        if prefix.host(&reply_dir)? != self.base {
            return Err(Error::Stale);
        }
        let selection = prelude::Target::proton(layout, prefix.clone());
        let mut launch = Launch::via(selection, &route.runner.path)
            .current_dir(&self.base)
            .env("UMU_ID", "umu-0")
            .env("UMU_USE_STEAM", "0")
            .env("WINEPREFIX", prefix.root())
            .env("STEAM_COMPAT_DATA_PATH", self.base.join("compat"))
            .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", self.base.join("steam"))
            .arg("run")
            .arg(
                route
                    .wrapper
                    .as_ref()
                    .map_or(&route.client.path, |images| &images[0].path),
            )
            .env("STAGEHAND_MODE", if wrapped { "delayed" } else { "" });
        for arg in &profile.arguments {
            launch = launch.arg(arg);
        }
        let challenge = hex::encode(
            ring::rand::generate::<[u8; 32]>(&ring::rand::SystemRandom::new())
                .map_err(|_| Error::Blocked)?
                .expose(),
        );
        #[cfg(stagehand_next)]
        let preview = guard.preview_activation(&profile)?;
        guard.check()?;
        drop(guard);
        #[cfg(not(stagehand_next))]
        let hold = Hold {
            reservation: install.prepare_activation(release, &profile)?,
            install,
            pending: true,
        };
        let (approval, launch, proof) = {
            #[cfg(not(stagehand_next))]
            let activation = hold.reservation.activation.as_ref().ok_or(Error::Stale)?;
            #[cfg(stagehand_next)]
            let activation = &preview;
            if activation.v != 1
                || activation.target != id
                || activation.game != Game::Example
                || activation.release.version() != release
                || activation.placement != Placement::ManagedExternal
                || activation.client != review.status.view.client
            {
                return Err(Error::Stale);
            }
            let reply = format!("{challenge}.reply");
            let guest_reply = format!(r"{reply_dir}\{reply}");
            let launch = launch
                .env("STAGEHAND_CLIENT", &activation.client)
                .env("STAGEHAND_BUNDLE", &activation.guest_directory)
                .env("STAGEHAND_REPLY", &guest_reply)
                .env("STAGEHAND_CHALLENGE", &challenge);
            launch.prepare().map_err(|_| Error::Blocked)?;
            let approval = Approval {
                revision: revision(&(
                    "stagehand-start-v1",
                    &review.revision,
                    &route,
                    &profile,
                    activation,
                    &guest_reply,
                    &challenge,
                ))?,
                target: id.into(),
                release: release.into(),
                manifest_sha256: activation.manifest_sha256.clone(),
                runner_sha256: route.runner.sha256.clone(),
                presentation: route.presentation,
            };
            let proof = Proof {
                reply: self.base.join(reply),
                expected_header: format!("{challenge}\n{}\n{release}\n", options.label),
                manifest_sha256: approval.manifest_sha256.clone(),
            };
            (approval, launch, proof)
        };
        #[cfg(stagehand_next)]
        let hold = {
            let identity = PresentationIdentity {
                v: 1,
                sha256: approval.revision.clone(),
            };
            let hold = Hold {
                reservation: install
                    .prepare_bound_activation_launch(release, &profile, &identity, &launch)?,
                install,
                pending: true,
            };
            if revision(hold.reservation.activation.as_ref().ok_or(Error::Stale)?)?
                != revision(&preview)?
            {
                return Err(Error::Stale);
            }
            hold
        };
        if review.status.generation != hold.reservation.report.generation {
            return Err(Error::Stale);
        }
        Ok(Prepared {
            pilot: self,
            hold,
            launch,
            prefix,
            route,
            profile,
            approval,
            proof,
        })
    }
}

impl Prepared<'_> {
    pub fn approval(&self) -> &Approval {
        &self.approval
    }

    pub fn cancel(mut self) -> Result<()> {
        self.hold.cancel()
    }

    /// The caller cannot supply a second command or override effective arguments.
    pub fn dispatch(mut self, approved: &str, current: &Options) -> Result<Running> {
        let wrapped = self.route.wrapper.is_some();
        if approved != self.approval.revision
            || current.profile(wrapped)? != self.profile
            || self.prefix != Prefix::open(self.prefix.root())?
            || self.route != Route::read(&self.pilot.base, &self.prefix, wrapped)?
        {
            return Err(Error::Stale);
        }
        #[cfg(stagehand_next)]
        let bound = self.hold.install.begin_bound_activation_launch(
            &self.hold.reservation.token,
            &self.profile,
            &PresentationIdentity {
                v: 1,
                sha256: approved.into(),
            },
            self.launch,
        )?;
        #[cfg(not(stagehand_next))]
        let bound = self.hold.install.begin_activation_launch(
            &self.hold.reservation.token,
            &self.profile,
            self.launch,
        )?;
        // From here a lost response must leave the durable sent hold in place.
        self.hold.pending = false;
        let session = bound.start().map_err(|_| Error::RecoveryRequired)?;
        Ok(Running {
            install: self.hold.install.clone(),
            session,
            proof: self.proof,
        })
    }
}

impl Running {
    pub fn into_observation(self) -> Result<Observation> {
        Ok(Observation {
            target: self.install.id().to_owned(),
            session: self.session.binding().ok_or(Error::Stale)?.to_owned(),
        })
    }

    pub fn observe(&mut self) -> Result<prelude::Activity> {
        Ok(self.install.observe_session(&mut self.session)?.0)
    }

    /// Separate positive evidence from the cooperating fixture client.
    pub fn confirmed(&self) -> Result<bool> {
        let data = match fs::read(&self.proof.reply) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        let manifest = data
            .strip_prefix(self.proof.expected_header.as_bytes())
            .ok_or(Error::Stale)?;
        if digest(manifest) != self.proof.manifest_sha256 {
            return Err(Error::Stale);
        }
        Ok(true)
    }
}
