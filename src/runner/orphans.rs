//! Which runner containers nobody should pay for. It only sorts; the reaper acts, through the
//! environment's own stop or destroy when a known environment owns the container.
//!
//! Never touched: containers that carry no Anaya label and whose name doesn't start `anaya-`
//! (not ours); any container of an environment that is queued, provisioning or repairing; an
//! agent lane whose session is live; runner infrastructure (the egress and credential proxies);
//! a failed environment, which waits for its owner; a stopped container of a live owner.

use std::collections::{HashMap, HashSet};

use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use super::engine::Container;
use crate::models::{EnvState, RunnerEnvironment};

pub const EGRESS_ROLE: &str = "egress";
pub const CREDPROXY_ROLE: &str = "credproxy";
pub const EGRESS_CONTAINER: &str = "anaya-egress";
pub const CREDPROXY_CONTAINER: &str = "anaya-credproxy";

/// Why a container is an orphan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Labelled with an owner that no longer exists.
    OwnerMissing,
    /// The owner is done and no environment row tracks the container.
    OwnerDone,
    /// Running, owner live, and idle longer than the orphan time limit.
    IdleTtl,
    /// An `anaya-` container with no owner label and no environment, older than the limit.
    Unlabelled,
    /// An agent lane whose session isn't live, older than the limit.
    LaneDead,
}

impl Reason {
    pub fn label(self) -> &'static str {
        match self {
            Self::OwnerMissing => "Owner gone",
            Self::OwnerDone => "Owner finished",
            Self::IdleTtl => "Idle too long",
            Self::Unlabelled => "No owner label",
            Self::LaneDead => "Lane session ended",
        }
    }
}

/// Whether the campaign or repository an environment works for is still around.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerState {
    Live,
    /// Finished: a terminal campaign, or a repository turned off, archived or disabled.
    Done,
    Missing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Orphan {
    pub container: Container,
    pub reason: Reason,
    /// Set when a known environment owns the container: act through it, never by raw removal.
    pub environment_id: Option<u64>,
}

/// What the scan needs to know about an environment row.
#[derive(Debug, Clone, PartialEq)]
pub struct Tracked {
    pub id: u64,
    pub scope: String,
    pub state: EnvState,
    pub last_exec_at: Option<Timestamp>,
}

impl From<&RunnerEnvironment> for Tracked {
    fn from(env: &RunnerEnvironment) -> Self {
        Self {
            id: env.id,
            scope: env.scope(),
            state: env.state,
            last_exec_at: env.last_exec_at,
        }
    }
}

/// What the scan needs besides the containers.
pub struct World<'a> {
    /// Environments by project.
    pub environments: &'a HashMap<String, Tracked>,
    /// Owner state by scope (`c22`, `r7`).
    pub owners: &'a HashMap<String, OwnerState>,
    /// Agent sessions still live.
    pub live_sessions: &'a HashSet<u64>,
    pub now: Timestamp,
    pub ttl_hours: i64,
}

/// Only containers with an Anaya owner label or name prefix are ever considered.
pub fn is_ours(container: &Container) -> bool {
    container.label("anaya.campaign").is_some()
        || container.label("anaya.repository").is_some()
        || container.name.starts_with("anaya-")
}

/// The egress and credential proxies: never orphans, labelled or not.
pub fn is_infrastructure(container: &Container) -> bool {
    matches!(container.label("anaya.role"), Some(EGRESS_ROLE | CREDPROXY_ROLE))
        || container.name == EGRESS_CONTAINER
        || container.name == CREDPROXY_CONTAINER
}

fn id_label(container: &Container, key: &str) -> Option<u64> {
    container.label(key)?.parse().ok().filter(|id| *id > 0)
}

/// The scope a container's labels name, campaign first.
pub fn label_scope(container: &Container) -> Option<String> {
    id_label(container, "anaya.campaign")
        .map(|id| format!("c{id}"))
        .or_else(|| id_label(container, "anaya.repository").map(|id| format!("r{id}")))
}

