//! An in-memory runner for tests. `compose up` starts one healthy container per service of the
//! compose file written to the recipe folder, labelled as podman-compose labels them; commands
//! answer from a queue. Nothing touches the network.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Mutex;

use async_trait::async_trait;

use super::engine::*;

#[derive(Default)]
struct State {
    containers: Vec<Container>,
    images: Vec<Image>,
    files: HashMap<String, BTreeMap<String, String>>,
    calls: Vec<String>,
    execs: Vec<Vec<String>>,
    answers: VecDeque<EngineResult<ExecResult>>,
    podman: Vec<(Vec<String>, Option<String>)>,
    podman_answers: VecDeque<EngineResult<ExecResult>>,
    returns: Vec<(String, String)>,
    compose_failures: VecDeque<(String, ExecResult)>,
    unreachable: bool,
    unhealthy: Vec<String>,
    disk: Disk,
    next_id: u64,
}

pub struct FakeEngine {
    state: Mutex<State>,
}

impl Default for FakeEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeEngine {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                disk: Disk {
                    used: 40,
                    total: 100,
                    pct: 40,
                },
                ..State::default()
            }),
        }
    }

    fn record(&self, call: String) -> EngineResult<()> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(call);
        if state.unreachable {
            return Err(EngineError::Unreachable(
                "ssh: connect to host runner port 22: Connection refused".into(),
            ));
        }
        Ok(())
    }

    /// Every call so far, as one line each, such as `compose anaya-r1-example up -d --build`.
    pub fn calls(&self) -> Vec<String> {
        self.state.lock().unwrap().calls.clone()
    }

    /// Every argv run in a container, in order.
    pub fn execs(&self) -> Vec<Vec<String>> {
        self.state.lock().unwrap().execs.clone()
    }

    pub fn containers(&self) -> Vec<Container> {
        self.state.lock().unwrap().containers.clone()
    }

    /// The files written to a runner folder.
    pub fn files(&self, dir: &str) -> BTreeMap<String, String> {
        self.state.lock().unwrap().files.get(dir).cloned().unwrap_or_default()
    }

    /// Makes every call fail as if the host were gone.
    pub fn go_offline(&self, offline: bool) {
        self.state.lock().unwrap().unreachable = offline;
    }

    /// Queues the next container command's answer.
    pub fn then(&self, answer: EngineResult<ExecResult>) -> &Self {
        self.state.lock().unwrap().answers.push_back(answer);
        self
    }

    /// Queues the next `podman` call's answer. With none queued, a call succeeds with no output.
    pub fn then_podman(&self, answer: EngineResult<ExecResult>) -> &Self {
        self.state.lock().unwrap().podman_answers.push_back(answer);
        self
    }

    /// Every `podman` call so far: its arguments and what it got on stdin.
    pub fn podman_calls(&self) -> Vec<(Vec<String>, Option<String>)> {
        self.state.lock().unwrap().podman.clone()
    }

    /// Files the next sync down writes into the local folder, as if a command in the
    /// container had made them: relative path and contents.
    pub fn returns_files(&self, files: Vec<(String, String)>) {
        self.state.lock().unwrap().returns = files;
    }

    /// The next compose call whose arguments start with `args` fails with `result`.
    pub fn fail_compose(&self, args: &str, result: ExecResult) {
        self.state
            .lock()
            .unwrap()
            .compose_failures
            .push_back((args.to_owned(), result));
    }

    /// Containers of this service come up unhealthy.
    pub fn unhealthy(&self, service: &str) {
        self.state.lock().unwrap().unhealthy.push(service.to_owned());
    }

    pub fn set_disk(&self, pct: u64) {
        self.state.lock().unwrap().disk = Disk {
            used: pct,
            total: 100,
            pct,
        };
    }

    /// Puts a container on the host, as if something else had made it.
    pub fn add_container(&self, container: Container) {
        self.state.lock().unwrap().containers.push(container);
    }

    pub fn add_image(&self, image: Image) {
        self.state.lock().unwrap().images.push(image);
    }

    pub fn images_now(&self) -> Vec<Image> {
        self.state.lock().unwrap().images.clone()
    }

    fn up(&self, state: &mut State, project: &str, recipe_dir: &str, args: &[&str]) {
        let files = state.files.get(recipe_dir).cloned().unwrap_or_default();
        let services = files
            .get("compose.yml")
            .map(|compose| compose_services(compose))
            .unwrap_or_default();
        let image = files
            .get("anaya.override.yml")
            .and_then(|text| {
                text.lines()
                    .find_map(|line| line.trim().strip_prefix("image: ").map(str::to_owned))
            })
            .unwrap_or_default();
        if args.contains(&"--build") && !image.is_empty() && !state.images.iter().any(|i| i.tags.contains(&image)) {
            state.next_id += 1;
            state.images.push(Image {
                id: format!("image{}", state.next_id),
                tags: vec![image.clone()],
                created_at: Some(laravel::now().timestamp()),
                containers: 0,
                size: 1,
            });
        }
        let recreate = args.contains(&"--force-recreate");
        for (service, checked) in services {
            let name = container_name(project, &service);
            if recreate {
                state.containers.retain(|c| c.name != name);
            }
            let health = if state.unhealthy.contains(&service) {
                " (unhealthy)"
            } else if checked {
                " (healthy)"
            } else {
                ""
            };
            if let Some(existing) = state.containers.iter_mut().find(|c| c.name == name) {
                existing.status = "running".into();
                existing.status_text = format!("Up 1 second{health}");
                existing.started_at = Some(laravel::now().timestamp());
                continue;
            }
            state.next_id += 1;
            let mut labels = BTreeMap::new();
            labels.insert("io.podman.compose.project".to_owned(), project.to_owned());
            labels.insert("com.docker.compose.service".to_owned(), service.clone());
            labels.insert("anaya.role".to_owned(), service.clone());
            state.containers.push(Container {
                id: format!("{:064}", state.next_id),
                name,
                image: if service == "app" {
                    image.clone()
                } else {
                    format!("docker.io/library/{service}")
                },
                status: "running".into(),
                labels,
                started_at: Some(laravel::now().timestamp()),
                status_text: format!("Up 1 second{health}"),
                created_at: Some(laravel::now().timestamp()),
                image_id: String::new(),
            });
        }
    }
}

