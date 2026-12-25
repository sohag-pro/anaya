//! A deterministic `.anaya/` recipe from a checkout's stack, with no model call: PHP version and
//! extensions from composer.json and composer.lock, the Node major from .nvmrc or package.json
//! engines, and MySQL or Redis from the repository's own compose file and .env.example. The
//! checkout is only read.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use serde_yaml::{Mapping, Value as Yaml};

use super::recipe::{Recipe, Toolchain, yaml_key};
use crate::models::RecipeSource;

pub const DEFAULT_PHP: &str = "8.3";
pub const DEFAULT_NODE: &str = "22";
const NODE_MIN: u64 = 18;
const NODE_MAX: u64 = 24;
/// The pinned mlocati/docker-php-extension-installer release.
pub const PHP_EXT_INSTALLER_VERSION: &str = "2.13.2";
/// Dev-only extensions never installed: slow builds, slow tests.
const SKIPPED_EXTENSIONS: &[&str] = &["xdebug"];
pub const MYSQL_IMAGE: &str = "docker.io/library/mysql:8.4";
pub const MARIADB_IMAGE: &str = "docker.io/library/mariadb:11";
pub const REDIS_IMAGE: &str = "docker.io/library/redis:7-alpine";
/// PHP minors with official `docker.io/library/php:*-cli-bookworm` images.
const PHP_MINORS: &[&str] = &["8.1", "8.2", "8.3", "8.4", "8.5"];
/// The Laravel extension set every PHP image gets.
const BASE_EXTENSIONS: &[&str] = &[
    "pdo_mysql",
    "pdo_sqlite",
    "mbstring",
    "intl",
    "zip",
    "bcmath",
    "gd",
    "pcntl",
];
/// Node LTS code names as `.nvmrc` writes them (`lts/iron`).
const NODE_LTS: &[(&str, &str)] = &[
    ("argon", "4"),
    ("boron", "6"),
    ("carbon", "8"),
    ("dubnium", "10"),
    ("erbium", "12"),
    ("fermium", "14"),
    ("gallium", "16"),
    ("hydrogen", "18"),
    ("iron", "20"),
    ("jod", "22"),
    ("krypton", "24"),
];
const REPO_COMPOSE_FILES: &[&str] = &[
    "docker-compose.yml",
    "docker-compose.yaml",
    "compose.yaml",
    "compose.yml",
];
/// Database name and user inside the environment network only.
pub const DB_NAME: &str = "anaya";
pub const DB_USER: &str = "anaya";
pub const DB_PASSWORD: &str = "anaya";

const PHP_STUB: &str = include_str!("../../resources/runner/Dockerfile.php.stub");
const NODE_STUB: &str = include_str!("../../resources/runner/Dockerfile.node.stub");
const README_STUB: &str = include_str!("../../resources/runner/README.md.stub");

pub fn generate(dir: &Path) -> Recipe {
    let composer = json(&dir.join("composer.json"));
    let package = json(&dir.join("package.json"));
    let is_php = composer.is_some() || package.is_none();
    let php = is_php.then(|| php_version(composer.as_ref().unwrap_or(&Value::Null)));
    let node = node_major(dir, package.as_ref());
    let extensions = if is_php {
        extensions(
            composer.as_ref().unwrap_or(&Value::Null),
            json(&dir.join("composer.lock")).as_ref(),
        )
    } else {
        Vec::new()
    };
    let services = services(dir);
    let dockerfile = match &php {
        Some(php) => php_dockerfile(php, node.as_deref(), &extensions),
        None => NODE_STUB.replace("{{node}}", node.as_deref().unwrap_or(DEFAULT_NODE)),
    };
    let toolchain = Toolchain {
        node: node.or_else(|| (!is_php).then(|| DEFAULT_NODE.to_owned())),
        php,
        extensions: Some(extensions),
    };
    let services: BTreeMap<String, Option<String>> = services.into_iter().map(|(k, v)| (k, Some(v))).collect();
    Recipe {
        dockerfile,
        compose: compose(&services),
        readme: readme(&toolchain, &services, RecipeSource::Generated),
        source: RecipeSource::Generated,
        services,
        toolchain,
    }
}

