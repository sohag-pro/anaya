//! Session keys for the runner's credential proxy (`anaya-credproxy`, from the agent kit).
//!
//! A lane never holds the owner's Anthropic key or subscription token. Its CLI talks to
//! `http://<env gateway>:<port>` with a random 64-hex key as its "credential"; the proxy swaps
//! that key for the real credential of the key's route and forwards only `POST /v1/messages`
//! (and `count_tokens`) to the Anthropic API. A key is bound to the lane container's address and
//! expires at the session's deadline; the lane revokes it when the session ends.
//!
//! Everything reaches the proxy's tmpfs through `podman exec -i` stdin: the real credential and
//! the key are never on an argv, never in a log and never in the database. Only the key's
//! sha256 is kept, to say which key a session had.

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::runner::engine::{Engine, EngineError, ExecResult};
use crate::runner::orphans::CREDPROXY_CONTAINER;

/// The proxy's state folder, a tmpfs inside its container.
pub const STATE_DIR: &str = "/run/anaya-cred";
const TIMEOUT: u64 = 30;

/// Which real credential the proxy uses for a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Api,
    Subscription,
}

impl Route {
    pub fn key(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Subscription => "subscription",
        }
    }
}

/// A fresh session key: 64 lowercase hex characters.
pub fn new_key() -> String {
    // 64 letters and digits from the OS's random source hold about 380 bits; hashing them gives
    // the hex shape the proxy expects.
    fingerprint(&laravel::str::random(64))
}

pub fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// Dotted IPv4, as the proxy compares it.
pub fn valid_ip(ip: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>()
        .is_ok_and(|parsed| parsed.to_string() == ip)
}

/// sha256 of a key, the only trace of it Anaya keeps.
pub fn fingerprint(key: &str) -> String {
    hex::encode(Sha256::digest(key.as_bytes()))
}

/// The shell script that writes the credential and the key binding, from stdin, atomically and
/// readable by root only.
pub fn issue_script(route: Route) -> String {
    let route = route.key();
    format!(
        "set -eu; umask 077; d={STATE_DIR}; \
         IFS= read -r k; IFS= read -r c; IFS= read -r j; \
         case \"$k\" in \"\"|*[!0-9a-f]*) echo bad key >&2; exit 65;; esac; [ \"${{#k}}\" -eq 64 ] || {{ echo bad key >&2; exit 65; }}; \
         [ -n \"$c\" ] || {{ echo empty credential >&2; exit 65; }}; \
         mkdir -p \"$d/cred\" \"$d/keys\"; \
         printf \"%s\" \"$c\" > \"$d/cred/.{route}.$$\"; mv -f \"$d/cred/.{route}.$$\" \"$d/cred/{route}\"; \
         printf \"%s\" \"$j\" > \"$d/keys/.$k.$$\"; mv -f \"$d/keys/.$k.$$\" \"$d/keys/$k\""
    )
}

/// Deletes the key files bound to the session named on stdin.
pub fn revoke_script() -> String {
    format!(
        "set -u; IFS= read -r id; case \"$id\" in \"\"|*[!0-9a-z-]*) exit 65;; esac; \
         for f in {STATE_DIR}/keys/*; do [ -f \"$f\" ] || continue; \
         case \"$(cat \"$f\")\" in *\"\\\"session\\\":\\\"$id\\\"\"*) rm -f \"$f\";; esac; done; exit 0"
    )
}

/// Removes keys past their deadline, for the reaper and the installer.
pub fn sweep_script() -> String {
    format!(
        "set -u; now=$(date +%s); for f in {STATE_DIR}/keys/*; do [ -f \"$f\" ] || continue; \
         e=$(sed -n 's/.*\"expires\":\\([0-9][0-9]*\\).*/\\1/p' \"$f\"); \
         if [ -z \"$e\" ] || [ \"$e\" -le \"$now\" ]; then rm -f \"$f\"; fi; done; exit 0"
    )
}

/// The binding the proxy checks on every request.
pub fn binding(route: Route, ip: &str, expires: i64, session: &str) -> String {
    json!({ "route": route.key(), "ip": ip, "expires": expires, "session": session }).to_string()
}

fn argv(script: String) -> Vec<String> {
    vec![
        "exec".into(),
        "-i".into(),
        CREDPROXY_CONTAINER.into(),
        "sh".into(),
        "-c".into(),
        script,
    ]
}

/// Text fit to show and store: no key, never the credential.
fn clean(text: &str, credential: &str) -> String {
    let mut text = text.to_owned();
    if !credential.is_empty() {
        text = text.replace(credential, "[credential]");
    }
    let mut out = String::new();
    let mut run = String::new();
    for c in text.chars() {
        if c.is_ascii_hexdigit() {
            run.push(c);
            continue;
        }
        out.push_str(if run.len() >= 32 { "[key]" } else { &run });
        run.clear();
        out.push(c);
    }
    out.push_str(if run.len() >= 32 { "[key]" } else { &run });
    crate::campaigns::clip(&out, 300)
}

