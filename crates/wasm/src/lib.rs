//! ABI 1 host. Only this layer knows how to load a package. The kernel sees
//! ordinary Modules, and the caller never receives unmetered session access.
mod adapter;
mod engine;
mod json;
mod package;
mod panel;
pub use panel::Panel;
mod policy;

use anyhow::{Context, Result, ensure};
use engine::Budget;
pub use engine::Usage;
use package::{Package, digest};
use policy::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use wgss_kernel::{Session, validate_profile};
use wgss_kernel_api::*;

pub type Versions = BTreeMap<String, String>;
pub type Builtin = (Manifest, fn() -> Box<dyn Module>);

pub fn read_package(path: &Path) -> Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    ensure!(file.metadata()?.is_file(), "expected regular package file");
    let mut bytes = vec![];
    file.take(ZIP as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= ZIP, "compressed package limit");
    Ok(bytes)
}
pub fn check(bytes: &[u8]) -> Result<Value> {
    let p = Package::parse(bytes)?;
    p.compile()?;
    Ok(json!({"manifest":p.meta,"identity":p.identity,"panel":p.panel}))
}
fn filename(meta: &Manifest) -> String {
    format!(
        "{}.wgss-plugin",
        digest(format!("{}@{}", meta.id, meta.version).as_bytes())
    )
}