/// `config.platform.php` wins over `require.php`; the highest supported major.minor it names.
pub fn php_version(composer: &Value) -> String {
    let Some(constraint) = php_constraint(composer) else {
        return DEFAULT_PHP.to_owned();
    };
    lower_bounds(&constraint)
        .into_iter()
        .map(|(major, minor)| format!("{major}.{minor}"))
        .filter(|version| PHP_MINORS.contains(&version.as_str()))
        .max_by(|a, b| compare(a, b))
        .unwrap_or_else(|| DEFAULT_PHP.to_owned())
}

fn php_constraint(composer: &Value) -> Option<String> {
    let platform = composer["config"]["platform"]["php"]
        .as_str()
        .filter(|value| !value.is_empty());
    platform
        .or_else(|| composer["require"]["php"].as_str())
        .map(str::to_owned)
}

/// `.nvmrc`, then package.json `engines.node`, then the default. None without either file.
/// Majors outside the supported window fall back to the default.
pub fn node_major(dir: &Path, package: Option<&Value>) -> Option<String> {
    let major: u64 = detect_node_major(dir, package)?.parse().ok()?;
    Some(if (NODE_MIN..=NODE_MAX).contains(&major) {
        major.to_string()
    } else {
        DEFAULT_NODE.to_owned()
    })
}

fn nvmrc(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(".nvmrc"))
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

