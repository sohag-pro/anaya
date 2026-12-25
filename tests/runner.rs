mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use app::claude::cli::{Cli, CliRun, FakeCli, result_json};
use app::models::{
    EnvState, RecipeSource, RepoSource, Repository, RunOutcome, RunnerEnvironment, RunnerRun, Visibility,
};
use app::runner::engine::{Container, Engine, ExecResult, Image};
use app::runner::fake::FakeEngine;
use app::runner::recipe::{self, Recipe};
use app::runner::{self, Command, RunnerError, anaya_override, reaper, telemetry, toolchain, validator};
use laravel::cache;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use support::*;

// ---- The recipe allowlist, ported case for case from the first app's tests. ----

fn svc(yaml: &str) -> String {
    format!("services:\n  app:\n    build: .\n  db:\n    image: docker.io/library/mysql:8.4\n{yaml}")
}

fn app_only(yaml: &str) -> String {
    format!("services:\n  app:\n{yaml}")
}

#[test]
fn the_validator_rejects_each_forbidden_compose_key() {
    let cases: Vec<(String, &str)> = vec![
        (svc("    privileged: true\n"), "service `db`: `privileged"),
        (svc("    network_mode: host\n"), "service `db`: `network_mode"),
        (svc("    pid: host\n"), "service `db`: `pid"),
        (svc("    ipc: host\n"), "service `db`: `ipc"),
        (svc("    ports: ['3306:3306']\n"), "service `db`: `ports"),
        (svc("    volumes: ['/etc:/x']\n"), "service `db`: bind mount `/etc`"),
        (
            svc("    volumes: ['../secrets:/x']\n"),
            "service `db`: bind mount `../secrets`",
        ),
        (svc("    volumes: ['./data:/x']\n"), "service `db`: bind mount `./data`"),
        (
            svc("    volumes:\n      - {type: bind, source: /var/run, target: /x}\n"),
            "service `db`: `bind` mount",
        ),
        (
            svc("    volumes:\n      - {type: \"${T:-bind}\", source: /etc, target: /x}\n"),
            "service `db`: `volumes` must not use",
        ),
        (
            svc("    command: \"${CMD:-sh}\"\n"),
            "service `db`: `command` must not use",
        ),
        (svc("    uts: host\n"), "service `db`: `uts"),
        (svc("    cgroup: host\n"), "service `db`: `cgroup"),
        (svc("    network_mode: [host]\n"), "service `db`: `network_mode"),
        (svc("    sysctls: {net.ipv4.ip_forward: 1}\n"), "service `db`: `sysctls"),
        (
            svc("    extends: {file: /etc/compose.yml, service: x}\n"),
            "service `db`: `extends",
        ),
        (svc("    user: {}\n"), "service `db`: `user` must be a scalar"),
        (svc("    command: {a: b}\n"), "service `db`: `command` must be a list"),
        (
            app_only("    build: https://github.com/x/y.git\n"),
            "service `app`: `build` must be `.`",
        ),
        (
            app_only("    build: {context: 'git@github.com:x/y', dockerfile: Dockerfile}\n"),
            "service `app`: `build` must be `.`",
        ),
        (
            app_only("    build: {context: ., dockerfile: Dockerfile, network: host}\n"),
            "service `app`: `build.network",
        ),
        (
            svc(
                "  evil:\n    image: '--volume=/:/host'\n    command: [docker.io/library/alpine, cat, /host/etc/shadow]\n",
            ),
            "service `evil`: `image --volume=/:/host` must be a fully-qualified image",
        ),
        (
            svc("  evil:\n    image: '--privileged'\n    command: [docker.io/library/alpine, sh]\n"),
            "service `evil`: `image --privileged`",
        ),
        (
            svc("  evil:\n    image: alpine:3\n"),
            "service `evil`: `image alpine:3`",
        ),
        (
            svc("  evil:\n    image: evil.example.com/x:1\n"),
            "service `evil`: `image evil.example.com/x:1`",
        ),
        (
            svc("  evil:\n    image: localhost/anaya-env:abc\n"),
            "service `evil`: `image localhost/anaya-env:abc`",
        ),
        (
            svc("  evil:\n    command: [sh]\n"),
            "service `evil`: a fully-qualified `image` is required",
        ),
        (
            svc("  evil:\n    build: {context: ., dockerfile: README.md}\n"),
            "service `evil`: `build` is only allowed on the `app` service",
        ),
        (
            svc("  evil:\n    build: .\n"),
            "service `evil`: `build` is only allowed on the `app` service",
        ),
        (
            app_only("    build: {context: ., dockerfile: Other}\n"),
            "service `app`: `build` must be `.`",
        ),
        (
            app_only("    build: {context: .}\n"),
            "service `app`: `build` must be `.`",
        ),
        (
            app_only("    build: {context: ., dockerfile: Dockerfile, target: '--x'}\n"),
            "service `app`: `build.target`",
        ),
        (
            svc("    labels: {io.podman.compose.project: anaya-c5-main}\n"),
            "service `db`: label `io.podman.compose.project`",
        ),
        (
            svc("    labels: ['com.docker.compose.project=anaya-c5-main']\n"),
            "service `db`: label `com.docker.compose.project`",
        ),
        (
            svc("    labels: {anaya.campaign: '5'}\n"),
            "service `db`: label `anaya.campaign`",
        ),
        (
            svc("volumes:\n  v:\n    labels: {anaya.repo: x}\n"),
            "volume `v`: label `anaya.repo`",
        ),
        (
            svc("    environment: ['${X}=y']\n"),
            "service `db`: `environment` key `${X}`",
        ),
        (
            svc("    environment: ['A B=y']\n"),
            "service `db`: `environment` key `A B`",
        ),
        (
            svc("    environment: {'1X': y}\n"),
            "service `db`: `environment` key `1X`",
        ),
        (
            svc("    env_file: ../.env\n"),
            "service `db`: `env_file` must stay inside",
        ),
        (
            svc("    env_file: [{path: /etc/passwd}]\n"),
            "service `db`: `env_file` must stay inside",
        ),
        (svc("x-podman:\n  in_pod: false\n"), "top-level `x-podman`"),
        (svc("include:\n  - /etc/compose.yml\n"), "top-level `include`"),
        (svc("secrets:\n  s: {file: /etc/shadow}\n"), "top-level `secrets`"),
        (svc("    cap_add: [SYS_ADMIN]\n"), "service `db`: `cap_add"),
        (svc("    devices: ['/dev/kvm:/dev/kvm']\n"), "service `db`: `devices"),
        (
            svc("    security_opt: ['seccomp=unconfined']\n"),
            "service `db`: `security_opt",
        ),
        (svc("    container_name: fixed\n"), "service `db`: `container_name"),
        (
            svc("    extra_hosts: ['host:10.0.0.5']\n"),
            "service `db`: `extra_hosts",
        ),
        (svc("    volumes_from: [app]\n"), "service `db`: `volumes_from"),
        (svc("    userns_mode: host\n"), "service `db`: `userns_mode"),
        (svc("    cgroup_parent: /x\n"), "service `db`: `cgroup_parent"),
        (app_only("    build: ../..\n"), "service `app`: `build` must be `.`"),
        (svc("    networks: [other]\n"), "service `db`: `networks"),
        (
            svc("networks:\n  default:\n    name: anaya-c5-main\n    external: true\n"),
            "network `default`",
        ),
        (
            svc("volumes:\n  v:\n    driver_opts: {type: none, o: bind, device: /etc}\n"),
            "volume `v`",
        ),
    ];
    for (compose, needle) in cases {
        match validator::check_compose(&compose) {
            Ok(()) => panic!("expected a refusal naming {needle}"),
            Err(message) => assert!(message.contains(needle), "{message:?} should contain {needle:?}"),
        }
    }
}

