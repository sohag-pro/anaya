//! The safety gate a `.anaya/` recipe passes before it reaches the runner: committed, generated
//! or repaired alike. It is an allowlist. Only known-harmless compose keys and value shapes pass;
//! host namespaces, ports, privileges, bind mounts, foreign networks, interpolation and unknown
//! keys are refused with a message naming the service and key. The Dockerfile has its own gate.
//! Anaya's own override is generated and not checked here.

use std::sync::LazyLock;

use regex::Regex;
use serde_yaml::Value;

use super::recipe::{Recipe, yaml_key};

/// Every key a service may use.
pub const SERVICE_KEYS: &[&str] = &[
    "image",
    "build",
    "command",
    "entrypoint",
    "environment",
    "env_file",
    "working_dir",
    "depends_on",
    "healthcheck",
    "volumes",
    "labels",
    "user",
    "tmpfs",
    "restart",
    "stop_grace_period",
    "stop_signal",
    "shm_size",
    "ulimits",
    "mem_limit",
    "cpus",
    "pids_limit",
    "expose",
];
pub const TOP_LEVEL_KEYS: &[&str] = &["services", "volumes", "networks", "version"];
const BUILD_KEYS: &[&str] = &["context", "dockerfile", "args", "target"];
const HEALTHCHECK_KEYS: &[&str] = &[
    "test",
    "interval",
    "timeout",
    "retries",
    "start_period",
    "start_interval",
    "disable",
];
const LONG_VOLUME_KEYS: &[&str] = &["type", "source", "target", "read_only", "volume", "tmpfs"];
/// The only `RUN --mount=` options: no `id`, `from`, `source` or `src`.
const MOUNT_KEYS: &[&str] = &[
    "type",
    "target",
    "dst",
    "destination",
    "sharing",
    "mode",
    "uid",
    "gid",
    "size",
    "readonly",
    "ro",
];
/// Registries a Dockerfile may pull from, by fully-qualified reference only.
pub const REGISTRIES: &[&str] = &["docker.io", "ghcr.io", "quay.io", "registry.k8s.io"];
/// Dockerfile instructions a recipe may use. ONBUILD and unknown words are refused.
const INSTRUCTIONS: &[&str] = &[
    "FROM",
    "RUN",
    "CMD",
    "LABEL",
    "EXPOSE",
    "ENV",
    "ADD",
    "COPY",
    "ENTRYPOINT",
    "VOLUME",
    "USER",
    "WORKDIR",
    "ARG",
    "STOPSIGNAL",
    "HEALTHCHECK",
    "SHELL",
    "MAINTAINER",
];

static NAMED_VOLUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9][a-zA-Z0-9_.-]*$").unwrap());
static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9][a-zA-Z0-9_.-]*$").unwrap());
static ENV_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap());

pub type Check = Result<(), String>;

/// Both files, and a `build.target` that names a stage of the Dockerfile.
pub fn check_recipe(recipe: &Recipe) -> Check {
    check_compose(&recipe.compose)?;
    let stages = check_dockerfile(&recipe.dockerfile)?;
    let doc: Value = serde_yaml::from_str(&recipe.compose).unwrap_or(Value::Null);
    if let Some(target) = doc["services"]["app"]["build"]["target"].as_str()
        && !stages.contains(&target.to_lowercase())
    {
        return Err(format!(
            "service `app`: `build.target` `{target}` is not a stage of the Dockerfile."
        ));
    }
    Ok(())
}

fn is_scalar(value: &Value) -> bool {
    matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_))
}

fn is_list(value: &Value) -> bool {
    matches!(value, Value::Sequence(_))
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Mapping(map) => map.is_empty(),
        Value::Sequence(list) => list.is_empty(),
        _ => false,
    }
}

/// A non-empty map, or an empty map or list, as PHP arrays read.
fn is_map_like(value: &Value) -> bool {
    matches!(value, Value::Mapping(_)) || (is_list(value) && is_empty(value))
}

fn entries(value: &Value) -> Vec<(String, &Value)> {
    match value {
        Value::Mapping(map) => map
            .iter()
            .map(|(key, value)| (yaml_key(key).unwrap_or_default(), value))
            .collect(),
        _ => Vec::new(),
    }
}