fn detect_node_major(dir: &Path, package: Option<&Value>) -> Option<String> {
    static LEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^v?(\d+)").unwrap());
    static AT_LEAST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^>=?\s*v?(\d+)").unwrap());
    let nvmrc = nvmrc(dir);
    if !nvmrc.is_empty() {
        let lower = nvmrc.to_lowercase();
        let lts = lower.strip_prefix("lts/").unwrap_or(&lower);
        if let Some((_, major)) = NODE_LTS.iter().find(|(name, _)| *name == lts) {
            return Some((*major).to_owned());
        }
        return Some(
            LEADING
                .captures(&nvmrc)
                .map(|found| found[1].to_owned())
                .unwrap_or_else(|| DEFAULT_NODE.to_owned()),
        );
    }
    let package = package?;
    let Some(engines) = package["engines"]["node"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
    else {
        return Some(DEFAULT_NODE.to_owned());
    };
    let default: u64 = DEFAULT_NODE.parse().unwrap_or(22);
    let mut candidates: Vec<u64> = lower_bounds(engines)
        .into_iter()
        .filter_map(|(major, _)| major.parse().ok())
        .collect();
    for alt in engines.split("||").map(str::trim) {
        let open_floor = AT_LEAST
            .captures(alt)
            .and_then(|found| found[1].parse::<u64>().ok())
            .is_some_and(|floor| !alt.contains('<') && floor <= default);
        if alt == "*" || alt == "x" || open_floor {
            candidates.push(default);
        }
    }
    Some(candidates.into_iter().max().unwrap_or(default).to_string())
}

/// What a checkout's manifests need that the built toolchain doesn't give: `php` when the PHP
/// constraint doesn't admit the built minor, `node` when `.nvmrc` names another major or
/// `engines.node` doesn't admit the built one. Empty when nothing must change or nothing can help.
pub fn toolchain_change(dir: &Path, built: &Toolchain) -> Toolchain {
    let mut change = Toolchain::default();
    let composer = json(&dir.join("composer.json")).unwrap_or(Value::Null);
    if let (Some(have), Some(constraint)) = (built.php.as_deref(), php_constraint(&composer))
        && !have.is_empty()
        && !constraint.trim().is_empty()
        && !admits(&constraint, have)
    {
        let mut want = Some(php_version(&composer)).filter(|want| admits(&constraint, want));
        if want.is_none() {
            want = PHP_MINORS
                .iter()
                .find(|minor| admits(&constraint, minor))
                .map(|minor| (*minor).to_owned());
        }
        change.php = want.filter(|want| want != have);
    }
    if let Some(have) = built.node.as_deref().filter(|have| !have.is_empty()) {
        let package = json(&dir.join("package.json"));
        let nvmrc = nvmrc(dir);
        let engines = package
            .as_ref()
            .and_then(|package| package["engines"]["node"].as_str())
            .map(str::to_owned);
        let detected = node_major(dir, package.as_ref());
        let wrong = if !nvmrc.is_empty() {
            detected.as_deref() != Some(have)
        } else {
            engines
                .as_deref()
                .is_some_and(|engines| !engines.trim().is_empty() && !admits(engines, have))
        };
        if wrong
            && let Some(want) = detected
            && want != have
            && (!nvmrc.is_empty() || admits(engines.as_deref().unwrap_or_default(), &want))
        {
            change.node = Some(want);
        }
    }
    change
}

/// Whether a composer or npm constraint (`^8.3`, `~8.1.0`, `>=8.1 <8.4`, `8.2.*`, `^7.4|^8.0`,
/// `8.1 - 8.3`) admits a PHP minor or Node major, taken as its latest patch release.
pub fn admits(constraint: &str, version: &str) -> bool {
    static ALTERNATIVES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\|\|?\s*").unwrap());
    static STABILITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@\w+").unwrap());
    static HYPHEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"v?(\d+(?:\.\d+){0,2})\s+-\s+v?(\d+(?:\.\d+){0,2})").unwrap());
    static TERM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(<=?|>=?|\^|~|==?|!=)?\s*v?(\d+)(?:\.(\d+|\*|x))?(?:\.(\d+|\*|x))?").unwrap()
    });
    let v = pad(version, "999");
    for alt in ALTERNATIVES.split(constraint.trim()) {
        let alt = STABILITY.replace_all(alt, "").trim().to_owned();
        let alt = HYPHEN
            .replace_all(&alt, |found: &regex::Captures| {
                format!(">={} <{}", &found[1], bump(&found[2]))
            })
            .into_owned();
        if alt.is_empty() || alt == "*" || alt.eq_ignore_ascii_case("x") {
            return true;
        }
        let terms: Vec<regex::Captures> = TERM.captures_iter(&alt).collect();
        if terms.is_empty() {
            continue;
        }
        let ok = terms.iter().all(|found| {
            let op = found.get(1).map(|m| m.as_str()).unwrap_or("");
            let named: Vec<&str> = [found.get(2), found.get(3), found.get(4)]
                .into_iter()
                .flatten()
                .map(|m| m.as_str())
                .filter(|part| part.chars().all(|c| c.is_ascii_digit()))
                .collect();
            term(op, &named, &v)
        });
        if ok {
            return true;
        }
    }
    false
}

fn term(op: &str, named: &[&str], v: &str) -> bool {
    let mut base_parts: Vec<&str> = named.to_vec();
    while base_parts.len() < 3 {
        base_parts.push("0");
    }
    let base = base_parts.join(".");
    let joined = named.join(".");
    let major: u64 = named.first().and_then(|n| n.parse().ok()).unwrap_or(0);
    match op {
        ">=" => compare(v, &base) != Ordering::Less,
        ">" => compare(v, &base) == Ordering::Greater,
        "<" => compare(v, &base) == Ordering::Less,
        "<=" => compare(v, &pad(&joined, "999")) != Ordering::Greater,
        "!=" => !format!("{v}.").starts_with(&format!("{joined}.")),
        "^" => compare(v, &base) != Ordering::Less && compare(v, &format!("{}.0.0", major + 1)) == Ordering::Less,
        "~" => {
            let ceiling = if named.len() >= 3 {
                bump(&format!("{}.{}", named[0], named[1]))
            } else {
                format!("{}.0.0", major + 1)
            };
            compare(v, &base) != Ordering::Less && compare(v, &ceiling) == Ordering::Less
        }
        _ => format!("{v}.").starts_with(&format!("{joined}.")),
    }
}