pub struct Catalog {
    dir: PathBuf,
    builtins: Vec<Builtin>,
    packages: BTreeMap<(String, String), Package>,
}
impl Catalog {
    pub fn open(dir: &Path, builtins: Vec<Builtin>) -> Result<Self> {
        let mut catalog = Self {
            dir: dir.into(),
            builtins,
            packages: BTreeMap::new(),
        };
        fs::create_dir_all(dir)?;
        for entry in fs::read_dir(dir)? {
            let e = entry?;
            if e.path().extension().is_none_or(|x| x != "wgss-plugin") {
                continue;
            }
            ensure!(e.file_type()?.is_file(), "non-file in package directory");
            let package = catalog.parse(&read_package(&e.path())?)?;
            ensure!(
                e.file_name() == std::ffi::OsStr::new(&filename(&package.meta)),
                "invalid installed filename"
            );
            catalog.register(package)?;
        }
        Ok(catalog)
    }
    fn parse(&self, bytes: &[u8]) -> Result<Package> {
        let p = Package::parse(bytes)?;
        ensure!(
            !self.builtins.iter().any(|(m, _)| m.id == p.meta.id),
            "reserved module ID"
        );
        Ok(p)
    }
    fn capacity(&self, p: &Package) -> Result<()> {
        let total = self
            .packages
            .values()
            .chain([p])
            .flat_map(|p| p.resources.values())
            .map(|f| f.bytes.len())
            .sum::<usize>();
        ensure!(total <= CATALOG_BYTES, "catalog resource capacity");
        Ok(())
    }
    fn register(&mut self, p: Package) -> Result<()> {
        self.capacity(&p)?;
        ensure!(self.packages.len() < INSTALLED, "installation count limit");
        self.packages
            .insert((p.meta.id.clone(), p.meta.version.clone()), p);
        Ok(())
    }
    pub fn install(&mut self, bytes: &[u8]) -> Result<Value> {
        let p = self.parse(bytes)?;
        p.compile()?;
        let path = self.dir.join(filename(&p.meta));
        let identity = p.identity.clone();
        if let Some(existing) = self
            .packages
            .get(&(p.meta.id.clone(), p.meta.version.clone()))
        {
            ensure!(existing.identity == identity, "id/version content conflict");
            return Ok(identity);
        }
        ensure!(self.packages.len() < INSTALLED, "installation count limit");
        self.capacity(&p)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)?;
        self.register(p)?;
        Ok(identity)
    }
    /// Read a public definition from a data-only package outside a simulation.
    pub fn display_definition(&self, id: &str, version: &str, path: &str) -> Result<&[u8]> {
        let p = self
            .packages
            .get(&(id.to_owned(), version.to_owned()))
            .context("missing package")?;
        ensure!(
            p.identity["kind"] == "data" && p.meta.requires.is_empty(),
            "expected standalone data"
        );
        let file = p.resources.get(path).context("missing definition")?;
        ensure!(
            file.access == package::Access::Display,
            "expected public definition"
        );
        Ok(&file.bytes)
    }

    pub fn list(&self) -> Vec<Value> {
        let mut result: Vec<_> = self.builtins.iter().map(|(m, _)| json!(m)).collect();
        for p in self.packages.values() {
            let mut item = json!(p.meta);
            item["name"] = json!(p.name);
            item["tag"] = json!(p.tag);
            item["panel"] = json!(p.panel);
            item["identity"] = p.identity.clone();
            item["display"] = json!(
                p.resources
                    .iter()
                    .filter(|(_, f)| f.access == package::Access::Display)
                    .map(|(path, _)| path)
                    .collect::<Vec<_>>()
            );
            item["missing"] = json!(
                p.meta
                    .requires
                    .iter()
                    .filter(|(id, v)| !self
                        .builtins
                        .iter()
                        .any(|(m, _)| m.id == *id && m.version == *v)
                        && !self.packages.contains_key(&(id.clone(), v.clone())))
                    .collect::<Vec<_>>()
            );
            result.push(item);
        }
        result
    }
    fn bind_resources(&self, p: &Package, versions: &Versions) -> Result<BTreeMap<String, Value>> {
        let mut bound = BTreeMap::new();
        let mut bytes = 0;
        for (alias, r) in &p.reads {
            let version = versions
                .get(&r.package)
                .context("missing resource provider")?;
            let f = self
                .packages
                .get(&(r.package.clone(), version.clone()))
                .and_then(|m| m.resources.get(&r.path))
                .with_context(|| format!("missing resource {}/{}", r.package, r.path))?;
            ensure!(
                f.access == package::Access::Simulation
                    || (r.package == p.meta.id && f.access == package::Access::Private),
                "resource access denied"
            );
            bytes += f.bytes.len() * r.on.len();
            ensure!(bytes <= RESOURCE_BINDINGS, "resource binding limit");
            let value = json::parse(&f.bytes)?;
            for op in &r.on {
                bound.entry(op.clone()).or_insert_with(|| json!({}))[alias] = value.clone();
            }
        }
        for (op, v) in &bound {
            let mut combined = v.clone();
            if op.starts_with("query:")
                && let Some(common) = bound.get("query")
            {
                combined
                    .as_object_mut()
                    .unwrap()
                    .extend(common.as_object().unwrap().clone());
            }
            json::encode(&combined, RESOURCE_INPUT)?;
        }
        Ok(bound)
    }
    pub fn create(&self, profile: Profile, versions: &Versions) -> Result<Runtime> {
        self.resolve(profile, versions, None)
    }
    pub fn restore(&self, s: Snapshot) -> Result<Runtime> {
        ensure!(
            matches!((s.format_version, &s.services), (1, None) | (2, Some(_)))
                && s.kernel_api == API,
            "snapshot format or API"
        );
        let versions = s
            .modules
            .iter()
            .map(|(k, v)| (k.clone(), v.version.clone()))
            .collect();
        self.resolve(s.profile.clone(), &versions, Some(s))
    }
    fn resolve(
        &self,
        profile: Profile,
        versions: &Versions,
        snapshot: Option<Snapshot>,
    ) -> Result<Runtime> {
        ensure!(profile.config.len() <= MODULES, "module limit");
        for id in profile
            .config
            .keys()
            .filter(|id| !versions.contains_key(*id))
        {
            ensure!(
                self.packages.keys().filter(|(k, _)| k == id).count() < 2,
                "ambiguous version for {id}"
            );
        }
        ensure!(
            versions.keys().eq(profile.config.keys()),
            "explicit version required for every selected ID"
        );
        enum Source<'a> {
            Native(&'a Builtin),
            External(&'a Package),
        }
        let mut panels = BTreeMap::new();
        let mut sources = vec![];
        let mut manifests = vec![];
        for (id, v) in versions {
            let (source, meta) = if let Some(b) = self.builtins.iter().find(|(m, _)| m.id == *id) {
                ensure!(b.0.version == *v, "{id}: incompatible builtin version");
                (Source::Native(b), &b.0)
            } else {
                let p = self
                    .packages
                    .get(&(id.clone(), v.clone()))
                    .with_context(|| format!("missing package {id}@{v}"))?;
                if let Some(panel) = &p.panel {
                    panels.insert(id.clone(), panel.clone());
                }
                json::encode(&profile.config[id], CONFIG)?;
                if let Some(s) = &snapshot {
                    let state = adapter::unpack(&p.identity, &s.modules[id].state)
                        .with_context(|| format!("{id} incompatible content or policy"))?;
                    json::encode(state, STATE)?;
                }
                (Source::External(p), &p.meta)
            };
            if let Some(s) = &snapshot {
                ensure!(
                    s.modules[id].state_schema == meta.state_schema,
                    "{id}: state schema mismatch"
                )
            }
            sources.push(source);
            manifests.push(meta.clone())
        }
        validate_profile(manifests, &profile).map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let budget = Budget::default();
        let mut modules = Modules::new();
        let mut display = BTreeMap::new();
        for source in sources {
            modules.push(match source {
                Source::Native((_, make)) => make(),
                Source::External(p) => {
                    for (path, file) in &p.resources {
                        if file.access == package::Access::Display {
                            display.insert((p.meta.id.clone(), path.clone()), file.bytes.clone());
                        }
                    }
                    if let Some(code) = p.compile()? {
                        Box::new(adapter::Guest {
                            resources: self.bind_resources(p, versions)?,

                            meta: p.meta.clone(),
                            code,
                            budget: budget.clone(),
                            identity: p.identity.clone(),
                            config: Value::Null,
                            state: Value::Null,
                        })
                    } else {
                        Box::new(adapter::Data {
                            meta: p.meta.clone(),
                            identity: p.identity.clone(),
                        })
                    }
                }
            })
        }
        let session = budget
            .run(|| match snapshot {
                Some(s) => Session::restore(s, modules),
                None => Session::create(profile, modules),
            })
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(Runtime {
            display,
            panels,
            session,
            budget,
            versions: versions.clone(),
        })
    }
}

