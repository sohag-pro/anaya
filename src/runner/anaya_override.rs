//! `anaya.override.yml`, layered on a recipe's `compose.yml` on the runner and never committed:
//! it pins the environment's own network, tags the app image by recipe hash, bind-mounts the
//! repository's workspace root at `/work` once, labels every container and applies the resource
//! caps and hardening.
//!
//! The override is static per environment: podman-compose 1.0.3 never re-creates a container on
//! `up -d`, so a slot mount added later would never reach it. A slot folder made later under the
//! one parent mount shows up at `/work/{slot}` in the running container.

use std::sync::LazyLock;

use regex::Regex;
use serde_yaml::{Mapping, Value};

use super::recipe::{Recipe, yaml_key};
use crate::models::RunnerEnvironment;

pub const APP_MEM: &str = "2g";
pub const APP_CPUS: f64 = 1.5;
pub const SERVICE_MEM: &str = "768m";
pub const SERVICE_CPUS: f64 = 0.5;
pub const PIDS_LIMIT: u64 = 2048;
pub const DB_MEM: &str = "2g";
pub const DB_CPUS: f64 = 1.0;
/// A database keeps its data in memory: an environment's database holds only test fixtures,
/// and every start being a first boot means the image's init scripts always run.
pub const DB_TMPFS_SIZE: &str = "1536m";
/// Image name start and the data folder kept on tmpfs.
pub const DB_DATA_DIRS: &[(&str, &str)] = &[
    ("mysql", "/var/lib/mysql"),
    ("mariadb", "/var/lib/mysql"),
    ("percona", "/var/lib/mysql"),
    ("postgis", "/var/lib/postgresql/data"),
    ("postgres", "/var/lib/postgresql/data"),
];
pub const SECURITY_OPT: &[&str] = &["no-new-privileges"];
/// Root-in-container capabilities a build environment never needs.
pub const CAP_DROP: &[&str] = &["NET_RAW", "MKNOD", "AUDIT_WRITE", "SYS_CHROOT"];

/// Who an environment's containers belong to, as labels.
pub struct Owner<'a> {
    pub campaign_id: Option<u64>,
    pub repository_id: u64,
    pub repo_key: &'a str,
}

impl<'a> From<&'a RunnerEnvironment> for Owner<'a> {
    fn from(env: &'a RunnerEnvironment) -> Self {
        Self {
            campaign_id: env.campaign_id,
            repository_id: env.repository_id,
            repo_key: &env.repo_key,
        }
    }
}

pub fn render(owner: &Owner, network: &str, work_root: &str, recipe: &Recipe) -> Result<String, String> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9_.-]*$").unwrap());
    if !NAME.is_match(network) {
        return Err(format!("unsafe network name {network}"));
    }
    if !work_root.starts_with('/')
        || work_root.contains("..")
        || work_root.chars().any(|c| c == ':' || c == ',' || c.is_whitespace())
    {
        return Err(format!("unsafe workspace root {work_root}"));
    }
    let labels = |role: &str| {
        let mut labels = Mapping::new();
        if let Some(campaign) = owner.campaign_id {
            labels.insert("anaya.campaign".into(), campaign.to_string().into());
        }
        labels.insert("anaya.repository".into(), owner.repository_id.to_string().into());
        labels.insert("anaya.repo".into(), owner.repo_key.into());
        labels.insert("anaya.role".into(), role.into());
        labels.insert("anaya.env_hash".into(), recipe.hash().into());
        Value::Mapping(labels)
    };
    let strings = |items: &[&str]| Value::Sequence(items.iter().map(|item| (*item).into()).collect());
    let base: Value = serde_yaml::from_str(&recipe.compose).unwrap_or(Value::Null);
    let base_services = &base["services"];

    let mut app = Mapping::new();
    app.insert("image".into(), recipe.image_tag().into());
    let mut build = Mapping::new();
    build.insert("context".into(), ".".into());
    build.insert("dockerfile".into(), "Dockerfile".into());
    app.insert("build".into(), Value::Mapping(build));
    // podman-compose 1.0.3 appends list values across -f files: a recipe that sets its own
    // command would run both. The recipe's wins...
    if base_services["app"].get("command").is_none() {
        app.insert("command".into(), strings(&["sleep", "infinity"]));
    }
    app.insert(
        "volumes".into(),
        Value::Sequence(vec![format!("{}:/work", work_root.trim_end_matches('/')).into()]),
    );
    app.insert("labels".into(), labels("app"));
    app.insert("mem_limit".into(), APP_MEM.into());
    app.insert("cpus".into(), APP_CPUS.into());
    app.insert("pids_limit".into(), PIDS_LIMIT.into());
    app.insert("security_opt".into(), strings(SECURITY_OPT));
    app.insert("cap_drop".into(), strings(CAP_DROP));

    let mut services = Mapping::new();
    services.insert("app".into(), Value::Mapping(app));
    if let Value::Mapping(names) = base_services {
        for name in names.keys().filter_map(yaml_key).filter(|name| name != "app") {
            let image = recipe.services.get(&name).cloned().flatten();
            let data_dir = db_data_dir(image.as_deref());
            let in_memory = data_dir.is_some_and(|dir| !mounts(&base_services[name.as_str()], dir));
            let mut service = Mapping::new();
            service.insert("labels".into(), labels(&name));
            service.insert(
                "mem_limit".into(),
                if data_dir.is_some() { DB_MEM } else { SERVICE_MEM }.into(),
            );
            service.insert(
                "cpus".into(),
                if data_dir.is_some() { DB_CPUS } else { SERVICE_CPUS }.into(),
            );
            service.insert("pids_limit".into(), PIDS_LIMIT.into());
            service.insert("security_opt".into(), strings(SECURITY_OPT));
            service.insert("cap_drop".into(), strings(CAP_DROP));
            if let (true, Some(dir)) = (in_memory, data_dir) {
                service.insert(
                    "tmpfs".into(),
                    Value::Sequence(vec![format!("{dir}:size={DB_TMPFS_SIZE}").into()]),
                );
            }
            services.insert(name.into(), Value::Mapping(service));
        }
    }

    let mut default = Mapping::new();
    default.insert("name".into(), network.into());
    default.insert("external".into(), true.into());
    let mut networks = Mapping::new();
    networks.insert("default".into(), Value::Mapping(default));
    let mut doc = Mapping::new();
    doc.insert("networks".into(), Value::Mapping(networks));
    doc.insert("services".into(), Value::Mapping(services));
    Ok(format!(
        "# anaya.override.yml: generated by Anaya for {network}. Never committed.\n{}",
        serde_yaml::to_string(&Value::Mapping(doc)).map_err(|error| error.to_string())?
    ))
}