/// `8.3` becomes `8.4.0`, `8` becomes `9.0.0`: the first version past a partial one.
fn bump(partial: &str) -> String {
    let mut parts: Vec<u64> = partial.split('.').map(|part| part.parse().unwrap_or(0)).collect();
    if parts.len() >= 3 {
        return format!("{}.{}.{}", parts[0], parts[1], parts[2] + 1);
    }
    if let Some(last) = parts.last_mut() {
        *last += 1;
    }
    while parts.len() < 3 {
        parts.push(0);
    }
    parts.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
}

/// `8.1` becomes `8.1.999`: missing parts padded with `fill`.
fn pad(version: &str, fill: &str) -> String {
    let mut parts: Vec<&str> = version
        .trim_matches(|c| c == 'v' || c == ' ')
        .split('.')
        .take(3)
        .collect();
    while parts.len() < 3 {
        parts.push(fill);
    }
    parts.join(".")
}

fn compare(a: &str, b: &str) -> Ordering {
    let numbers = |text: &str| -> Vec<u64> { text.split('.').map(|part| part.parse().unwrap_or(0)).collect() };
    let (mut a, mut b) = (numbers(a), numbers(b));
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a.cmp(&b)
}

/// The recipe moved to another toolchain, all else kept. A generated recipe is rendered again;
/// any other has its base image or Node line swapped in place. None when there is no line to swap.
pub fn with_toolchain(recipe: &Recipe, to: &Toolchain) -> Option<Recipe> {
    static PHP_FROM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mi)^(FROM\s+\S*php:)\d+\.\d+").unwrap());
    static NODE_FROM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mi)^(FROM\s+\S*node:)\d+").unwrap());
    static NODE_DIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(nodejs\.org/dist/latest-v)\d+(\.x)").unwrap());
    static HEADER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^# PHP \S+ · Node \S+").unwrap());
    let have = &recipe.toolchain;
    let php = to.php.clone().or_else(|| have.php.clone());
    let node = to.node.clone().or_else(|| have.node.clone());
    let generated = recipe.source == RecipeSource::Generated;
    let dockerfile = match (&php, &have.extensions) {
        (Some(php), Some(extensions)) if generated => php_dockerfile(php, node.as_deref(), extensions),
        (None, _) if generated && node.is_some() => {
            NODE_STUB.replace("{{node}}", node.as_deref().unwrap_or(DEFAULT_NODE))
        }
        _ => {
            let mut dockerfile = recipe.dockerfile.clone();
            if let Some(want) = &to.php {
                if !PHP_FROM.is_match(&dockerfile) {
                    return None;
                }
                dockerfile = PHP_FROM.replace_all(&dockerfile, format!("${{1}}{want}")).into_owned();
            }
            if let Some(want) = &to.node {
                if !NODE_FROM.is_match(&dockerfile) && !NODE_DIST.is_match(&dockerfile) {
                    return None;
                }
                dockerfile = NODE_FROM.replace_all(&dockerfile, format!("${{1}}{want}")).into_owned();
                dockerfile = NODE_DIST
                    .replace_all(&dockerfile, format!("${{1}}{want}${{2}}"))
                    .into_owned();
            }
            HEADER
                .replace_all(
                    &dockerfile,
                    format!(
                        "# PHP {} · Node {}",
                        php.as_deref().unwrap_or("none"),
                        node.as_deref().unwrap_or("none")
                    ),
                )
                .into_owned()
        }
    };
    let toolchain = Toolchain {
        php,
        node,
        extensions: have.extensions.clone(),
    };
    Some(Recipe {
        dockerfile,
        compose: recipe.compose.clone(),
        readme: readme(&toolchain, &recipe.services, recipe.source),
        source: recipe.source,
        services: recipe.services.clone(),
        toolchain,
    })
}