#[test]
fn the_validator_accepts_named_volumes_and_requires_app() {
    let compose = "version: '3.8'\nservices:\n  app:\n    build: {context: ., dockerfile: Dockerfile, args: {UID: 1000}}\n    labels: {team.owner: core}\n    volumes: ['cache:/root/.cache', '/tmp/anon', {type: volume, source: data, target: /d}]\n    environment: {HOME_DIR: '${HOME:-/root}', DB_HOST: mysql}\n    depends_on: {db: {condition: service_healthy}}\n    ulimits: {nofile: {soft: 1024, hard: 2048}}\n    expose: [8000]\n  db:\n    image: docker.io/library/mysql:8.4\n    healthcheck: {test: ['CMD-SHELL', 'mysqladmin ping -p$$MYSQL_ROOT_PASSWORD'], retries: 5}\nvolumes:\n  cache:\n  data: {}\nnetworks:\n  default:\n";
    assert_eq!(validator::check_compose(compose), Ok(()));
    let missing = validator::check_compose("services:\n  web:\n    image: x\n").unwrap_err();
    assert!(missing.contains("`app` service"), "{missing}");
}

#[test]
fn the_dockerfile_gate_rejects_unsafe_instructions() {
    let base = "FROM docker.io/library/php:8.3-cli-bookworm\n";
    let cases: Vec<(String, &str)> = vec![
        (
            format!("{base}RUN --network=host curl http://10.0.0.5\n"),
            "RUN --network=host",
        ),
        (format!("{base}run --NETWORK=none true\n"), "RUN --NETWORK=none"),
        (
            format!("{base}RUN \\\n    --security=insecure \\\n    true\n"),
            "RUN --security=insecure",
        ),
        (
            format!("{base}RUN --mount=type=bind,target=/host true\n"),
            "type `bind`",
        ),
        (format!("{base}RUN --mount=target=/host true\n"), "type `bind`"),
        (
            format!("{base}RUN --mount=type=secret,target=/x true\n"),
            "type `secret`",
        ),
        (format!("{base}ADD http://example.com/x /x\n"), "public https://"),
        (format!("{base}ADD https://10.0.0.5/x /x\n"), "public https://"),
        (format!("{base}ADD https://[::1]/x /x\n"), "public https://"),
        (format!("{base}ADD https://localhost/x /x\n"), "public https://"),
        (format!("{base}add https://nas.lan/x /x\n"), "public https://"),
        (format!("{base}ADD https://printer.local/x /x\n"), "public https://"),
        (
            format!("{base}ADD [\"https://metadata.google.internal/x\", \"/x\"]\n"),
            "public https://",
        ),
        (format!("{base}ADD https://u:p@example.com/x /x\n"), "public https://"),
        (format!("{base}ADD git@github.com:x/y.git /y\n"), "public https://"),
        (
            format!("{base}ARG U=http://10.0.0.1/x\nADD ${{U}} /x\n"),
            "must not use",
        ),
        ("FROM php:8.3-cli\n".to_owned(), "fully-qualified"),
        ("FROM evil.example.com/php:8.3\n".to_owned(), "fully-qualified"),
        (
            "ARG B=docker.io/library/php\nFROM ${B}:8.3\n".to_owned(),
            "fully-qualified",
        ),
        (
            format!("{base}COPY --from=composer:2 /usr/bin/composer /usr/bin/composer\n"),
            "fully-qualified",
        ),
        (format!("{base}ONBUILD RUN --network=host true\n"), "`ONBUILD`"),
        (format!("# escape=`\n{base}"), "`escape` parser directive"),
        (
            format!("# syntax=evil.example.com/frontend\n{base}"),
            "`syntax` parser directive",
        ),
        ("RUN true\n".to_owned(), "no `FROM`"),
        (
            format!("{base}RUN --mount=type=cache,type=bind,from=docker.io/evil/img,source=x,target=/h ls /h\n"),
            "option `type` is repeated",
        ),
        (
            format!("{base}RUN --mount=type=cache,from=docker.io/evil/img,target=/h ls /h\n"),
            "option `from` is not allowed",
        ),
        (
            format!("{base}RUN --mount=type=cache,source=/,target=/h ls /h\n"),
            "option `source` is not allowed",
        ),
        (
            format!("{base}RUN --mount=type=cache,src=/,target=/h ls /h\n"),
            "option `src` is not allowed",
        ),
        (
            format!("{base}RUN --mount=type=cache,id=apt,target=/var/cache/apt true\n"),
            "option `id` is not allowed",
        ),
        (
            format!("{base}RUN --mount=type=cache,target=/a,target=/b true\n"),
            "option `target` is repeated",
        ),
        (
            "FROM docker.io/library/alpine:3\nCOPY --from= /etc /x\n".to_owned(),
            "fully-qualified",
        ),
    ];
    for (dockerfile, needle) in cases {
        match validator::check_dockerfile(&dockerfile) {
            Ok(_) => panic!("expected a refusal naming {needle} for {dockerfile:?}"),
            Err(message) => assert!(message.contains(needle), "{message:?} should contain {needle:?}"),
        }
    }
}

