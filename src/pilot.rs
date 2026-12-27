//! Private-store proof for a single disposable Example installation.
//! No adoption, caller-supplied owners, final removal or arbitrary game targets.
use crate::{
    backline::*,
    game::{self, Disposition, Operation, Owner, Review, Selection},
    identity, revision,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    environment: Environment,
    products: BTreeSet<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    format: u32,
    directory: [u64; 2],
    generation: u64,
    bindings: BTreeMap<String, Binding>,
}

/// A cooperating writer must use the same private state directory and lock.
/// An interrupted registration or attachment requires reconciliation. Never
/// infer products from an omitted binding or initialize over an existing store.
pub struct Pilot {
    base: PathBuf,
    store: Deployment,
    inventory: Inventory,
    _lock: File,
}

fn product_id(product: &str) -> Result<()> {
    if product.is_empty() || product.trim() != product {
        return Err(Error::Record);
    }
    Ok(())
}

fn target(base: &Path, environment: Environment) -> Target {
    Target {
        game: Game::Example,
        root: base.join("game"),
        library: base.join("library"),
        environment,
        placement: Placement::ManagedExternal,
    }
}

fn lock(state: &Path) -> Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .open(state.join("lock"))?;
    file.try_lock().map_err(|e| match e {
        TryLockError::WouldBlock => Error::Busy,
        TryLockError::Error(e) => Error::Io(e),
    })?;
    Ok(file)
}

impl Pilot {
    /// Requires trusted scratch siblings game/Backline-Example.exe and library/.
    /// Provision only Backline's built-in inert text release in fresh state.
    pub fn create(base: &Path, environment: Environment, product: &str) -> Result<(Self, String)> {
        product_id(product)?;
        let base = base.canonicalize()?;
        let state = base.join("state");
        let target = target(&base, environment.clone());
        for path in [&target.root, &target.library] {
            if path.canonicalize()? != *path {
                return Err(Error::Stale);
            }
        }
        fs::create_dir(&state)?;
        File::create_new(state.join("lock"))?;
        let guard = lock(&state)?;
        let store = Deployment::open(state.join("backline"))?;
        let directory = identity(&target.root)?;
        let install = store.register(target)?;
        store.source(Game::Example).stage("demo-1", &base)?;
        install
            .plan(Intent::Ensure {
                release: "demo-1".into(),
            })?
            .apply(&install)?;
        let id = install.id().to_owned();
        let binding = Binding {
            environment,
            products: BTreeSet::from([product.into()]),
        };
        let inventory = Inventory {
            format: 1,
            directory,
            generation: 1,
            bindings: BTreeMap::from([(id.clone(), binding)]),
        };
        let pilot = Self {
            base,
            store,
            inventory,
            _lock: guard,
        };
        pilot.review(&id, Operation::Inspect)?;
        pilot.persist(&pilot.inventory)?;
        Ok((pilot, id))
    }

    pub fn open(base: &Path) -> Result<Self> {
        let base = base.canonicalize()?;
        let state = base.join("state");
        let guard = lock(&state)?;
        let inventory: Inventory = serde_json::from_slice(&fs::read(state.join("products.json"))?)
            .map_err(|_| Error::Record)?;
        if inventory.format != 1 || inventory.generation == 0 || inventory.bindings.is_empty() {
            return Err(Error::Record);
        }
        let path = state.join("backline");
        if !path.is_dir() {
            return Err(Error::Record);
        }
        let store = Deployment::open(path)?;
        Ok(Self {
            base,
            store,
            inventory,
            _lock: guard,
        })
    }

    fn persist(&self, inventory: &Inventory) -> Result<()> {
        let state = self.base.join("state");
        let mut file = tempfile::NamedTempFile::new_in(&state)?;
        serde_json::to_writer(&mut file, inventory).map_err(|_| Error::Record)?;
        file.as_file().sync_all()?;
        file.persist(state.join("products.json"))
            .map_err(|e| e.error)?;
        Ok(())
    }

    fn update(&mut self, change: impl FnOnce(&mut BTreeMap<String, Binding>)) -> Result<()> {
        let mut next = self.inventory.clone();
        next.generation = next.generation.checked_add(1).ok_or(Error::Record)?;
        change(&mut next.bindings);
        self.persist(&next)?;
        self.inventory = next;
        Ok(())
    }

    pub fn review(&self, id: &str, operation: Operation) -> Result<Review> {
        let bindings = &self.inventory.bindings;
        let binding = bindings.get(id).ok_or(Error::Stale)?;
        let selection = Selection {
            id: id.into(),
            target: target(&self.base, binding.environment.clone()),
            owner: Owner::Backline,
            users: bindings
                .iter()
                .map(|(key, b)| (key.clone(), b.products.clone()))
                .collect(),
        };
        let guard = self.store.target(id)?.read_guard()?;
        if identity(&selection.target.root)? != self.inventory.directory {
            return Err(Error::Stale);
        }
        let mut review = game::plan(&self.store, &selection, operation)?;
        if review.blockers.iter().any(|b| {
            !matches!(
                b,
                game::Blocker::SharedBinding | game::Blocker::OtherBindings
            )
        }) {
            return Err(Error::Blocked);
        }
        review.revision = revision(&("pilot-v1", &self.inventory, &review.revision))?;
        guard.check()?;
        Ok(review)
    }

    pub fn add_product(&mut self, id: &str, product: &str) -> Result<()> {
        product_id(product)?;
        self.review(id, Operation::Inspect)?;
        if self.inventory.bindings[id].products.contains(product) {
            return Ok(());
        }
        self.update(|bindings| {
            bindings
                .get_mut(id)
                .unwrap()
                .products
                .insert(product.into());
        })
    }

    pub fn attach_prefix(
        &mut self,
        id: &str,
        environment: Environment,
        product: &str,
    ) -> Result<String> {
        product_id(product)?;
        self.review(id, Operation::Inspect)?;
        let other = self
            .store
            .target(id)?
            .attach(target(&self.base, environment.clone()))?;
        let key = other.id().to_owned();
        self.update(|bindings| {
            bindings.insert(
                key.clone(),
                Binding {
                    environment,
                    products: BTreeSet::from([product.into()]),
                },
            );
        })?;
        Ok(key)
    }

    /// The last reference always stays with the deployment owner.
    pub fn detach_product(&mut self, id: &str, product: &str, approved: &str) -> Result<()> {
        let guard = self.store.target(id)?.read_guard()?;
        let review = self.review(
            id,
            Operation::Retire {
                product: product.into(),
            },
        )?;
        if review.revision != approved {
            return Err(Error::Stale);
        }
        if !matches!(review.disposition, Disposition::DetachProduct) {
            return Err(Error::Blocked);
        }
        guard.check()?;
        self.update(|bindings| {
            bindings.get_mut(id).unwrap().products.remove(product);
        })
    }
}

#[cfg(target_os = "linux")]
pub mod proton;
