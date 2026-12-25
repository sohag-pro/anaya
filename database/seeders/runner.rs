//! Sample Runner data for development and screenshots: `anaya db:seed runner`. Fictional
//! environments on the first repositories (seed `repositories` first), their recent runs, a
//! telemetry snapshot and a reap summary. Nothing is sent to a runner host.

use std::collections::BTreeMap;

use laravel::cache;
use laravel::db::{Json, seeder};
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{EnvState, RecipeSource, Repository, RunOutcome, RunnerEnvironment, RunnerRun, repo_key};
use crate::runner::engine::{Container, Disk, Health};
use crate::runner::orphans::Reason;
use crate::runner::reaper::{LAST_REAP, Summary};
use crate::runner::recipe::Recipe;
use crate::runner::telemetry::{ContainerRow, KEY, Snapshot};
use crate::runner::{project_name, slot_dir};

const DOCKERFILE: &str =
    "FROM docker.io/library/php:8.3-cli-bookworm\nRUN docker-php-ext-install pdo_mysql bcmath\nWORKDIR /work\n";
const COMPOSE: &str = "services:\n  app:\n    build: {context: ., dockerfile: Dockerfile}\n  mysql:\n    image: docker.io/library/mysql:8.4\n    environment: {MYSQL_DATABASE: anaya, MYSQL_USER: anaya, MYSQL_PASSWORD: anaya, MYSQL_ROOT_PASSWORD: anaya}\n";

struct Sample {
    state: EnvState,
    source: RecipeSource,
    error: Option<&'static str>,
    repairs: i32,
    used_minutes_ago: i64,
}

const SAMPLES: &[Sample] = &[
    Sample {
        state: EnvState::Ready,
        source: RecipeSource::Generated,
        error: None,
        repairs: 0,
        used_minutes_ago: 4,
    },
    Sample {
        state: EnvState::Failed,
        source: RecipeSource::Repaired,
        error: Some("Not healthy: app. The repair stopped: The test suite needs a service the recipe can't provide."),
        repairs: 3,
        used_minutes_ago: 300,
    },
    Sample {
        state: EnvState::Stopped,
        source: RecipeSource::Base,
        error: None,
        repairs: 0,
        used_minutes_ago: 90,
    },
];

/// Command, outcome, exit code, duration in ms and output tail.
type SampleRun = (&'static str, RunOutcome, Option<i32>, i64, Option<&'static str>);

const RUNS: &[SampleRun] = &[
    (
        "php artisan test",
        RunOutcome::Passed,
        Some(0),
        48_000,
        Some("Tests:  212 passed (604 assertions)"),
    ),
    (
        "composer install --no-interaction",
        RunOutcome::Passed,
        Some(0),
        21_000,
        None,
    ),
    (
        "php artisan test --filter Billing",
        RunOutcome::Failed,
        Some(1),
        9_500,
        Some("FAILED  Tests\\Feature\\BillingTest > it charges once"),
    ),
    ("npm run build", RunOutcome::Error, None, 0, None),
];