#[test]
fn the_dockerfile_gate_accepts_stages_cache_mounts_and_public_https() {
    let dockerfile = "# comment\nFROM --platform=linux/amd64 docker.io/library/node:22-bookworm AS assets\nRUN --mount=type=cache,target=/root/.npm npm ci\nFROM ghcr.io/acme/php:8.3 AS app\nCOPY --from=assets /app/public /work/public\nCOPY --from=docker.io/library/composer:2 /usr/bin/composer /usr/bin/composer\nADD --chmod=0755 https://github.com/x/y/releases/download/1.0/tool /usr/local/bin/tool\nRUN set -eux; \\\n    echo done\nFROM app\nWORKDIR /work\n";
    assert!(validator::check_dockerfile(dockerfile).is_ok());
}

#[test]
fn a_build_target_must_be_a_dockerfile_stage() {
    let compose = "services:\n  app:\n    build: {context: ., dockerfile: Dockerfile, target: dev}\n";
    let good = Recipe::from_text(
        "FROM docker.io/library/php:8.3-cli AS dev\nRUN --mount=type=cache,target=/tmp/c,sharing=locked true\n",
        compose,
        "",
        RecipeSource::Base,
    );
    assert_eq!(validator::check_recipe(&good), Ok(()));
    let bad = Recipe::from_text(
        "FROM docker.io/library/php:8.3-cli AS prod\n",
        compose,
        "",
        RecipeSource::Base,
    );
    let message = validator::check_recipe(&bad).unwrap_err();
    assert!(message.contains("`build.target` `dev` is not a stage"), "{message}");
}