fn items(value: &Value) -> Vec<&Value> {
    match value {
        Value::Sequence(list) => list.iter().collect(),
        Value::Mapping(map) => map.values().collect(),
        _ => Vec::new(),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

pub fn check_compose(compose: &str) -> Check {
    let doc: Value =
        serde_yaml::from_str(compose).map_err(|error| format!("compose.yml is not valid YAML: {error}"))?;
    let services = &doc["services"];
    if !matches!(services, Value::Mapping(map) if !map.is_empty()) {
        return Err("compose.yml must declare a `services:` map.".into());
    }
    for (key, _) in entries(&doc) {
        if !TOP_LEVEL_KEYS.contains(&key.as_str()) {
            return Err(format!("top-level `{key}` is not allowed in a recipe."));
        }
    }
    if let Some(version) = doc.get("version") {
        scalar("top-level", "version", version)?;
    }
    if !is_map_like(&services["app"]) {
        return Err("compose.yml must declare an `app` service (commands run in it).".into());
    }
    for (name, service) in entries(services) {
        if !NAME.is_match(&name) {
            return Err(format!("service name `{name}` is not allowed."));
        }
        if !is_map_like(service) {
            return Err(format!("service `{name}` must be a map."));
        }
        check_service(&name, service)?;
    }
    check_top_level_volumes(doc.get("volumes").unwrap_or(&Value::Null))?;
    check_top_level_networks(doc.get("networks").unwrap_or(&Value::Null))
}

fn check_service(name: &str, service: &Value) -> Check {
    let place = format!("service `{name}`");
    for (key, value) in entries(service) {
        if !SERVICE_KEYS.contains(&key.as_str()) {
            return Err(format!("{place}: `{key}` is not allowed in a recipe."));
        }
        if key != "environment" && key != "healthcheck" {
            no_interpolation(&place, &key, value)?;
        }
    }
    for key in ["image", "working_dir", "restart", "stop_signal"] {
        if let Some(value) = service.get(key) {
            string(&place, key, value)?;
        }
    }
    for key in [
        "user",
        "stop_grace_period",
        "shm_size",
        "mem_limit",
        "cpus",
        "pids_limit",
    ] {
        if let Some(value) = service.get(key) {
            scalar(&place, key, value)?;
        }
    }
    for key in ["command", "entrypoint", "tmpfs"] {
        if let Some(value) = service.get(key) {
            string_or_list(&place, key, value)?;
        }
    }
    if let Some(value) = service.get("expose") {
        scalar_list(&place, "expose", value)?;
    }
    if let Some(value) = service.get("environment") {
        map_or_list(&place, "environment", value)?;
        for key in entry_keys(value) {
            if !ENV_NAME.is_match(&key) {
                return Err(format!(
                    "{place}: `environment` key `{key}` is not a valid variable name."
                ));
            }
        }
    }
    if let Some(value) = service.get("labels") {
        check_labels(&place, value)?;
    }
    check_image_and_build(name, service)?;
    if let Some(value) = service.get("env_file") {
        check_env_file(&place, value)?;
    }
    if let Some(value) = service.get("depends_on") {
        check_depends_on(&place, value)?;
    }
    if let Some(value) = service.get("healthcheck") {
        check_healthcheck(&place, value)?;
    }
    if let Some(volumes) = service.get("volumes") {
        if !is_list(volumes) {
            return Err(format!("{place}: `volumes` must be a list."));
        }
        for volume in items(volumes) {
            check_volume(&place, volume)?;
        }
    }
    if let Some(value) = service.get("ulimits") {
        check_ulimits(&place, value)?;
    }
    Ok(())
}

/// `image` is a bare argument to `podman create`, so it must be fully qualified and never a
/// flag. `build` is allowed only on `app`, and only as the one Dockerfile the gate checks.
fn check_image_and_build(name: &str, service: &Value) -> Check {
    static OWN_TAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^localhost/anaya-env:[a-z0-9][a-z0-9_.-]*$").unwrap());
    let place = format!("service `{name}`");
    let build = service.get("build");
    match service.get("image") {
        Some(image) => {
            let image = text(image);
            if !(name == "app" && OWN_TAG.is_match(&image)) {
                qualified_image(&place, "image", &image)?;
            }
        }
        None if build.is_none() => {
            return Err(format!("{place}: a fully-qualified `image` is required."));
        }
        None => {}
    }
    if let Some(build) = build {
        if name != "app" {
            return Err(format!(
                "{place}: `build` is only allowed on the `app` service. Use a fully-qualified `image`."
            ));
        }
        check_build(&place, build)?;
    }
    Ok(())
}

fn check_build(place: &str, build: &Value) -> Check {
    if build.as_str() == Some(".") {
        return Ok(());
    }
    let shape = format!("{place}: `build` must be `.` or {{context: ., dockerfile: Dockerfile}}");
    if !matches!(build, Value::Mapping(_)) {
        return Err(format!("{shape}."));
    }
    for (key, _) in entries(build) {
        if !BUILD_KEYS.contains(&key.as_str()) {
            return Err(format!("{place}: `build.{key}` is not allowed in a recipe."));
        }
    }
    if build["context"].as_str() != Some(".") || build["dockerfile"].as_str() != Some("Dockerfile") {
        return Err(format!(
            "{shape} (`build.context` must be `.`, `build.dockerfile` must be `Dockerfile`)."
        ));
    }
    if let Some(target) = build.get("target") {
        string(place, "build.target", target)?;
        if !NAME.is_match(target.as_str().unwrap_or_default()) {
            return Err(format!("{place}: `build.target` is not a valid stage name."));
        }
    }
    if let Some(args) = build.get("args") {
        map_or_list(place, "build.args", args)?;
    }
    Ok(())
}

/// Labels in Podman's, Compose's or Anaya's own namespaces would pass for another project's.
fn check_labels(place: &str, labels: &Value) -> Check {
    map_or_list(place, "labels", labels)?;
    for key in entry_keys(labels) {
        let lower = key.to_lowercase();
        for reserved in ["io.podman.", "com.docker.compose.", "anaya."] {
            if lower.starts_with(reserved) {
                return Err(format!(
                    "{place}: label `{key}` uses the reserved `{reserved}` namespace."
                ));
            }
        }
    }
    Ok(())
}

/// The keys of a map, or the KEY part of a list of `KEY=value` strings.
fn entry_keys(value: &Value) -> Vec<String> {
    match value {
        Value::Sequence(list) => list
            .iter()
            .map(|item| text(item).split('=').next().unwrap_or_default().to_owned())
            .collect(),
        _ => entries(value).into_iter().map(|(key, _)| key).collect(),
    }
}

fn check_env_file(place: &str, env_file: &Value) -> Check {
    let list = match env_file {
        Value::Sequence(list) => list.iter().collect(),
        other => vec![other],
    };
    for entry in list {
        let mut path = entry;
        if let Value::Mapping(_) = entry {
            for (key, _) in entries(entry) {
                if key != "path" && key != "required" {
                    return Err(format!("{place}: `env_file.{key}` is not allowed."));
                }
            }
            if let Some(required) = entry.get("required")
                && !matches!(required, Value::Bool(_))
            {
                return Err(format!("{place}: `env_file.required` must be a boolean."));
            }
            path = entry.get("path").unwrap_or(&Value::Null);
        }
        string(place, "env_file", path)?;
        inside_recipe(place, "env_file", path.as_str().unwrap_or_default())?;
    }
    Ok(())
}

fn check_depends_on(place: &str, deps: &Value) -> Check {
    match deps {
        Value::Sequence(list) => {
            for dep in list {
                string(place, "depends_on", dep)?;
            }
            Ok(())
        }
        Value::Mapping(_) => {
            for (dep, spec) in entries(deps) {
                if spec.is_null() {
                    continue;
                }
                if !matches!(spec, Value::Mapping(_)) {
                    return Err(format!("{place}: `depends_on.{dep}` must be a map."));
                }
                for (key, value) in entries(spec) {
                    if !["condition", "restart", "required"].contains(&key.as_str()) {
                        return Err(format!("{place}: `depends_on.{dep}.{key}` is not allowed."));
                    }
                    scalar(place, &format!("depends_on.{dep}.{key}"), value)?;
                }
            }
            Ok(())
        }
        _ => Err(format!("{place}: `depends_on` must be a list or a map.")),
    }
}

fn check_healthcheck(place: &str, healthcheck: &Value) -> Check {
    if !is_map_like(healthcheck) {
        return Err(format!("{place}: `healthcheck` must be a map."));
    }
    for (key, value) in entries(healthcheck) {
        if !HEALTHCHECK_KEYS.contains(&key.as_str()) {
            return Err(format!("{place}: `healthcheck.{key}` is not allowed."));
        }
        if key == "test" {
            string_or_list(place, "healthcheck.test", value)?;
        } else {
            let key = format!("healthcheck.{key}");
            scalar(place, &key, value)?;
            no_interpolation(place, &key, value)?;
        }
    }
    Ok(())
}

fn check_volume(place: &str, volume: &Value) -> Check {
    if let Value::String(volume) = volume {
        let parts: Vec<&str> = volume.split(':').collect();
        if parts.len() > 1 && !NAMED_VOLUME.is_match(parts[0]) {
            return Err(format!(
                "{place}: bind mount `{}` in `volumes` is not allowed. Use a named volume.",
                parts[0]
            ));
        }
        return Ok(());
    }
    if !matches!(volume, Value::Mapping(_)) {
        return Err(format!("{place}: each `volumes` entry must be a string or a map."));
    }
    for (key, value) in entries(volume) {
        if !LONG_VOLUME_KEYS.contains(&key.as_str()) {
            return Err(format!("{place}: `volumes.{key}` is not allowed."));
        }
        if key == "volume" || key == "tmpfs" {
            if !is_map_like(value) {
                return Err(format!("{place}: `volumes.{key}` must be a map."));
            }
            for (inner, inner_value) in entries(value) {
                if !["nocopy", "size", "mode"].contains(&inner.as_str()) {
                    return Err(format!("{place}: `volumes.{key}.{inner}` is not allowed."));
                }
                scalar(place, &format!("volumes.{key}.{inner}"), inner_value)?;
            }
        } else {
            scalar(place, &format!("volumes.{key}"), value)?;
        }
    }
    let kind = volume.get("type").map(text).unwrap_or_else(|| "volume".into());
    if kind != "volume" && kind != "tmpfs" {
        return Err(format!(
            "{place}: `{kind}` mount in `volumes` is not allowed. Use a named volume."
        ));
    }
    let source = volume.get("source");
    let source_text = source.map(text).unwrap_or_default();
    let has_source = source.is_some_and(|source| !(source.as_str() == Some("")));
    if has_source
        && (kind == "tmpfs" || !matches!(source, Some(Value::String(_))) || !NAMED_VOLUME.is_match(&source_text))
    {
        return Err(format!(
            "{place}: bind mount `{source_text}` in `volumes` is not allowed. Use a named volume."
        ));
    }
    Ok(())
}

fn check_ulimits(place: &str, ulimits: &Value) -> Check {
    if !is_map_like(ulimits) {
        return Err(format!("{place}: `ulimits` must be a map."));
    }
    for (limit, value) in entries(ulimits) {
        if value.is_i64() || value.is_u64() {
            continue;
        }
        let ok = matches!(value, Value::Mapping(_))
            && entries(value)
                .iter()
                .all(|(key, inner)| (key == "soft" || key == "hard") && (inner.is_i64() || inner.is_u64()));
        if !ok {
            return Err(format!(
                "{place}: `ulimits.{limit}` must be an integer or {{soft, hard}}."
            ));
        }
    }
    Ok(())
}

fn check_top_level_volumes(volumes: &Value) -> Check {
    if volumes.is_null() {
        return Ok(());
    }
    if !is_map_like(volumes) {
        return Err("top-level `volumes` must be a map.".into());
    }
    for (name, def) in entries(volumes) {
        if !NAMED_VOLUME.is_match(&name) {
            return Err(format!("volume `{name}`: name is not allowed."));
        }
        if def.is_null() || is_empty(def) {
            continue;
        }
        let only_labels = matches!(def, Value::Mapping(_)) && entries(def).iter().all(|(key, _)| key == "labels");
        if !only_labels {
            return Err(format!(
                "volume `{name}`: only plain named volumes are allowed (no `driver`, `driver_opts`, `external` or `name`)."
            ));
        }
        let place = format!("volume `{name}`");
        check_labels(&place, &def["labels"])?;
        no_interpolation(&place, "labels", &def["labels"])?;
    }
    Ok(())
}

fn check_top_level_networks(networks: &Value) -> Check {
    if networks.is_null() || is_empty(networks) {
        return Ok(());
    }
    if !matches!(networks, Value::Mapping(_)) {
        return Err("top-level `networks` must be a map.".into());
    }
    for (name, def) in entries(networks) {
        if name != "default" || !(def.is_null() || is_empty(def)) {
            return Err(format!(
                "network `{name}`: custom networks are not allowed. Anaya provides the environment network."
            ));
        }
    }
    Ok(())
}

/// `.` or a relative path inside the recipe folder: no absolute path, `~`, `..`, `:`, `@`, `$` or URL.
fn inside_recipe(place: &str, key: &str, path: &str) -> Check {
    let path = path.trim();
    let bad = path.is_empty()
        || path.starts_with('/')
        || path.starts_with('~')
        || path.starts_with('\\')
        || path.contains("..")
        || path.contains(':')
        || path.contains('@')
        || path.contains('$');
    if bad {
        return Err(format!("{place}: `{key}` must stay inside .anaya/ (got `{path}`)."));
    }
    Ok(())
}

/// No `$` anywhere in a value or its keys: compose interpolation could bring in host values.
fn no_interpolation(place: &str, key: &str, value: &Value) -> Check {
    let refused = || Err(format!("{place}: `{key}` must not use `$` interpolation."));
    match value {
        Value::String(text) if text.contains('$') => refused(),
        Value::Sequence(list) => list.iter().try_for_each(|item| no_interpolation(place, key, item)),
        Value::Mapping(map) => {
            for (inner, item) in map {
                if inner.as_str().is_some_and(|inner| inner.contains('$')) {
                    return refused();
                }
                no_interpolation(place, key, item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn string(place: &str, key: &str, value: &Value) -> Check {
    if !matches!(value, Value::String(_)) {
        return Err(format!("{place}: `{key}` must be a string."));
    }
    Ok(())
}

fn scalar(place: &str, key: &str, value: &Value) -> Check {
    if !is_scalar(value) {
        return Err(format!("{place}: `{key}` must be a scalar."));
    }
    Ok(())
}

fn string_or_list(place: &str, key: &str, value: &Value) -> Check {
    if matches!(value, Value::String(_)) {
        return Ok(());
    }
    scalar_list(place, key, value)
}

fn scalar_list(place: &str, key: &str, value: &Value) -> Check {
    if !(is_list(value) || (matches!(value, Value::Mapping(map) if map.is_empty()))) {
        return Err(format!("{place}: `{key}` must be a list."));
    }
    for item in items(value) {
        scalar(place, key, item)?;
    }
    Ok(())
}

/// A map of scalar or null values, or a list of `KEY=value` strings.
fn map_or_list(place: &str, key: &str, value: &Value) -> Check {
    if !matches!(value, Value::Mapping(_) | Value::Sequence(_)) {
        return Err(format!("{place}: `{key}` must be a map or a list."));
    }
    for item in items(value) {
        if !item.is_null() {
            scalar(place, key, item)?;
        }
    }
    Ok(())
}

/// The Dockerfile gate. Returns the named stages, lowercased.
pub fn check_dockerfile(dockerfile: &str) -> Result<Vec<String>, String> {
    static DIRECTIVE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?mi)^\s*#\s*(escape|syntax|check)\s*=").unwrap());
    if let Some(found) = DIRECTIVE.captures(dockerfile) {
        return Err(format!(
            "Dockerfile: the `{}` parser directive is not allowed.",
            &found[1]
        ));
    }
    let mut stages: Vec<String> = Vec::new();
    let mut froms = 0;
    for (line, instruction, args) in instructions(dockerfile) {
        let place = format!("Dockerfile line {line}");
        if !INSTRUCTIONS.contains(&instruction.as_str()) {
            return Err(format!("{place}: `{instruction}` is not allowed."));
        }
        match instruction.as_str() {
            "FROM" => {
                froms += 1;
                let alias = check_from(&place, &args, &stages)?;
                if !alias.is_empty() {
                    stages.push(alias);
                }
            }
            "RUN" => check_run(&place, &args)?,
            "ADD" | "COPY" => check_add_copy(&place, &instruction, &args, &stages)?,
            _ => {}
        }
    }
    if froms == 0 {
        return Err("Dockerfile has no `FROM`.".into());
    }
    Ok(stages)
}

/// Logical instructions, with `\` continuations joined and comments dropped: line, word, rest.
fn instructions(dockerfile: &str) -> Vec<(usize, String, String)> {
    let mut out = Vec::new();
    let mut buffer: Option<String> = None;
    let mut start = 0;
    let split = |buffer: &str| -> (String, String) {
        let trimmed = buffer.trim();
        match trimmed.split_once(char::is_whitespace) {
            Some((word, rest)) => (word.to_uppercase(), rest.trim_start().to_owned()),
            None => (trimmed.to_uppercase(), String::new()),
        }
    };
    for (i, raw) in dockerfile.lines().enumerate() {
        let trim = raw.trim();
        if buffer.is_none() && (trim.is_empty() || trim.starts_with('#')) {
            continue;
        }
        if buffer.is_some() && trim.starts_with('#') {
            continue;
        }
        let current = buffer.get_or_insert_with(|| {
            start = i + 1;
            String::new()
        });
        if let Some(head) = trim.strip_suffix('\\') {
            current.push_str(head);
            current.push(' ');
            continue;
        }
        current.push_str(trim);
        let (word, rest) = split(current);
        out.push((start, word, rest));
        buffer = None;
    }
    if let Some(rest) = buffer.filter(|rest| !rest.trim().is_empty()) {
        let (word, rest) = split(&rest);
        out.push((start, word, rest));
    }
    out
}

fn check_from(place: &str, args: &str, stages: &[String]) -> Result<String, String> {
    let mut tokens: Vec<&str> = args.split_whitespace().collect();
    while tokens.first().is_some_and(|token| token.starts_with("--")) {
        let flag = tokens.remove(0).to_lowercase();
        if !flag.starts_with("--platform=") || flag.contains('$') {
            return Err(format!("{place}: `FROM {flag}` is not allowed."));
        }
    }
    let image = tokens.first().copied().unwrap_or_default();
    let alias = if tokens.len() == 3 && tokens[1].eq_ignore_ascii_case("as") {
        tokens[2].to_lowercase()
    } else if tokens.len() == 1 {
        String::new()
    } else {
        return Err(format!("{place}: malformed `FROM`."));
    };
    let lower = image.to_lowercase();
    if !stages.contains(&lower) && lower != "scratch" {
        qualified_image(place, "FROM", image)?;
    }
    Ok(alias)
}

fn check_run(place: &str, args: &str) -> Check {
    for flag in leading_flags(args) {
        let lower = flag.to_lowercase();
        if lower.starts_with("--network") || lower.starts_with("--security") {
            return Err(format!("{place}: `RUN {flag}` is not allowed."));
        }
        if let Some(options) = lower.strip_prefix("--mount=") {
            check_mount(place, options)?;
            continue;
        }
        return Err(format!("{place}: `RUN {flag}` is not allowed."));
    }
    Ok(())
}

/// buildah honours the last `type=` and takes `from=` and `source=` on cache mounts, so every
/// option is read: one `type`, cache or tmpfs, allowlisted keys, no repeats. A shared cache `id`
/// would let one environment poison another's cache.
fn check_mount(place: &str, options: &str) -> Check {
    let mut seen: Vec<(String, Option<String>)> = Vec::new();
    for option in options.split(',') {
        let (key, value) = match option.split_once('=') {
            Some((key, value)) => (key.trim().to_owned(), Some(value.to_owned())),
            None => (option.trim().to_owned(), None),
        };
        if !MOUNT_KEYS.contains(&key.as_str()) {
            return Err(format!("{place}: `RUN --mount` option `{key}` is not allowed."));
        }
        if seen.iter().any(|(seen, _)| *seen == key) {
            return Err(format!("{place}: `RUN --mount` option `{key}` is repeated."));
        }
        seen.push((key, value));
    }
    let kind = seen
        .iter()
        .find(|(key, _)| key == "type")
        .and_then(|(_, value)| value.clone())
        .unwrap_or_else(|| "bind".into());
    if kind != "cache" && kind != "tmpfs" {
        return Err(format!(
            "{place}: `RUN --mount` of type `{kind}` is not allowed (cache or tmpfs only)."
        ));
    }
    Ok(())
}

fn check_add_copy(place: &str, instruction: &str, args: &str, stages: &[String]) -> Check {
    static FLAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^--(chmod|chown|link|checksum)(=|$)").unwrap());
    static LEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*--\S+)+\s*").unwrap());
    static GIT_SSH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\w.-]+@[\w.-]+:").unwrap());
    for flag in leading_flags(args) {
        let lower = flag.to_lowercase();
        if instruction == "COPY" && lower.starts_with("--from=") {
            let from = &flag["--from=".len()..];
            if !stages.contains(&from.to_lowercase()) {
                qualified_image(place, "COPY --from", from)?;
            }
            continue;
        }
        if !FLAG.is_match(&lower) || flag.contains('$') {
            return Err(format!("{place}: `{instruction} {flag}` is not allowed."));
        }
    }
    let rest = LEADING.replace(args, "").trim().to_owned();
    let mut paths: Vec<String> = if rest.starts_with('[') {
        match serde_json::from_str::<Vec<serde_json::Value>>(&rest) {
            Ok(list) if list.iter().all(serde_json::Value::is_string) => list
                .into_iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect(),
            _ => return Err(format!("{place}: malformed `{instruction}` JSON form.")),
        }
    } else {
        rest.split_whitespace().map(str::to_owned).collect()
    };
    paths.pop();
    for source in paths {
        if source.contains('$') {
            return Err(format!(
                "{place}: `{instruction}` source `{source}` must not use `$` interpolation."
            ));
        }
        if source.contains("://") || GIT_SSH.is_match(&source) {
            public_https(place, instruction, &source)?;
        }
    }
    Ok(())
}

fn public_https(place: &str, instruction: &str, address: &str) -> Check {
    static HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9-]+(\.[a-z0-9-]+)*\.[a-z]{2,}$").unwrap());
    static PRIVATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\.(local|lan|internal|localhost|home|arpa)$").unwrap());
    let good = url::Url::parse(address).is_ok_and(|parsed| {
        let host = match parsed.host() {
            Some(url::Host::Domain(domain)) => domain.to_lowercase(),
            _ => return false,
        };
        parsed.scheme() == "https"
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.port().is_none()
            && host != "localhost"
            && !PRIVATE.is_match(&host)
            && HOST.is_match(&host)
    });
    if !good {
        return Err(format!(
            "{place}: `{instruction}` URL `{address}` is not allowed (public https:// hosts only)."
        ));
    }
    Ok(())
}

fn qualified_image(place: &str, what: &str, image: &str) -> Check {
    static IMAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9][a-zA-Z0-9._/:@-]*$").unwrap());
    let registry = image.split('/').next().unwrap_or_default().to_lowercase();
    if image.contains('$') || !image.contains('/') || !REGISTRIES.contains(&registry.as_str()) || !IMAGE.is_match(image)
    {
        return Err(format!(
            "{place}: `{what} {image}` must be a fully-qualified image on {}.",
            REGISTRIES.join(", ")
        ));
    }
    Ok(())
}

/// The `--flag[=value]` words at the start of an instruction's arguments.
fn leading_flags(args: &str) -> Vec<&str> {
    args.split_whitespace()
        .take_while(|token| token.starts_with("--"))
        .collect()
}