/// Sorted and deduplicated: composer.json `ext-*`, every locked package's `ext-*` and the base
/// set. The lock matters: `composer install` checks the platform for every locked package.
pub fn extensions(composer: &Value, lock: Option<&Value>) -> Vec<String> {
    static EXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^ext-([a-z0-9_]+)$").unwrap());
    let mut found: Vec<String> = BASE_EXTENSIONS.iter().map(|ext| (*ext).to_owned()).collect();
    let mut requires: Vec<&Value> = vec![&composer["require"], &composer["require-dev"]];
    if let Some(lock) = lock {
        for section in ["packages", "packages-dev"] {
            if let Some(packages) = lock[section].as_array() {
                requires.extend(packages.iter().map(|package| &package["require"]));
            }
        }
    }
    for require in requires {
        if let Some(map) = require.as_object() {
            for name in map.keys() {
                if let Some(ext) = EXT.captures(name) {
                    found.push(ext[1].to_lowercase());
                }
            }
        }
    }
    found.retain(|ext| !SKIPPED_EXTENSIONS.contains(&ext.as_str()));
    found.sort();
    found.dedup();
    found
}

/// The services a checkout needs: `mysql` and `redis`, with fully-qualified images.
pub fn services(dir: &Path) -> BTreeMap<String, String> {
    let declared = repo_compose_images(dir);
    let env = std::fs::read_to_string(dir.join(".env.example")).unwrap_or_default();
    let mut services = BTreeMap::new();
    let db_connection = env_value(&env, "DB_CONNECTION");
    if let Some(image) = declared.get("mysql") {
        services.insert("mysql".to_owned(), image.clone());
    } else if db_connection.as_deref() == Some("mysql") {
        services.insert("mysql".to_owned(), MYSQL_IMAGE.to_owned());
    } else if db_connection.as_deref() == Some("mariadb") {
        services.insert("mysql".to_owned(), MARIADB_IMAGE.to_owned());
    }
    let redis_env = ["CACHE_STORE", "CACHE_DRIVER", "QUEUE_CONNECTION", "SESSION_DRIVER"]
        .iter()
        .any(|key| env_value(&env, key).as_deref() == Some("redis"));
    if let Some(image) = declared.get("redis") {
        services.insert("redis".to_owned(), image.clone());
    } else if redis_env {
        services.insert("redis".to_owned(), REDIS_IMAGE.to_owned());
    }
    services
}

/// Images the repository's own compose file names for MySQL or MariaDB and Redis. Interpolated or
/// build-only services fall back to the defaults.
fn repo_compose_images(dir: &Path) -> BTreeMap<String, String> {
    for file in REPO_COMPOSE_FILES {
        let Ok(text) = std::fs::read_to_string(dir.join(file)) else {
            continue;
        };
        let Ok(doc) = serde_yaml::from_str::<Yaml>(&text) else {
            return BTreeMap::new();
        };
        let mut found = BTreeMap::new();
        if let Some(Yaml::Mapping(services)) = doc.get("services") {
            for (name, service) in services {
                let name = yaml_key(name).unwrap_or_default();
                let image = service
                    .get("image")
                    .and_then(Yaml::as_str)
                    .map(|image| image.trim().to_owned())
                    .unwrap_or_default();
                let probe = format!("{name} {image}").to_lowercase();
                let kind = if probe.contains("mysql") || probe.contains("mariadb") {
                    "mysql"
                } else if probe.contains("redis") {
                    "redis"
                } else {
                    continue;
                };
                if found.contains_key(kind) {
                    continue;
                }
                if let Some(qualified) = qualify_image(&image) {
                    found.insert(kind.to_owned(), qualified);
                } else if image.is_empty() {
                    let default = if kind == "mysql" { MYSQL_IMAGE } else { REDIS_IMAGE };
                    found.insert(kind.to_owned(), default.to_owned());
                }
            }
        }
        return found;
    }
    BTreeMap::new()
}