#[seeder]
pub async fn runner() -> laravel::Result<()> {
    let now = Timestamp::now();
    let repositories = Repository::query()
        .order_by(Repository::id)
        .limit(SAMPLES.len() as u64)
        .get()
        .await?;
    let mut envs = Vec::new();
    for (repository, sample) in repositories.iter().zip(SAMPLES) {
        let mut recipe = Recipe::from_text(DOCKERFILE, COMPOSE, "", sample.source);
        recipe.readme = crate::runner::generator::readme(&recipe.toolchain, &recipe.services, sample.source);
        let key = repo_key(&repository.name);
        let project = project_name(&format!("r{}", repository.id), &key);
        let used = now - sample.used_minutes_ago.minutes();
        let mut env = create!(RunnerEnvironment {
            repository_id: repository.id,
            repo_key: key,
            project,
            state: sample.state,
            env_hash: Some(recipe.hash()),
            image: Some(recipe.image_tag()),
            recipe: Some(Json(recipe)),
            last_error: sample.error,
            repair_attempts: sample.repairs,
            checkout: repository.local_path.clone(),
            started_at: Some(used - 2.hours()),
            stopped_at: (sample.state == EnvState::Stopped).then_some(used + 30.minutes()),
            last_exec_at: Some(used),
        })
        .await?;
        let slots = BTreeMap::from([("main".to_owned(), slot_dir(&env, "main"))]);
        laravel::model::update!(env {
            slots: Some(Json(slots)),
        })
        .await?;
        envs.push(env);
    }
    if let Some(env) = envs.first() {
        for (index, (command, outcome, exit_code, duration_ms, tail)) in RUNS.iter().enumerate() {
            let started = now - (index as i64 * 25 + 4).minutes();
            create!(RunnerRun {
                environment_id: env.id,
                repository_id: env.repository_id,
                slot: "main",
                command: *command,
                purpose: if index == 2 { "campaign:12" } else { "manual" },
                outcome: *outcome,
                exit_code: *exit_code,
                duration_ms: Some(*duration_ms),
                output_tail: tail.map(str::to_owned),
                error: (*outcome == RunOutcome::Error)
                    .then(|| "The runner timed out: ssh took longer than 930s".to_owned()),
                finished_at: Some(started + 1.minutes()),
                created_at: started,
            })
            .await?;
        }
    }

    let mut containers = Vec::new();
    if let Some(env) = envs.first() {
        for (service, mem) in [("app", 412_000_000u64), ("mysql", 388_000_000)] {
            containers.push(row(
                &format!("{}_{service}_1", env.project),
                Some(&env.project),
                service,
                Some(env.id),
                None,
                mem,
            ));
        }
    }
    containers.push(row(
        "anaya-r999-old-site_app_1",
        Some("anaya-r999-old-site"),
        "app",
        None,
        Some(Reason::OwnerMissing),
        96_000_000,
    ));
    let snapshot = Snapshot {
        at: now,
        health: Health {
            reachable: true,
            podman_version: Some("4.9.3".into()),
            cpu_pct: Some(23.5),
            mem_used: Some(3_100_000_000),
            mem_total: Some(16_000_000_000),
            disk_used: Some(61_000_000_000),
            disk_total: Some(200_000_000_000),
            running: containers.len() as u64,
            error: None,
        },
        disk: Some(Disk {
            used: 61_000_000_000,
            total: 200_000_000_000,
            pct: 31,
        }),
        containers,
        error: None,
    };
    cache::put(KEY, &snapshot, 1.days()).await?;
    let summary = Summary {
        at: Some(now - 6.minutes()),
        reachable: true,
        idle_stopped: envs.get(2).map(|env| vec![env.project.clone()]).unwrap_or_default(),
        images_removed: vec!["localhost/anaya-env:5f0c2b7a9d13e844".into()],
        disk_pct: Some(31),
        ..Summary::default()
    };
    cache::put(LAST_REAP, &summary, 7.days()).await?;
    Ok(())
}

fn row(
    name: &str,
    project: Option<&str>,
    service: &str,
    env: Option<u64>,
    orphan: Option<Reason>,
    mem: u64,
) -> ContainerRow {
    let container = Container {
        name: name.into(),
        status: "running".into(),
        status_text: "Up 2 hours (healthy)".into(),
        ..Container::default()
    };
    ContainerRow {
        id: format!("{name}-0000"),
        name: name.into(),
        image: if service == "app" {
            "localhost/anaya-env:9beefca5aee6566e".into()
        } else {
            format!("docker.io/library/{service}:8.4")
        },
        status: container.status.clone(),
        health: container.health().map(str::to_owned),
        project: project.map(str::to_owned),
        service: Some(service.into()),
        cpu: Some(if service == "app" { 4.2 } else { 1.1 }),
        mem: Some(mem),
        environment_id: env,
        orphan,
    }
}