/// The data folder to keep in memory when the image is a known SQL database, else None.
pub fn db_data_dir(image: Option<&str>) -> Option<&'static str> {
    let image = image?;
    let last = image.rsplit('/').next().unwrap_or(image);
    let name = last.split([':', '@']).next().unwrap_or(last).to_lowercase();
    DB_DATA_DIRS
        .iter()
        .find(|(start, _)| name.starts_with(start))
        .map(|(_, dir)| *dir)
}

/// Whether a compose service already mounts something at `dir`, by volume or tmpfs.
pub fn mounts(service: &Value, dir: &str) -> bool {
    let dir = dir.trim_end_matches('/');
    let volumes = service
        .get("volumes")
        .and_then(Value::as_sequence)
        .cloned()
        .unwrap_or_default();
    for volume in &volumes {
        let target = match volume {
            Value::Mapping(_) => volume["target"].as_str().unwrap_or_default().to_owned(),
            Value::String(text) => {
                let parts: Vec<&str> = text.split(':').collect();
                parts.get(1).copied().unwrap_or(parts[0]).to_owned()
            }
            _ => String::new(),
        };
        if target.trim_end_matches('/') == dir {
            return true;
        }
    }
    let tmpfs = match service.get("tmpfs") {
        Some(Value::Sequence(list)) => list.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        Some(Value::String(one)) => vec![one.clone()],
        _ => Vec::new(),
    };
    tmpfs
        .iter()
        .any(|entry| entry.split(':').next().unwrap_or_default().trim_end_matches('/') == dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_images_keep_their_data_in_memory() {
        assert_eq!(db_data_dir(Some("docker.io/library/mysql:8.4")), Some("/var/lib/mysql"));
        assert_eq!(
            db_data_dir(Some("docker.io/library/postgres:17")),
            Some("/var/lib/postgresql/data")
        );
        assert_eq!(db_data_dir(Some("docker.io/library/redis:7-alpine")), None);
        assert_eq!(db_data_dir(None), None);
    }

    #[test]
    fn a_service_that_mounts_its_data_folder_keeps_it() {
        let service: Value = serde_yaml::from_str("volumes: ['data:/var/lib/mysql']").unwrap();
        assert!(mounts(&service, "/var/lib/mysql"));
        let service: Value = serde_yaml::from_str("tmpfs: ['/var/lib/mysql:size=1g']").unwrap();
        assert!(mounts(&service, "/var/lib/mysql/"));
        let service: Value = serde_yaml::from_str("image: x").unwrap();
        assert!(!mounts(&service, "/var/lib/mysql"));
    }
}
