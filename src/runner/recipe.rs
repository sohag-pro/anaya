//! A repository's `.anaya/` recipe: the `app` Dockerfile, the compose file with its services and
//! a README. The committed `.anaya/` wins when it has both a Dockerfile and a compose.yml; else one
//! is generated from the checkout's stack.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::generator;
use crate::models::RecipeSource;

/// The image tag prefix every environment image carries.
pub const IMAGE_PREFIX: &str = "localhost/anaya-env:";

/// What the recipe builds on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toolchain {
    pub php: Option<String>,
    pub node: Option<String>,
    /// PHP extensions, for a generated recipe only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub dockerfile: String,
    pub compose: String,
    pub readme: String,
    pub source: RecipeSource,
    /// Every service but `app`, with its image. None when it builds from a Dockerfile.
    pub services: BTreeMap<String, Option<String>>,
    pub toolchain: Toolchain,
}

impl Recipe {
    /// Covers only what changes the running environment: the Dockerfile and the compose file.
    pub fn hash(&self) -> String {
        hash(&self.dockerfile, &self.compose)
    }

    /// Content-addressed: every environment with the same recipe shares the image.
    pub fn image_tag(&self) -> String {
        format!("{IMAGE_PREFIX}{}", &self.hash()[..16])
    }

    /// The files written to the recipe folder, as relative path and contents.
    pub fn files(&self) -> Vec<(String, String)> {
        vec![
            ("Dockerfile".into(), self.dockerfile.clone()),
            ("compose.yml".into(), self.compose.clone()),
            ("README.md".into(), self.readme.clone()),
        ]
    }

    /// A recipe from its text, with its services and toolchain read from it.
    pub fn from_text(dockerfile: &str, compose: &str, readme: &str, source: RecipeSource) -> Recipe {
        Recipe {
            dockerfile: dockerfile.to_owned(),
            compose: compose.to_owned(),
            readme: readme.to_owned(),
            source,
            services: services(compose),
            toolchain: toolchain(dockerfile),
        }
    }

    /// Whether the text is there at all. An environment that never built has an empty one.
    pub fn is_empty(&self) -> bool {
        self.dockerfile.trim().is_empty() || self.compose.trim().is_empty()
    }
}

pub fn hash(dockerfile: &str, compose: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(dockerfile.as_bytes());
    digest.update([0u8]);
    digest.update(compose.as_bytes());
    hex::encode(digest.finalize())
}

/// The recipe for a checkout: its committed `.anaya/`, else a generated one.
pub fn resolve(checkout: &Path) -> std::io::Result<Recipe> {
    let dir = checkout.join(".anaya");
    let dockerfile = dir.join("Dockerfile");
    let compose = dir.join("compose.yml");
    if !dockerfile.is_file() || !compose.is_file() {
        return Ok(generator::generate(checkout));
    }
    let readme = std::fs::read_to_string(dir.join("README.md")).unwrap_or_default();
    Ok(Recipe::from_text(
        &std::fs::read_to_string(dockerfile)?,
        &std::fs::read_to_string(compose)?,
        &readme,
        RecipeSource::Base,
    ))
}

fn services(compose: &str) -> BTreeMap<String, Option<String>> {
    let Ok(doc) = serde_yaml::from_str::<serde_yaml::Value>(compose) else {
        return BTreeMap::new();
    };
    let Some(serde_yaml::Value::Mapping(services)) = doc.get("services") else {
        return BTreeMap::new();
    };
    services
        .iter()
        .filter_map(|(name, service)| {
            let name = yaml_key(name)?;
            (name != "app").then(|| {
                let image = service.get("image").and_then(|image| image.as_str()).map(str::to_owned);
                (name, image)
            })
        })
        .collect()
}

/// A best-effort read of the toolchain from the Dockerfile's base images.
fn toolchain(dockerfile: &str) -> Toolchain {
    static PHP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mi)^FROM\s+\S*php:(\d+\.\d+)").unwrap());
    static NODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mi)^FROM\s+\S*node:(\d+)").unwrap());
    static NODE_DIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"nodejs\.org/dist/latest-v(\d+)\.x").unwrap());
    Toolchain {
        php: PHP.captures(dockerfile).map(|found| found[1].to_owned()),
        node: NODE
            .captures(dockerfile)
            .or_else(|| NODE_DIST.captures(dockerfile))
            .map(|found| found[1].to_owned()),
        extensions: None,
    }
}

/// A YAML mapping key as text: strings, and numbers as YAML writes them.
pub fn yaml_key(key: &serde_yaml::Value) -> Option<String> {
    match key {
        serde_yaml::Value::String(text) => Some(text.clone()),
        serde_yaml::Value::Number(number) => Some(number.to_string()),
        serde_yaml::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_covers_only_the_dockerfile_and_compose() {
        let a = Recipe::from_text("FROM x", "services: {}\n", "readme one", RecipeSource::Base);
        let b = Recipe::from_text("FROM x", "services: {}\n", "readme two", RecipeSource::Generated);
        assert_eq!(a.hash(), b.hash());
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
    fn a_committed_recipe_names_its_services_and_toolchain() {
        let recipe = Recipe::from_text(
            "FROM docker.io/library/php:8.4-cli\n",
            "services:\n  app:\n    build: .\n  postgres:\n    image: docker.io/library/postgres:17\n",
            "",
            RecipeSource::Base,
        );
        assert_eq!(
            recipe.services,
            BTreeMap::from([("postgres".to_owned(), Some("docker.io/library/postgres:17".to_owned()))])
        );
        assert_eq!(recipe.toolchain.php.as_deref(), Some("8.4"));
        assert_eq!(recipe.toolchain.node, None);
    }
}