/// Writes the route's credential and a fresh key bound to `ip` until `expires` into the proxy,
/// and returns the key. An error is safe to show: it never holds the key or the credential.
pub async fn issue(
    engine: &dyn Engine,
    route: Route,
    credential: &str,
    ip: &str,
    expires: i64,
    session: &str,
) -> Result<String, String> {
    let credential = credential.trim();
    if credential.is_empty() {
        return Err(format!("No credential is set for the {} route.", route.key()));
    }
    if credential.contains(['\r', '\n', '\0']) {
        return Err(format!(
            "The {} credential holds a line break, so it isn't sent.",
            route.key()
        ));
    }
    if !valid_ip(ip) {
        return Err("The lane's address isn't an IPv4 address.".into());
    }
    let key = new_key();
    let input = format!("{key}\n{credential}\n{}\n", binding(route, ip, expires, session));
    let result = engine.podman(&argv(issue_script(route)), Some(&input), TIMEOUT).await;
    match result {
        Ok(ExecResult { exit_code: 0, .. }) => Ok(key),
        Ok(result) => Err(format!(
            "The credential proxy refused the session key (exit {}): {}",
            result.exit_code,
            clean(&result.stderr, credential)
        )),
        Err(error) => Err(format!(
            "The credential proxy can't be reached: {}",
            clean(&error.to_string(), credential)
        )),
    }
}

/// Deletes every key bound to `session`. Never fails: a key left behind expires anyway.
pub async fn revoke(engine: &dyn Engine, session: &str) {
    let result: Result<ExecResult, EngineError> = engine
        .podman(&argv(revoke_script()), Some(&format!("{session}\n")), TIMEOUT)
        .await;
    match result {
        Ok(result) if result.successful() => {}
        Ok(result) => tracing::warn!(session, exit = result.exit_code, "revoking a session key failed"),
        Err(error) => tracing::warn!(session, %error, "revoking a session key failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_addresses_are_checked() {
        let key = new_key();
        assert!(valid_key(&key), "{key}");
        assert_ne!(key, new_key());
        assert!(!valid_key("abc"));
        assert!(valid_ip("10.89.3.7"));
        assert!(!valid_ip("10.89.3.07"));
        assert!(!valid_ip("10.89.3.7; rm -rf /"));
        assert_eq!(fingerprint(&key).len(), 64);
    }

    #[test]
    fn the_scripts_read_secrets_from_stdin_only() {
        let script = issue_script(Route::Api);
        assert!(script.contains("IFS= read -r k; IFS= read -r c"));
        assert!(script.contains("cred/api"));
        assert!(script.contains("umask 077"));
        assert!(revoke_script().contains("read -r id"));
        assert!(sweep_script().contains("expires"));
        let bound = binding(Route::Subscription, "10.89.3.7", 1_700_000_000, "c3-t2-a1");
        assert_eq!(
            bound,
            r#"{"route":"subscription","ip":"10.89.3.7","expires":1700000000,"session":"c3-t2-a1"}"#
        );
    }

    fn sh(script: &str, dir: &std::path::Path, input: &str) -> bool {
        use std::io::Write;
        let script = script.replace(STATE_DIR, &dir.to_string_lossy());
        let mut child = std::process::Command::new("sh")
            .args(["-c", &script])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        child.wait().unwrap().success()
    }

    #[test]
    fn the_scripts_issue_and_revoke_a_key() {
        let dir = std::env::temp_dir().join(format!("anaya-credproxy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let key = new_key();
        let bound = binding(Route::Api, "10.89.3.7", 4_000_000_000, "c3-t2-a1");
        assert!(sh(
            &issue_script(Route::Api),
            &dir,
            &format!("{key}\nsk-test\n{bound}\n")
        ));
        assert_eq!(std::fs::read_to_string(dir.join("cred/api")).unwrap(), "sk-test");
        assert_eq!(std::fs::read_to_string(dir.join("keys").join(&key)).unwrap(), bound);
        assert!(!sh(&issue_script(Route::Api), &dir, "not-a-key\nsk-test\n{}\n"));
        assert!(sh(&revoke_script(), &dir, "c3-t2-a9\n"));
        assert!(dir.join("keys").join(&key).exists(), "another session's key stays");
        assert!(sh(&revoke_script(), &dir, "c3-t2-a1\n"));
        assert!(!dir.join("keys").join(&key).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn errors_never_show_the_key_or_the_credential() {
        let key = "a".repeat(64);
        let said = clean(&format!("refused {key} with sk-ant-secret"), "sk-ant-secret");
        assert_eq!(said, "refused [key] with [credential]");
    }
}