/// Each service of a compose file and whether it has a healthcheck.
fn compose_services(compose: &str) -> Vec<(String, bool)> {
    let Ok(serde_yaml::Value::Mapping(doc)) = serde_yaml::from_str::<serde_yaml::Value>(compose) else {
        return Vec::new();
    };
    let Some(serde_yaml::Value::Mapping(services)) = doc.get("services") else {
        return Vec::new();
    };
    services
        .iter()
        .filter_map(|(name, service)| {
            let checked = service.get("healthcheck").is_some();
            name.as_str().map(|name| (name.to_owned(), checked))
        })
        .collect()
}

#[async_trait]
impl Engine for FakeEngine {
    async fn exec(
        &self,
        project: &str,
        service: &str,
        workdir: &str,
        argv: &[String],
        _timeout: u64,
        _env: &[(String, String)],
    ) -> EngineResult<ExecResult> {
        self.record(format!("exec {project} {service} {workdir} {}", argv.join(" ")))?;
        let mut state = self.state.lock().unwrap();
        state.execs.push(argv.to_vec());
        let name = container_name(project, service);
        if !state.containers.iter().any(|c| c.name == name && c.running()) {
            return Ok(ExecResult::failed(
                125,
                format!("Error: no container with name or ID \"{name}\" found"),
            ));
        }
        state.answers.pop_front().unwrap_or_else(|| Ok(ExecResult::ok("")))
    }

    async fn compose(&self, project: &str, recipe_dir: &str, args: &[&str], _timeout: u64) -> EngineResult<ExecResult> {
        let joined = args.join(" ");
        self.record(format!("compose {project} {joined}"))?;
        let mut state = self.state.lock().unwrap();
        if let Some(position) = state
            .compose_failures
            .iter()
            .position(|(prefix, _)| joined.starts_with(prefix.as_str()))
        {
            let (_, result) = state.compose_failures.remove(position).unwrap();
            return Ok(result);
        }
        match args.first().copied() {
            Some("up") => self.up(&mut state, project, recipe_dir, args),
            Some("stop") => {
                for container in state.containers.iter_mut().filter(|c| c.project() == Some(project)) {
                    container.status = "exited".into();
                    container.status_text = "Exited (0) 1 second ago".into();
                }
            }
            _ => {}
        }
        Ok(ExecResult::ok(""))
    }

    async fn image_exists(&self, tag: &str) -> EngineResult<bool> {
        self.record(format!("image_exists {tag}"))?;
        Ok(self
            .state
            .lock()
            .unwrap()
            .images
            .iter()
            .any(|image| image.tags.iter().any(|t| t == tag)))
    }

    async fn ensure_network(&self, name: &str) -> EngineResult<()> {
        self.record(format!("network {name}"))
    }

    async fn firewall(&self) -> EngineResult<()> {
        self.record("firewall".into())
    }

    async fn sync_up(&self, local: &str, remote: &str, _excludes: &[&str]) -> EngineResult<()> {
        self.record(format!("sync_up {local} {remote}"))
    }