#[test]
fn the_app_may_use_its_own_image_tag_and_services_may_pass_flags() {
    let compose = "services:\n  app:\n    image: localhost/anaya-env:9beefca5aee6566e\n    build: .\n  db:\n    image: docker.io/library/redis:7-alpine\n    command: ['redis-server', '--appendonly', 'yes']\n  mysql:\n    image: docker.io/library/mysql:8.4\n    command: '--default-authentication-plugin=mysql_native_password'\n";
    assert_eq!(validator::check_compose(compose), Ok(()));
}

#[test]
fn the_hash_changes_only_with_the_dockerfile_or_compose_file() {
    let a = Recipe::from_text("FROM x", "services: {}\n", "readme one", RecipeSource::Base);
    let same = Recipe::from_text("FROM x", "services: {}\n", "readme two", RecipeSource::Generated);
    assert_eq!(a.hash(), same.hash());
    assert_ne!(
        a.hash(),
        Recipe::from_text("FROM y", "services: {}\n", "", RecipeSource::Base).hash()
    );
    assert_ne!(
        a.hash(),
        Recipe::from_text("FROM x", "services: {a: {}}\n", "", RecipeSource::Base).hash()
    );
    assert_eq!(a.image_tag(), format!("localhost/anaya-env:{}", &a.hash()[..16]));
}