pub struct Runtime {
    display: BTreeMap<(String, String), std::sync::Arc<[u8]>>,
    panels: BTreeMap<String, Panel>,
    session: Session,
    budget: Budget,
    versions: Versions,
}
impl Runtime {
    pub fn display_resource(&self, package: &str, path: &str) -> Result<&[u8]> {
        self.display
            .get(&(package.to_owned(), path.to_owned()))
            .map(AsRef::as_ref)
            .context("inactive or unauthorized display resource")
    }
    pub fn panels(&self) -> &BTreeMap<String, Panel> {
        &self.panels
    }
    // Callers cannot choose another target, operation, schema or payload shape.
    pub fn panel_call(&mut self, id: &str, amount: Option<u32>) -> Result<Outcome> {
        let panel = self
            .panels
            .get(id)
            .context("inactive or unauthorized panel")?;
        let (name, payload) = match amount {
            None => (panel.query.clone(), json!({})),
            Some(value) => (
                panel
                    .action
                    .as_ref()
                    .context("read-only panel")?
                    .command
                    .clone(),
                json!({"amount":value}),
            ),
        };
        let msg = Message {
            module_id: id.into(),
            name,
            schema: 1,
            payload,
        };
        Ok(if amount.is_some() {
            self.dispatch(msg)
        } else {
            self.query(msg)
        })
    }

    pub fn usage(&self) -> Usage {
        self.budget.usage()
    }
    pub fn bindings(&self) -> &BTreeMap<String, ServiceBinding> {
        static EMPTY: BTreeMap<String, ServiceBinding> = BTreeMap::new();
        self.session.services().map_or(&EMPTY, |s| &s.bindings)
    }
    pub fn unavailable(&self) -> &BTreeMap<String, BTreeMap<String, u32>> {
        static EMPTY: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
        self.session.services().map_or(&EMPTY, |s| &s.unavailable)
    }
    pub fn versions(&self) -> &Versions {
        &self.versions
    }
    pub fn dispatch(&mut self, msg: Message) -> Outcome {
        self.budget.run(|| self.session.dispatch(msg))
    }
    pub fn query(&mut self, msg: Message) -> Outcome {
        self.budget.run(|| self.session.query(msg))
    }
    pub fn step(&mut self) -> Result<u64, Diagnostic> {
        self.budget.run(|| self.session.step())
    }
    pub fn snapshot(&mut self) -> Result<Snapshot, Diagnostic> {
        self.session.snapshot()
    }
    pub fn completed(&self) -> u64 {
        self.session.completed()
    }
    pub fn notes(&self) -> &[String] {
        self.session.notes()
    }
    pub fn fault(&self) -> Option<&Diagnostic> {
        self.session.fault()
    }
    pub fn enabled(&self) -> Vec<&str> {
        self.session.enabled()
    }
}

#[cfg(test)]
mod tests;