    async fn sync_down(&self, remote: &str, local: &str, _excludes: &[&str]) -> EngineResult<()> {
        self.record(format!("sync_down {remote} {local}"))?;
        let files = std::mem::take(&mut self.state.lock().unwrap().returns);
        for (relative, contents) in files {
            let path = std::path::Path::new(local).join(relative);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| EngineError::Failed(error.to_string()))?;
            }
            std::fs::write(&path, contents).map_err(|error| EngineError::Failed(error.to_string()))?;
        }
        Ok(())
    }

    async fn write_files(&self, remote_dir: &str, files: &[(String, String)]) -> EngineResult<()> {
        self.record(format!("write_files {remote_dir}"))?;
        let mut state = self.state.lock().unwrap();
        let dir = state.files.entry(remote_dir.to_owned()).or_default();
        for (name, contents) in files {
            dir.insert(name.clone(), contents.clone());
        }
        Ok(())
    }

    async fn list(&self) -> EngineResult<Vec<Container>> {
        self.record("list".into())?;
        Ok(self.state.lock().unwrap().containers.clone())
    }

    async fn stats(&self) -> EngineResult<HashMap<String, Stats>> {
        self.record("stats".into())?;
        Ok(self
            .state
            .lock()
            .unwrap()
            .containers
            .iter()
            .filter(|c| c.running())
            .map(|c| {
                (
                    c.id.clone(),
                    Stats {
                        cpu: 1.5,
                        mem: 64_000_000,
                    },
                )
            })
            .collect())
    }

    async fn logs(&self, id: &str, _tail: u64) -> EngineResult<String> {
        self.record(format!("logs {id}"))?;
        Ok("fake log line\n".into())
    }

    async fn inspect(&self, id: &str) -> EngineResult<String> {
        self.record(format!("inspect {id}"))?;
        Ok(r#"{"State":{"Status":"running"}}"#.into())
    }

    async fn stop(&self, id: &str) -> EngineResult<()> {
        self.record(format!("stop {id}"))?;
        let mut state = self.state.lock().unwrap();
        if let Some(container) = state.containers.iter_mut().find(|c| c.id == id) {
            container.status = "exited".into();
        }
        Ok(())
    }

    async fn remove(&self, id: &str) -> EngineResult<()> {
        self.record(format!("remove {id}"))?;
        self.state.lock().unwrap().containers.retain(|c| c.id != id);
        Ok(())
    }

    async fn remove_project(&self, project: &str) -> EngineResult<()> {
        self.record(format!("remove_project {project}"))?;
        self.state
            .lock()
            .unwrap()
            .containers
            .retain(|c| c.project() != Some(project));
        Ok(())
    }

    async fn purge_dir(&self, dir: &str) -> EngineResult<()> {
        self.record(format!("purge {dir}"))?;
        if !super::ssh::is_purgeable(dir) {
            return Err(EngineError::Refused(format!("won't purge {dir}")));
        }
        self.state.lock().unwrap().files.remove(dir);
        Ok(())
    }

    async fn health(&self) -> Health {
        if self.record("health".into()).is_err() {
            return Health::unreachable("ssh: connect to host runner port 22: Connection refused");
        }
        let state = self.state.lock().unwrap();
        Health {
            reachable: true,
            podman_version: Some("4.3.1".into()),
            cpu_pct: Some(12.5),
            mem_used: Some(2_000_000_000),
            mem_total: Some(8_000_000_000),
            disk_used: Some(state.disk.used),
            disk_total: Some(state.disk.total),
            running: state.containers.iter().filter(|c| c.running()).count() as u64,
            error: None,
        }
    }

    async fn images(&self, _timeout: u64) -> EngineResult<Vec<Image>> {
        self.record("images".into())?;
        Ok(self.state.lock().unwrap().images.clone())
    }

    async fn remove_image(&self, reference: &str, _timeout: u64) -> EngineResult<()> {
        self.record(format!("rmi {reference}"))?;
        self.state
            .lock()
            .unwrap()
            .images
            .retain(|image| !image.tags.iter().any(|tag| tag == reference));
        Ok(())
    }

    async fn prune_volumes(&self, _timeout: u64) -> EngineResult<()> {
        self.record("prune volumes".into())
    }

    async fn prune_networks(&self, _timeout: u64) -> EngineResult<()> {
        self.record("prune networks".into())
    }

    async fn prune_images(&self, _timeout: u64) -> EngineResult<()> {
        self.record("prune images".into())?;
        self.state
            .lock()
            .unwrap()
            .images
            .retain(|image| !image.tags.is_empty() || image.containers > 0);
        Ok(())
    }

    async fn disk_usage(&self) -> EngineResult<Disk> {
        self.record("disk".into())?;
        Ok(self.state.lock().unwrap().disk)
    }

    async fn podman(&self, args: &[String], input: Option<&str>, _timeout: u64) -> EngineResult<ExecResult> {
        self.record(format!("podman {}", args.join(" ")))?;
        let mut state = self.state.lock().unwrap();
        state.podman.push((args.to_vec(), input.map(str::to_owned)));
        state
            .podman_answers
            .pop_front()
            .unwrap_or_else(|| Ok(ExecResult::ok("")))
    }
}
