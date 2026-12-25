//! Talking to `pg_dump` and `psql`. Credentials travel in libpq's environment variables, never in
//! the command line, where any local user could read them.

use laravel::config::database::{Database, Source};

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: Option<String>,
    pub database: String,
}

impl Target {
    pub fn from_url(raw: &str) -> Result<Self, String> {
        let url = url::Url::parse(raw).map_err(|_| "The database URL doesn't parse.".to_owned())?;
        if !matches!(url.scheme(), "postgres" | "postgresql") {
            return Err(format!("Backups need Postgres, not {}.", url.scheme()));
        }
        let decode = |text: &str| {
            url::form_urlencoded::parse(format!("x={text}").as_bytes())
                .next()
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default()
        };
        Ok(Self {
            host: url.host_str().unwrap_or("localhost").to_owned(),
            port: url.port().unwrap_or(5432),
            user: decode(url.username()),
            password: url.password().map(decode),
            database: url.path().trim_start_matches('/').to_owned(),
        })
    }

    /// The default connection's target.
    pub fn current() -> Result<Self, String> {
        let config = laravel::config().section::<Database>().clone();
        let connection = config
            .connections
            .get(&config.default)
            .ok_or_else(|| "No default database connection.".to_owned())?;
        match &connection.source {
            Source::Url(url) => Self::from_url(url),
            Source::Postgres(options) => Ok(Self {
                host: options.host.clone(),
                port: options.port,
                user: options.username.clone(),
                password: options.password.clone(),
                database: options.database.clone().unwrap_or_else(|| options.username.clone()),
            }),
            _ => Err("Backups need a Postgres connection.".to_owned()),
        }
    }

    pub fn envs(&self) -> Vec<(&'static str, String)> {
        let mut envs = vec![
            ("PGHOST", self.host.clone()),
            ("PGPORT", self.port.to_string()),
            ("PGUSER", self.user.clone()),
            ("PGDATABASE", self.database.clone()),
        ];
        if let Some(password) = &self.password {
            envs.push(("PGPASSWORD", password.clone()));
        }
        envs
    }
}

#[cfg(test)]
mod tests {
    use super::Target;

    #[test]
    fn urls_split_into_libpq_settings() {
        let target = Target::from_url("postgres://anaya:p%40ss@db.example.test:54320/anaya").unwrap();
        assert_eq!(target.host, "db.example.test");
        assert_eq!(target.port, 54320);
        assert_eq!(target.user, "anaya");
        assert_eq!(target.password.as_deref(), Some("p@ss"));
        assert_eq!(target.database, "anaya");
        assert!(target.envs().contains(&("PGPASSWORD", "p@ss".to_owned())));
        assert!(Target::from_url("mysql://x@y/z").is_err());
    }
}