pub fn scan(containers: &[Container], world: &World) -> Vec<Orphan> {
    let cutoff = world.now - world.ttl_hours.max(1).hours();
    let older = |born: Option<Timestamp>| born.is_some_and(|born| born < cutoff);
    let mut out = Vec::new();
    for container in containers
        .iter()
        .filter(|container| is_ours(container) && !is_infrastructure(container))
    {
        let env = container.project().and_then(|project| world.environments.get(project));
        if env.is_some_and(|env| env.state.is_hands_off()) {
            continue;
        }
        let managed = env.filter(|env| matches!(env.state, EnvState::Ready | EnvState::Stopped | EnvState::Failed));
        let orphan = |reason, env: Option<&Tracked>| Orphan {
            container: container.clone(),
            reason,
            environment_id: env.map(|env| env.id),
        };

        if container.label("anaya.role") == Some("lane") {
            if id_label(container, "anaya.session").is_some_and(|id| world.live_sessions.contains(&id)) {
                continue;
            }
            match label_scope(container).map(|scope| world.owners.get(&scope).copied()) {
                Some(None | Some(OwnerState::Missing)) => out.push(orphan(Reason::OwnerMissing, None)),
                Some(Some(OwnerState::Done)) => out.push(orphan(Reason::OwnerDone, None)),
                _ if older(container.born()) => out.push(orphan(Reason::LaneDead, None)),
                _ => {}
            }
            continue;
        }

        let scope = env.map(|env| env.scope.clone()).or_else(|| label_scope(container));
        let Some(scope) = scope else {
            if env.is_none() && older(container.born()) {
                out.push(orphan(Reason::Unlabelled, None));
            }
            continue;
        };
        match world.owners.get(&scope).copied().unwrap_or(OwnerState::Missing) {
            OwnerState::Missing => {
                out.push(orphan(Reason::OwnerMissing, managed));
                continue;
            }
            OwnerState::Done => {
                if managed.is_none() {
                    out.push(orphan(Reason::OwnerDone, None));
                }
                continue;
            }
            OwnerState::Live => {}
        }
        if env.is_some_and(|env| env.state == EnvState::Failed) {
            continue;
        }
        let idle_since = [env.and_then(|env| env.last_exec_at), container.born()]
            .into_iter()
            .flatten()
            .max();
        if container.running() && older(idle_since) {
            out.push(orphan(Reason::IdleTtl, managed));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn now() -> Timestamp {
        Timestamp::from_second(1_800_000_000).unwrap()
    }

    fn hours_ago(hours: i64) -> Option<Timestamp> {
        Some(now() - hours.hours())
    }

    fn container(name: &str, labels: &[(&str, &str)], running: bool, age: i64) -> Container {
        Container {
            id: format!("id-{name}"),
            name: name.into(),
            status: if running { "running" } else { "exited" }.into(),
            labels: labels
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
            started_at: hours_ago(age),
            ..Default::default()
        }
    }

    fn app(project: &str, repository: &str, running: bool, age: i64) -> Container {
        container(
            &format!("{project}_app_1"),
            &[("io.podman.compose.project", project), ("anaya.repository", repository)],
            running,
            age,
        )
    }

    fn env(id: u64, project: &str, repository_id: u64, state: EnvState) -> (String, Tracked) {
        let tracked = Tracked {
            id,
            scope: format!("r{repository_id}"),
            state,
            last_exec_at: None,
        };
        (project.to_owned(), tracked)
    }

    fn scan_with(
        containers: &[Container],
        envs: Vec<(String, Tracked)>,
        owners: &[(&str, OwnerState)],
        sessions: &[u64],
    ) -> Vec<(String, Reason, Option<u64>)> {
        let environments = envs.into_iter().collect();
        let owners = owners
            .iter()
            .map(|(scope, state)| (scope.to_string(), *state))
            .collect();
        let live_sessions = sessions.iter().copied().collect();
        let world = World {
            environments: &environments,
            owners: &owners,
            live_sessions: &live_sessions,
            now: now(),
            ttl_hours: 24,
        };
        scan(containers, &world)
            .into_iter()
            .map(|orphan| (orphan.container.name, orphan.reason, orphan.environment_id))
            .collect()
    }

    #[test]
    fn leaves_foreign_containers_and_infrastructure_alone() {
        let containers = [
            container("postgres", &[], true, 500),
            container("anaya-egress", &[], true, 500),
            container(
                "proxy",
                &[("anaya.role", "credproxy"), ("anaya.repository", "9")],
                true,
                500,
            ),
        ];
        assert!(scan_with(&containers, vec![], &[], &[]).is_empty());
    }

    #[test]
    fn missing_owner_is_an_orphan_and_keeps_its_environment() {
        let containers = [app("anaya-r7-api", "7", true, 1), app("anaya-r8-web", "8", true, 1)];
        let found = scan_with(&containers, vec![env(3, "anaya-r7-api", 7, EnvState::Ready)], &[], &[]);
        assert_eq!(
            found,
            vec![
                ("anaya-r7-api_app_1".into(), Reason::OwnerMissing, Some(3)),
                ("anaya-r8-web_app_1".into(), Reason::OwnerMissing, None),
            ]
        );
    }

    #[test]
    fn done_owner_flags_only_untracked_containers() {
        let containers = [app("anaya-r7-api", "7", true, 1), app("anaya-r7-old", "7", false, 1)];
        let found = scan_with(
            &containers,
            vec![env(3, "anaya-r7-api", 7, EnvState::Ready)],
            &[("r7", OwnerState::Done)],
            &[],
        );
        assert_eq!(found, vec![("anaya-r7-old_app_1".into(), Reason::OwnerDone, None)]);
    }

    #[test]
    fn hands_off_and_failed_environments_are_never_touched() {
        let containers = [
            app("anaya-r1-a", "1", true, 100),
            app("anaya-r2-b", "2", true, 100),
            app("anaya-r3-c", "3", true, 100),
        ];
        let envs = vec![
            env(1, "anaya-r1-a", 1, EnvState::Provisioning),
            env(2, "anaya-r2-b", 2, EnvState::Repairing),
            env(3, "anaya-r3-c", 3, EnvState::Failed),
        ];
        let owners = [
            ("r1", OwnerState::Missing),
            ("r2", OwnerState::Missing),
            ("r3", OwnerState::Live),
        ];
        assert!(scan_with(&containers, envs, &owners, &[]).is_empty());
    }

    #[test]
    fn live_owner_only_loses_long_idle_running_containers() {
        let mut recent = env(2, "anaya-r2-b", 2, EnvState::Ready);
        recent.1.last_exec_at = hours_ago(1);
        let containers = [
            app("anaya-r1-a", "1", true, 30),
            app("anaya-r2-b", "2", true, 30),
            app("anaya-r3-c", "3", false, 30),
            app("anaya-r4-d", "4", true, 2),
        ];
        let envs = vec![env(1, "anaya-r1-a", 1, EnvState::Ready), recent];
        let owners = [
            ("r1", OwnerState::Live),
            ("r2", OwnerState::Live),
            ("r3", OwnerState::Live),
            ("r4", OwnerState::Live),
        ];
        assert_eq!(
            scan_with(&containers, envs, &owners, &[]),
            vec![("anaya-r1-a_app_1".into(), Reason::IdleTtl, Some(1))]
        );
    }

    #[test]
    fn unlabelled_anaya_containers_go_after_the_time_limit() {
        let containers = [
            container("anaya-stray", &[], true, 30),
            container("anaya-fresh", &[], true, 1),
        ];
        assert_eq!(
            scan_with(&containers, vec![], &[], &[]),
            vec![("anaya-stray".into(), Reason::Unlabelled, None)]
        );
    }

    #[test]
    fn lanes_live_while_their_session_does() {
        let lane = |name: &str, session: &str, age| {
            container(
                name,
                &[
                    ("anaya.role", "lane"),
                    ("anaya.campaign", "5"),
                    ("anaya.session", session),
                ],
                true,
                age,
            )
        };
        let containers = [
            lane("anaya-lane-1", "11", 30),
            lane("anaya-lane-2", "12", 30),
            lane("anaya-lane-3", "13", 1),
        ];
        assert_eq!(
            scan_with(&containers, vec![], &[("c5", OwnerState::Live)], &[11]),
            vec![("anaya-lane-2".into(), Reason::LaneDead, None)]
        );
    }

    #[test]
    fn campaign_labels_win_over_repository_labels() {
        let both = container("x", &[("anaya.campaign", "4"), ("anaya.repository", "9")], true, 1);
        assert_eq!(label_scope(&both).as_deref(), Some("c4"));
        assert_eq!(
            label_scope(&container("y", &[("anaya.repository", "0")], true, 1)),
            None
        );
    }
}