/// `mysql:8.4` becomes `docker.io/library/mysql:8.4`, `bitnami/redis` becomes
/// `docker.io/bitnami/redis`; images on a registry are kept.
pub fn qualify_image(image: &str) -> Option<String> {
    static IMAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9][a-zA-Z0-9._/:@-]*$").unwrap());
    let image = image.trim_matches(|c| matches!(c, ' ' | '\t' | '\'' | '"'));
    if image.is_empty() || image.contains('$') || !IMAGE.is_match(image) {
        return None;
    }
    let parts: Vec<&str> = image.split('/').collect();
    if parts.len() > 1 && (parts[0].contains('.') || parts[0].contains(':') || parts[0] == "localhost") {
        return Some(image.to_owned());
    }
    Some(if parts.len() == 1 {
        format!("docker.io/library/{image}")
    } else {
        format!("docker.io/{image}")
    })
}

fn php_dockerfile(php: &str, node: Option<&str>, extensions: &[String]) -> String {
    static NODE_BLOCK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?ms)^# >>> node\n.*?^# <<< node\n\n?").unwrap());
    static MARKERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^# (>>>|<<<) node\n").unwrap());
    let stub = match node {
        None => NODE_BLOCK.replace_all(PHP_STUB, "").into_owned(),
        Some(_) => MARKERS.replace_all(PHP_STUB, "").into_owned(),
    };
    stub.replace("{{php}}", php)
        .replace("{{node}}", node.unwrap_or("none"))
        .replace("{{extensions}}", &extensions.join(" "))
        .replace("{{installer}}", PHP_EXT_INSTALLER_VERSION)
}

fn yaml(value: impl Into<Yaml>) -> Yaml {
    value.into()
}

fn map(entries: Vec<(&str, Yaml)>) -> Yaml {
    let mut mapping = Mapping::new();
    for (key, value) in entries {
        mapping.insert(yaml(key), value);
    }
    Yaml::Mapping(mapping)
}

fn list(items: &[&str]) -> Yaml {
    Yaml::Sequence(items.iter().map(|item| yaml(*item)).collect())
}

fn compose(services: &BTreeMap<String, Option<String>>) -> String {
    let mut app = vec![
        (
            "build",
            map(vec![("context", yaml(".")), ("dockerfile", yaml("Dockerfile"))]),
        ),
        ("working_dir", yaml("/work")),
    ];
    let mut env: Vec<(&str, Yaml)> = Vec::new();
    let mut extra: Vec<(&str, Yaml)> = Vec::new();
    if let Some(Some(image)) = services.get("mysql") {
        let maria = image.contains("mariadb");
        let prefix = if maria { "MARIADB" } else { "MYSQL" };
        env.extend([
            ("DB_CONNECTION", yaml(if maria { "mariadb" } else { "mysql" })),
            ("DB_HOST", yaml("mysql")),
            ("DB_PORT", yaml("3306")),
            ("DB_DATABASE", yaml(DB_NAME)),
            ("DB_USERNAME", yaml(DB_USER)),
            ("DB_PASSWORD", yaml(DB_PASSWORD)),
        ]);
        let mut service_env = Mapping::new();
        for (suffix, value) in [
            ("_DATABASE", DB_NAME),
            ("_USER", DB_USER),
            ("_PASSWORD", DB_PASSWORD),
            ("_ROOT_PASSWORD", DB_PASSWORD),
        ] {
            service_env.insert(yaml(format!("{prefix}{suffix}")), yaml(value));
        }
        let user = format!("-u{DB_USER}");
        let password = format!("-p{DB_PASSWORD}");
        let test = if maria {
            list(&["CMD", "healthcheck.sh", "--connect", "--innodb_initialized"])
        } else {
            list(&["CMD", "mysqladmin", "ping", "-h", "127.0.0.1", &user, &password])
        };
        extra.push((
            "mysql",
            map(vec![
                ("image", yaml(image.as_str())),
                ("environment", Yaml::Mapping(service_env)),
                (
                    "healthcheck",
                    map(vec![
                        ("test", test),
                        ("interval", yaml("5s")),
                        ("timeout", yaml("5s")),
                        ("retries", yaml(30)),
                    ]),
                ),
            ]),
        ));
    }
    if let Some(Some(image)) = services.get("redis") {
        env.extend([("REDIS_HOST", yaml("redis")), ("REDIS_PORT", yaml("6379"))]);
        extra.push((
            "redis",
            map(vec![
                ("image", yaml(image.as_str())),
                (
                    "healthcheck",
                    map(vec![
                        ("test", list(&["CMD", "redis-cli", "ping"])),
                        ("interval", yaml("5s")),
                        ("timeout", yaml("3s")),
                        ("retries", yaml(20)),
                    ]),
                ),
            ]),
        ));
    }
    if !env.is_empty() {
        app.push(("environment", map(env)));
        let names: Vec<&str> = services.keys().map(String::as_str).collect();
        app.push(("depends_on", list(&names)));
    }
    let mut all = vec![("app", map(app))];
    all.extend(extra);
    let doc = map(vec![("services", map(all))]);
    format!(
        "# .anaya/compose.yml: the Anaya build environment, generated. Service wiring applies only inside these containers.\n{}",
        serde_yaml::to_string(&doc).unwrap_or_default()
    )
}