#[test]
fn the_override_mounts_one_work_root_and_pins_the_network() {
    let dir = checkout("override", r#"{"require": {"php": "^8.3"}}"#);
    let recipe = recipe::resolve(&dir).unwrap();
    let owner = anaya_override::Owner {
        campaign_id: None,
        repository_id: 7,
        repo_key: "example-app",
    };
    let yaml = anaya_override::render(
        &owner,
        "anaya-r7-example-app",
        "/srv/runner/work/r7/example-app",
        &recipe,
    )
    .unwrap();
    let doc: serde_yaml::Value = serde_yaml::from_str(&yaml).unwrap();
    assert_eq!(
        doc["networks"]["default"]["name"].as_str(),
        Some("anaya-r7-example-app")
    );
    assert_eq!(doc["networks"]["default"]["external"].as_bool(), Some(true));
    let app = &doc["services"]["app"];
    assert_eq!(app["image"].as_str(), Some(recipe.image_tag().as_str()));
    assert_eq!(
        app["volumes"][0].as_str(),
        Some("/srv/runner/work/r7/example-app:/work")
    );
    assert_eq!(app["labels"]["anaya.repository"].as_str(), Some("7"));
    assert_eq!(app["labels"]["anaya.role"].as_str(), Some("app"));
    assert_eq!(app["labels"]["anaya.env_hash"].as_str(), Some(recipe.hash().as_str()));
    assert_eq!(app["mem_limit"].as_str(), Some("2g"));
    assert!(
        anaya_override::render(&owner, "anaya-r7-example-app", "/srv/runner/../etc", &recipe).is_err(),
        "an unsafe work root is refused"
    );
    let _ = std::fs::remove_dir_all(dir);
}

// ---- Environments on a fake runner. ----

fn on() -> Application {
    app::testing::configure()
        .with_env("RUNNER_ENABLED", "true")
        .with_env("RUNNER_HOST", "runner.example.test")
        .with_env("RUNNER_KEY", "/keys/runner-test")
        .with_env("RUNNER_MAX_RUNNING", "1")
        .with_env("ANTHROPIC_API_KEY", "test-api-key")
        .create()
}

fn engine(app: &Application) -> Arc<FakeEngine> {
    let fake = Arc::new(FakeEngine::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn Engine>);
    fake
}

fn claude(app: &Application) -> Arc<FakeCli> {
    let fake = Arc::new(FakeCli::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn Cli>);
    fake
}

/// A checkout folder with a composer.json, so the generator makes a PHP recipe.
fn checkout(name: &str, composer: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "anaya-runner-{name}-{}-{}",
        std::process::id(),
        laravel::str::random(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("composer.json"), composer).unwrap();
    std::fs::write(dir.join(".env.example"), "APP_KEY=\nDB_PASSWORD=secret\n").unwrap();
    dir
}

async fn repository(name: &str, dir: &Path) -> laravel::Result<Repository> {
    create!(Repository {
        owner: "example",
        name: name,
        default_branch: "main",
        visibility: Some(Visibility::Private),
        archived: false,
        disabled: false,
        can_push: true,
        enabled: true,
        auto_review: false,
        local_path: Some(dir.to_string_lossy().into_owned()),
        source: RepoSource::Github,
    })
    .await
}

async fn ready(name: &str) -> laravel::Result<(Repository, RunnerEnvironment, PathBuf)> {
    let dir = checkout(name, r#"{"require": {"php": "^8.3"}}"#);
    let repository = repository(name, &dir).await?;
    let env = runner::environment_for(None, &repository).await?;
    let env = runner::arm(&env, None).await?.unwrap();
    let env = RunnerEnvironment::find_or_fail(env.id).await?;
    Ok((repository, env, dir))
}

#[laravel::test]
async fn everything_is_refused_while_the_runner_is_off(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let dir = checkout("off", "{}");
    let repository = repository("off-app", &dir).await?;
    let env = runner::environment_for(None, &repository).await?;
    assert_eq!(env.project, format!("anaya-r{}-off-app", repository.id));
    assert_eq!(runner::arm(&env, None).await?.unwrap_err(), RunnerError::Disabled);
    assert_eq!(runner::acquire(&env).await?.unwrap_err(), RunnerError::Disabled);
    assert_eq!(runner::stop(&env).await?.unwrap_err(), RunnerError::Disabled);
    let summary = reaper::reap().await?;
    assert!(!summary.reachable);
    assert!(
        fake.calls().is_empty(),
        "nothing is sent to the runner: {:?}",
        fake.calls()
    );
    Ok(())
}

#[laravel::test(app = on)]
async fn arming_builds_the_environment_on_the_runner(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let (repository, env, _dir) = ready("example-app").await?;
    let project = format!("anaya-r{}-example-app", repository.id);
    assert_eq!(env.state, EnvState::Ready);
    assert_eq!(env.project, project);
    let recipe = env.built_recipe().unwrap();
    assert_eq!(recipe.source, RecipeSource::Generated);
    assert_eq!(env.env_hash.as_deref(), Some(recipe.hash().as_str()));
    assert_eq!(env.image.as_deref(), Some(recipe.image_tag().as_str()));
    assert_eq!(
        env.slot_map().get("main").map(String::as_str),
        Some(format!("/srv/runner/work/r{}/example-app/main", repository.id).as_str())
    );

    let calls = fake.calls();
    let position = |prefix: &str| {
        calls
            .iter()
            .position(|call| call.starts_with(prefix))
            .unwrap_or(usize::MAX)
    };
    assert!(position("firewall") < position("network"));
    assert!(position("network") < position(&format!("write_files /srv/runner/env/{project}")));
    assert!(position("write_files") < position("sync_up"));
    assert!(position("sync_up") < position(&format!("compose {project} up -d --build")));
    let files = fake.files(&format!("/srv/runner/env/{project}"));
    assert!(files.contains_key("Dockerfile") && files.contains_key("compose.yml"));
    assert!(files["anaya.override.yml"].contains("anaya.repository"));
    Ok(())
}

#[laravel::test(app = on)]
async fn a_command_runs_in_app_and_is_recorded(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let (_repository, env, dir) = ready("tests-app").await?;
    let local = dir.to_string_lossy().into_owned();

    let run = runner::run(&env, &Command::new("main", &local, ["php", "artisan", "test"]))
        .await?
        .unwrap();
    assert_eq!(run.outcome, RunOutcome::Passed);
    assert_eq!(run.command, "php artisan test");
    assert!(
        fake.calls()
            .iter()
            .any(|call| call.starts_with(&format!("exec {} app /work/main php artisan test", env.project)))
    );
    assert!(fake.calls().iter().any(|call| call.starts_with("sync_down")));

    fake.then(Ok(ExecResult::failed(1, "1 test failed")));
    let failed = runner::run(
        &env,
        &Command::new("main", &local, ["php", "artisan", "test"]).read_only(),
    )
    .await?
    .unwrap();
    assert_eq!(failed.outcome, RunOutcome::Failed);
    assert_eq!(failed.exit_code, Some(1));
    assert_eq!(failed.output_tail.as_deref(), Some("1 test failed"));
    assert_eq!(RunnerRun::query().count().await?, 2);

    let refused = runner::run(&env, &Command::new("../x", &local, ["true"])).await?;
    assert!(matches!(refused, Err(RunnerError::Fault(_))));
    Ok(())
}

#[laravel::test(app = on)]
async fn an_offline_runner_fails_the_run_not_the_job(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let (_repository, env, dir) = ready("offline-app").await?;
    fake.go_offline(true);
    let result = runner::run(&env, &Command::new("main", dir.to_string_lossy(), ["true"])).await?;
    assert!(matches!(result, Err(RunnerError::Unreachable(_))));
    let run = RunnerRun::query().first().await?.unwrap();
    assert_eq!(run.outcome, RunOutcome::Error);
    Ok(())
}

#[laravel::test(app = on)]
async fn builds_wait_in_a_queue_past_the_running_limit(app: Application) -> laravel::Result<()> {
    let _fake = engine(&app);
    let (_first_repository, first, _dir) = ready("first-app").await?;
    let (_second_repository, second, _dir) = ready("second-app").await?;
    assert_eq!(first.state, EnvState::Ready);
    assert_eq!(second.state, EnvState::Queued, "RUNNER_MAX_RUNNING is 1");
    assert_eq!(runner::acquire(&second).await?.unwrap_err(), RunnerError::Busy);

    runner::destroy(&first).await?.unwrap();
    assert_eq!(
        RunnerEnvironment::find_or_fail(first.id).await?.state,
        EnvState::Destroyed
    );
    assert_eq!(
        RunnerEnvironment::find_or_fail(second.id).await?.state,
        EnvState::Ready,
        "the queued build is admitted"
    );
    Ok(())
}

#[laravel::test(app = on)]
async fn a_stopped_environment_starts_again_when_acquired(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let (_repository, env, _dir) = ready("stop-app").await?;
    runner::stop(&env).await?.unwrap();
    let stopped = RunnerEnvironment::find_or_fail(env.id).await?;
    assert_eq!(stopped.state, EnvState::Stopped);
    assert!(fake.containers().iter().all(|container| !container.running()));

    let started = runner::acquire(&stopped).await?.unwrap();
    assert_eq!(started.state, EnvState::Ready);
    assert!(fake.containers().iter().all(Container::running));
    assert!(
        fake.calls()
            .iter()
            .filter(|call| call.contains("up -d --build"))
            .count()
            == 1,
        "the image is reused"
    );
    Ok(())
}

#[laravel::test(app = on)]
async fn a_failed_build_is_repaired_and_built_again(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let cli = claude(&app);
    fake.fail_compose(
        "up -d --build",
        ExecResult::failed(1, "configure: error: zip extension missing"),
    );
    let plan = r#"{"diagnosis": "The zip extension is missing.", "dockerfile": "FROM docker.io/library/php:8.3-cli\nRUN docker-php-ext-install zip\n"}"#;
    cli.then(Ok(CliRun::ok(result_json(plan, 0.05))));

    let (_repository, env, _dir) = ready("repair-app").await?;
    assert_eq!(env.state, EnvState::Ready);
    assert_eq!(env.repair_attempts, 1);
    let recipe = env.built_recipe().unwrap();
    assert_eq!(recipe.source, RecipeSource::Repaired);
    assert!(recipe.dockerfile.contains("docker-php-ext-install zip"));
    assert!(env.previous_recipe.is_some());

    let calls = cli.calls();
    assert_eq!(calls.len(), 1);
    let context = calls[0].input.clone().unwrap_or_default();
    assert!(context.contains("zip extension missing"));
    assert!(context.contains("DB_PASSWORD"), "key names are shared");
    assert!(!context.contains("secret"), "values never are");
    Ok(())
}

#[laravel::test(app = on)]
async fn a_repair_that_gives_up_fails_the_environment(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let cli = claude(&app);
    fake.unhealthy("app");
    cli.then(Ok(CliRun::ok(result_json(
        r#"{"diagnosis": "A test fixture is broken.", "give_up": "Not the environment."}"#,
        0.02,
    ))));

    let (_repository, env, _dir) = ready("give-up-app").await?;
    assert_eq!(env.state, EnvState::Failed);
    let error = env.last_error.clone().unwrap();
    assert!(error.contains("Not healthy"), "{error}");
    assert!(error.contains("Not the environment."), "{error}");
    assert_eq!(
        runner::acquire(&env).await?.unwrap_err(),
        RunnerError::NotReady(EnvState::Failed)
    );
    Ok(())
}

#[laravel::test(app = on)]
async fn a_refused_recipe_is_never_built(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let dir = checkout("refused", "{}");
    std::fs::create_dir_all(dir.join(".anaya")).unwrap();
    std::fs::write(dir.join(".anaya/Dockerfile"), "FROM docker.io/library/php:8.3-cli\n").unwrap();
    std::fs::write(
        dir.join(".anaya/compose.yml"),
        "services:\n  app:\n    build: .\n    privileged: true\n",
    )
    .unwrap();
    let repository = repository("refused-app", &dir).await?;
    let env = runner::environment_for(None, &repository).await?;
    let refused = runner::arm(&env, None).await?.unwrap_err();
    assert!(matches!(refused, RunnerError::InvalidRecipe(message) if message.contains("privileged")));
    assert!(fake.calls().is_empty());
    Ok(())
}

#[laravel::test(app = on)]
async fn the_toolchain_guard_rebuilds_for_a_new_php(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let dir = checkout("toolchain", r#"{"require": {"php": "~8.1.0"}}"#);
    let repository = repository("toolchain-app", &dir).await?;
    let env = runner::environment_for(None, &repository).await?;
    runner::arm(&env, None).await?.unwrap();
    let env = RunnerEnvironment::find_or_fail(env.id).await?;
    assert_eq!(env.built_recipe().unwrap().toolchain.php.as_deref(), Some("8.1"));

    assert_eq!(toolchain::guard(&env, &dir).await?, Ok(toolchain::Verdict::Fits));
    std::fs::write(dir.join("composer.json"), r#"{"require": {"php": "^8.3"}}"#).unwrap();
    let verdict = toolchain::guard(&env, &dir).await?.unwrap();
    assert!(matches!(verdict, toolchain::Verdict::Rebuilding(change) if change.php.as_deref() == Some("8.3")));

    let rebuilt = RunnerEnvironment::find_or_fail(env.id).await?;
    assert_eq!(rebuilt.state, EnvState::Ready);
    assert_eq!(rebuilt.built_recipe().unwrap().toolchain.php.as_deref(), Some("8.3"));
    assert_ne!(rebuilt.env_hash, env.env_hash);
    assert!(
        fake.calls().iter().any(|call| call.ends_with(" down")),
        "old containers go first"
    );
    Ok(())
}

// ---- The reaper. ----

fn stray(name: &str, labels: &[(&str, &str)], hours_old: i64) -> Container {
    Container {
        id: format!("{name}-id"),
        name: name.into(),
        image: "docker.io/library/alpine:3".into(),
        status: "running".into(),
        labels: labels.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
        started_at: Some(Timestamp::now() - hours_old.hours()),
        ..Default::default()
    }
}

#[laravel::test(app = on)]
async fn the_reaper_alerts_once_when_the_runner_stays_down(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    fake.go_offline(true);
    let summary = reaper::reap().await?;
    assert!(!summary.reachable);
    assert!(cache::has(reaper::DOWN_SINCE).await?);
    assert!(!cache::has(reaper::DOWN_ALERTED).await?);

    app.travel(11.minutes());
    reaper::reap().await?;
    assert!(cache::has(reaper::DOWN_ALERTED).await?);

    fake.go_offline(false);
    let summary = reaper::reap().await?;
    assert!(summary.reachable);
    assert!(!cache::has(reaper::DOWN_SINCE).await?);
    assert!(!cache::has(reaper::DOWN_ALERTED).await?);
    assert_eq!(reaper::last().await, Some(summary));
    Ok(())
}

#[laravel::test(app = on)]
async fn the_reaper_removes_orphans_and_leaves_foreign_containers(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    fake.add_container(stray("postgres", &[], 500));
    fake.add_container(stray("anaya-egress", &[("anaya.role", "egress")], 500));
    fake.add_container(stray("anaya-r999-gone_app_1", &[("anaya.repository", "999")], 1));
    fake.add_container(stray("anaya-unlabelled", &[], 30));

    let summary = reaper::reap().await?;
    let names: Vec<String> = fake.containers().into_iter().map(|container| container.name).collect();
    assert_eq!(names, vec!["postgres", "anaya-egress"]);
    assert_eq!(summary.orphans.len(), 2, "{:?}", summary.orphans);
    Ok(())
}

#[laravel::test(app = on)]
async fn the_reaper_stops_idle_environments_and_tears_down_turned_off_ones(app: Application) -> laravel::Result<()> {
    let _fake = engine(&app);
    let (mut repository, env, _dir) = ready("idle-app").await?;
    app.travel(31.minutes());
    let summary = reaper::reap().await?;
    assert_eq!(summary.idle_stopped, vec![env.project.clone()]);
    assert_eq!(RunnerEnvironment::find_or_fail(env.id).await?.state, EnvState::Stopped);

    update!(repository { enabled: false }).await?;
    app.travel(31.minutes());
    let summary = reaper::reap().await?;
    assert_eq!(summary.torn_down, vec![env.project.clone()]);
    assert_eq!(
        RunnerEnvironment::find_or_fail(env.id).await?.state,
        EnvState::Destroyed
    );
    Ok(())
}

#[laravel::test(app = on)]
async fn housekeeping_removes_only_stale_unused_images(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let (_repository, env, _dir) = ready("image-app").await?;
    let old = Some(Timestamp::now() - (30 * 24).hours());
    fake.add_image(Image {
        id: "stale".into(),
        tags: vec!["localhost/anaya-env:0123456789abcdef".into()],
        created_at: old,
        containers: 0,
        size: 1,
    });
    fake.add_image(Image {
        id: "other".into(),
        tags: vec!["docker.io/library/mysql:8.4".into()],
        created_at: old,
        containers: 0,
        size: 1,
    });
    let summary = reaper::reap().await?;
    assert_eq!(summary.images_removed, vec!["localhost/anaya-env:0123456789abcdef"]);
    let tags: Vec<String> = fake.images_now().into_iter().flat_map(|image| image.tags).collect();
    assert!(tags.contains(env.image.as_ref().unwrap()), "the image in use stays");
    assert!(tags.contains(&"docker.io/library/mysql:8.4".to_owned()));
    Ok(())
}

#[laravel::test(app = on)]
async fn the_probe_saves_telemetry_with_orphans_marked(app: Application) -> laravel::Result<()> {
    let fake = engine(&app);
    let (_repository, env, _dir) = ready("probe-app").await?;
    fake.add_container(stray("anaya-r999-gone_app_1", &[("anaya.repository", "999")], 1));
    assert_eq!(telemetry::snapshot().await?, None);

    let snapshot = telemetry::probe().await?;
    assert!(snapshot.health.reachable);
    let app_row = snapshot
        .containers
        .iter()
        .find(|row| row.project.as_deref() == Some(env.project.as_str()))
        .unwrap();
    assert_eq!(app_row.environment_id, Some(env.id));
    assert_eq!(app_row.orphan, None);
    let gone = snapshot
        .containers
        .iter()
        .find(|row| row.name == "anaya-r999-gone_app_1")
        .unwrap();
    assert!(gone.orphan.is_some());
    assert_eq!(telemetry::snapshot().await?, Some(snapshot));
    Ok(())
}

#[laravel::test(app = on)]
async fn the_settings_screen_shows_environments_without_reaching_the_runner(app: Application) -> laravel::Result<()> {
    app.get("/settings/runner").await.assert_redirect_to("/login");
    let fake = engine(&app);
    let (repository, env, _dir) = ready("screen-app").await?;
    let user = enrolled_operator().await?;
    let before = fake.calls().len();
    app.get("/settings/runner")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Runner")
        .equals("setup.enabled", true)
        .equals("environments.0.project", env.project.clone())
        .equals("environments.0.state", "ready");
    // The page only queued a probe; on the sync queue it ran, and it is the only runner traffic.
    assert!(
        fake.calls()[before..]
            .iter()
            .all(|call| ["health", "disk", "list", "stats"].contains(&call.as_str()))
    );

    app.get(format!("/repositories/{}", repository.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .equals("runner.environment.id", env.id)
        .equals("runner.enabled", true);

    app.post(format!("/runner/environments/{}/stop", env.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    assert_eq!(RunnerEnvironment::find_or_fail(env.id).await?.state, EnvState::Stopped);
    Ok(())
}