/// The `.anaya/README.md` text: what the files are, who wrote them and how Anaya runs them.
pub fn readme(toolchain: &Toolchain, services: &BTreeMap<String, Option<String>>, origin: RecipeSource) -> String {
    let named: Vec<String> = [
        toolchain.php.as_ref().map(|php| format!("PHP {php}")),
        toolchain.node.as_ref().map(|node| format!("Node {node}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let services = if services.is_empty() {
        "none".to_owned()
    } else {
        services
            .iter()
            .map(|(name, image)| match image {
                Some(image) => format!("`{name}` ({image})"),
                None => format!("`{name}`"),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    README_STUB
        .replace(
            "{{origin}}",
            if origin == RecipeSource::Repaired {
                "repaired"
            } else {
                "generated"
            },
        )
        .replace(
            "{{toolchain}}",
            &if named.is_empty() {
                "base image".to_owned()
            } else {
                named.join(", ")
            },
        )
        .replace("{{services}}", &services)
}

/// The lowercased value of a key in a .env file: quotes and a trailing `# comment` allowed.
fn env_value(env: &str, key: &str) -> Option<String> {
    for line in env.lines() {
        let line = line.trim_start();
        let Some(prefix) = line.get(..key.len()) else {
            continue;
        };
        if !prefix.eq_ignore_ascii_case(key) {
            continue;
        }
        let Some(rest) = line[key.len()..].trim_start().strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let (quote, body) = match rest.chars().next() {
            Some(q @ ('"' | '\'')) => (Some(q), &rest[1..]),
            _ => (None, rest),
        };
        let end = body
            .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '-'))
            .unwrap_or(body.len());
        let (value, mut tail) = body.split_at(end);
        if let Some(q) = quote {
            let Some(after) = tail.strip_prefix(q) else {
                continue;
            };
            tail = after;
        }
        let tail = tail.trim();
        if tail.is_empty() || tail.starts_with('#') {
            return Some(value.to_lowercase());
        }
    }
    None
}

fn json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(match serde_json::from_str::<Value>(&text) {
        Ok(value @ Value::Object(_)) => value,
        _ => Value::Object(Default::default()),
    })
}

/// major.minor of every lower bound or exact term: `^8.3`, `>=8.2`, `~8.1.0`, `8.2.*`.
fn lower_bounds(constraint: &str) -> Vec<(String, String)> {
    static TERM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(!=|<=?|>=?|\^|~|=)?\s*v?(\d+)(?:\.(\d+|\*|x))?(?:\.(?:\d+|\*|x))?").unwrap()
    });
    TERM.captures_iter(constraint)
        .filter(|found| {
            let op = found.get(1).map(|m| m.as_str()).unwrap_or("");
            !op.starts_with('<') && op != "!="
        })
        .map(|found| {
            let minor = found
                .get(3)
                .map(|m| m.as_str())
                .filter(|minor| minor.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or("0");
            (found[2].to_owned(), minor.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn php_follows_the_platform_then_the_requirement() {
        assert_eq!(php_version(&json!({"require": {"php": "^8.3"}})), "8.3");
        assert_eq!(php_version(&json!({"require": {"php": "^8.1|^8.4"}})), "8.4");
        assert_eq!(
            php_version(&json!({"require": {"php": ">=8.1 <8.5"}, "config": {"platform": {"php": "8.2.15"}}})),
            "8.2"
        );
        assert_eq!(php_version(&json!({"require": {"php": "^7.4"}})), DEFAULT_PHP);
        assert_eq!(php_version(&json!({})), DEFAULT_PHP);
    }

    #[test]
    fn constraints_admit_versions_like_composer_and_npm() {
        assert!(admits("^8.3", "8.4"));
        assert!(!admits("^8.3", "8.1"));
        assert!(admits("~8.1.0", "8.1"));
        assert!(!admits("~8.1.0", "8.2"));
        assert!(admits(">=8.1 <8.4", "8.3"));
        assert!(!admits(">=8.1 <8.4", "8.4"));
        assert!(admits("8.2.*", "8.2"));
        assert!(admits("^7.4|^8.0", "8.3"));
        assert!(admits("8.1 - 8.3", "8.3"));
        assert!(!admits("8.1 - 8.3", "8.4"));
        assert!(admits(">=20", "22"));
        assert!(!admits("^18", "22"));
        assert!(admits("*", "22"));
    }

    #[test]
    fn env_values_read_with_quotes_and_comments() {
        let env = "DB_CONNECTION='mysql' # local db\nREDIS_HOST=127.0.0.1\nCACHE_STORE=\"redis\" # fast\nBAD=\"open\n";
        assert_eq!(env_value(env, "DB_CONNECTION").as_deref(), Some("mysql"));
        assert_eq!(env_value(env, "CACHE_STORE").as_deref(), Some("redis"));
        assert_eq!(env_value(env, "REDIS_HOST").as_deref(), Some("127.0.0.1"));
        assert_eq!(env_value(env, "BAD"), None);
        assert_eq!(env_value(env, "MISSING"), None);
    }

    #[test]
    fn images_are_qualified_on_docker_hub() {
        assert_eq!(
            qualify_image("mysql:8.4").as_deref(),
            Some("docker.io/library/mysql:8.4")
        );
        assert_eq!(
            qualify_image("bitnami/redis").as_deref(),
            Some("docker.io/bitnami/redis")
        );
        assert_eq!(qualify_image("ghcr.io/acme/db:1").as_deref(), Some("ghcr.io/acme/db:1"));
        assert_eq!(qualify_image("${DB_IMAGE}"), None);
        assert_eq!(qualify_image(""), None);
    }

    #[test]
    fn extensions_include_what_locked_packages_require() {
        let lock = json!({
            "packages": [{"name": "spatie/image", "require": {"php": "^8.0", "ext-exif": "*"}}],
            "packages-dev": [{"name": "x/dev", "require": {"ext-xdebug": "*", "ext-sockets": "*"}}],
        });
        let found = extensions(&json!({"require": {"ext-gd": "*"}}), Some(&lock));
        assert!(found.contains(&"exif".to_owned()));
        assert!(found.contains(&"sockets".to_owned()));
        assert!(found.contains(&"gd".to_owned()));
        assert!(
            !found.contains(&"xdebug".to_owned()),
            "dev-only extensions stay skipped"
        );
    }
}
