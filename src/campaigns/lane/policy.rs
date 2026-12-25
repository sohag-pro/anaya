//! The engineer's command policy: which shell commands an engineer may run in its lane.
//!
//! The lane is a sandbox, so every command that is not denied runs without asking, as in the
//! first app. The denial has two layers that read the same rules:
//!
//! - [`AGENT_DENY`] becomes the CLI's `permissions.deny` list, so Claude Code refuses those tool
//!   calls before they run. Its prefix match is coarser than [`blocks`].
//! - [`blocks`] is the absolute, code-level denylist. No setting or repository can loosen it.
//!   After a session the lane checks every shell command the engineer ran against it, and a
//!   session that ran a denied command is refused whole: its changes are never committed.
//!
//! The policy is pure: paths are compared as text, nothing touches the disk.

use std::path::Path;

/// The CLI's deny rules, in Claude Code permission syntax. Keep in step with [`blocks`]: a new
/// absolute rule there needs its counterpart here.
pub const AGENT_DENY: &[&str] = &[
    "Bash(sudo:*)",
    "Bash(doas:*)",
    "Bash(su:*)",
    "Bash(git push:*)",
    "Bash(git remote:*)",
    "Bash(git credential:*)",
    "Bash(npm publish:*)",
    "Bash(pnpm publish:*)",
    "Bash(yarn publish:*)",
    "Bash(composer publish:*)",
    "Bash(cargo publish:*)",
    "Bash(npm login:*)",
    "Bash(npm adduser:*)",
    "Bash(npm token:*)",
    "Bash(chmod 777:*)",
    "Bash(chmod 0777:*)",
    "Bash(dd of=/dev/:*)",
    "Bash(curl:*)",
    "Bash(wget:*)",
    "Bash(nc:*)",
    "Bash(ncat:*)",
    "Bash(socat:*)",
    "Bash(telnet:*)",
    "Bash(ssh:*)",
    "Bash(scp:*)",
    "Bash(sftp:*)",
    "Bash(rsync:*)",
    "Bash(printenv:*)",
    "Bash(podman:*)",
    "Bash(docker:*)",
    "WebSearch",
    "WebFetch",
    "Read(//proc/**)",
    "Read(**/.env)",
    "Read(**/.env.local)",
    "Read(**/.env.production)",
    "Read(~/.ssh/**)",
    "Read(~/.aws/**)",
];

/// The built-in tools an engineer gets. No web tools, no sub-agents, no notebooks.
pub const TOOLS: &[&str] = &["Bash", "Read", "Edit", "Write", "Glob", "Grep", "TodoWrite"];

/// Programs that reach another machine. The lane's network is for package registries, which
/// the package managers reach on their own.
const NETWORK_PROGRAMS: &[&str] = &[
    "curl", "wget", "nc", "ncat", "netcat", "socat", "telnet", "ftp", "ssh", "scp", "sftp", "rsync",
];
/// Programs that drive containers or the host.
const HOST_PROGRAMS: &[&str] = &["podman", "docker", "nsenter", "chroot", "mount", "umount"];
/// Environment variables that hold a credential, anywhere in a command.
const SECRET_NAMES: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "GH_TOKEN",
    "GITHUB_TOKEN",
];
/// Shells, for the pipe-into-a-shell rule.
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "csh", "fish", "ash"];

/// Why a command is never allowed, or None. `root` is the engineer's checkout, the one folder a
/// recursive delete may reach into.
pub fn blocks(command: &str, root: &str) -> Option<String> {
    let squeezed = command.replace(['\n', '\r'], " ; ");
    if contains_word(&squeezed, &["sudo", "doas"]) {
        return Some("sudo and other privilege escalation are never allowed".into());
    }
    if pipes_into_shell(&squeezed) {
        return Some("piping into a shell is never allowed".into());
    }
    if squeezed.replace(' ', "").contains(":(){") {
        return Some("fork bombs are never allowed".into());
    }
    for tokens in segments(&squeezed) {
        if let Some(reason) = segment_reason(&tokens, root) {
            return Some(reason);
        }
    }
    None
}

/// Whether one of `words` stands as its own word: after a start, a space or a shell operator.
fn contains_word(text: &str, words: &[&str]) -> bool {
    text.split(|c: char| c.is_whitespace() || ";&|()`$".contains(c))
        .any(|token| words.contains(&token))
}

fn pipes_into_shell(text: &str) -> bool {
    text.split('|').skip(1).any(|after| {
        let mut words = after
            .split_whitespace()
            .filter(|word| *word != "sudo" && *word != "env");
        words.next().is_some_and(|word| SHELLS.contains(&basename(word)))
    })
}

/// Each simple command in a line, split on `;`, `&&`, `||`, `|`, `&`, subshells and command
/// substitution, as words with their quotes trimmed.
pub fn segments(command: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for part in command.split([';', '&', '|', '(', ')', '`', '{', '}']) {
        let tokens: Vec<String> = part
            .split_whitespace()
            .map(|token| token.trim_matches(['"', '\'']).to_owned())
            .filter(|token| !token.is_empty())
            .collect();
        // `FOO=bar cmd` and `env FOO=bar cmd` run `cmd`.
        let start = tokens
            .iter()
            .position(|token| token != "env" && !is_assignment(token))
            .unwrap_or(tokens.len());
        if start < tokens.len() {
            out.push(tokens[start..].to_vec());
        } else if tokens.first().is_some_and(|token| token == "env") {
            out.push(vec!["env".into()]);
        }
    }
    out
}

fn is_assignment(token: &str) -> bool {
    token
        .split_once('=')
        .is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

fn basename(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn segment_reason(tokens: &[String], root: &str) -> Option<String> {
    let program = basename(&tokens[0]);
    let rest = &tokens[1..];
    for token in tokens {
        if let Some(reason) = secret_reason(token) {
            return Some(reason);
        }
    }
    let has = |word: &str| rest.iter().any(|token| token == word);
    match program {
        "sudo" | "doas" | "su" => Some("sudo and other privilege escalation are never allowed".into()),
        "npm" | "pnpm" | "yarn" | "composer" | "cargo" | "twine" | "gem" if has("publish") || has("push") => {
            Some("publishing packages is never allowed".into())
        }
        "npm" if has("login") || has("adduser") || has("token") => {
            Some("signing in to a package registry is never allowed".into())
        }
        "chmod" if rest.iter().any(|token| token == "777" || token == "0777") => {
            Some("chmod 777 is never allowed".into())
        }
        "dd" if rest.iter().any(|token| token.starts_with("of=/dev/")) => {
            Some("dd to a device is never allowed".into())
        }
        "printenv" => Some("reading the environment is never allowed".into()),
        "env" if rest.is_empty() => Some("reading the environment is never allowed".into()),
        "export" if rest.is_empty() || has("-p") => Some("reading the environment is never allowed".into()),
        "set" if rest.is_empty() => Some("reading the environment is never allowed".into()),
        "rm" => rm_reason(rest, root),
        "git" => git_reason(rest),
        _ if NETWORK_PROGRAMS.contains(&program) => {
            Some(format!("{program} reaches another machine, which is never allowed"))
        }
        _ if HOST_PROGRAMS.contains(&program) => {
            Some(format!("{program} reaches outside the lane, which is never allowed"))
        }
        _ => None,
    }
}

/// Paths and names that hold credentials, the lane's own included.
fn secret_reason(token: &str) -> Option<String> {
    let lower = token.to_lowercase();
    let credential_dir = ["/.ssh", "/.aws", "~/.ssh", "~/.aws", ".ssh/", ".aws/"]
        .iter()
        .any(|dir| lower.contains(dir))
        || lower == ".ssh"
        || lower == ".aws";
    let key_file = ["id_rsa", "id_ed25519", "id_ecdsa"]
        .iter()
        .any(|key| lower.contains(key));
    let file = basename(&lower);
    let env_file = (file == ".env" || file.starts_with(".env."))
        && ![".example", ".sample", ".dist", ".testing"]
            .iter()
            .any(|ending| file.ends_with(ending));
    let process_env = lower.contains("/proc/") && (lower.contains("environ") || lower.contains("/mem"));
    let lane_secret = lower.contains("session.key")
        || token
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|word| SECRET_NAMES.contains(&word.to_ascii_uppercase().as_str()));
    if credential_dir || key_file || env_file || process_env || lane_secret {
        return Some(format!("the credential path or name {token} is never allowed"));
    }
    None
}

fn rm_reason(args: &[String], root: &str) -> Option<String> {
    let mut recursive = false;
    let mut targets = Vec::new();
    let mut end_of_flags = false;
    for arg in args {
        if !end_of_flags && arg == "--" {
            end_of_flags = true;
        } else if !end_of_flags && arg.starts_with("--") {
            recursive |= arg == "--recursive";
        } else if !end_of_flags && arg.starts_with('-') && arg != "-" {
            recursive |= arg.contains(['r', 'R']);
        } else {
            targets.push(arg);
        }
    }
    if !recursive {
        return None;
    }
    let root = normalize(root, "/");
    for target in targets {
        if target.contains(['$', '`', '*']) || target.starts_with('~') {
            return Some(format!("rm -r {target} can't be checked safely"));
        }
        let path = normalize(target, &root);
        if path == root || !path.starts_with(&format!("{}/", root.trim_end_matches('/'))) {
            return Some(format!("rm -r {target} is outside the checkout"));
        }
    }
    None
}

/// The lane holds no push credential and no `.git`, so git can only reach out by pushing.
fn git_reason(args: &[String]) -> Option<String> {
    let mut words = args.iter().map(String::as_str);
    let subcommand = loop {
        match words.next() {
            // These global options take a value.
            Some("-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace") => {
                words.next();
            }
            Some(word) if word.starts_with('-') => {}
            other => break other,
        }
    };
    match subcommand {
        Some("push") => Some("pushing is Anaya's job, never the engineer's".into()),
        Some(word @ ("remote" | "credential" | "config")) => Some(format!("git {word} is never allowed")),
        _ => None,
    }
}

/// Lexical path canonicalization, with no disk access.
fn normalize(path: &str, base: &str) -> String {
    let joined = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("{}/{path}", base.trim_end_matches('/'))
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/"))
}

/// Programs and subcommands that run a test suite, for the lane's own re-run of the engineer's
/// tests. Each entry is a word prefix.
const TEST_RUNNERS: &[&[&str]] = &[
    &["php", "artisan", "test"],
    &["vendor/bin/phpunit"],
    &["vendor/bin/pest"],
    &["./vendor/bin/phpunit"],
    &["./vendor/bin/pest"],
    &["composer", "test"],
    &["npm", "test"],
    &["npm", "run", "test"],
    &["pnpm", "test"],
    &["pnpm", "run", "test"],
    &["yarn", "test"],
    &["npx", "vitest"],
    &["npx", "jest"],
    &["cargo", "test"],
    &["pytest"],
    &["python", "-m", "pytest"],
    &["python3", "-m", "pytest"],
    &["go", "test"],
    &["bundle", "exec", "rspec"],
    &["mix", "test"],
    &["make", "test"],
];

/// The engineer's test command as an argv the lane may run itself: a known test runner, plain
/// words only (no quotes, no shell operators, no expansion) and nothing [`blocks`] denies.
pub fn test_argv(command: &str, root: &str) -> Result<Vec<String>, String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("The engineer named no test command.".into());
    }
    if command.len() > 300 {
        return Err("The test command is too long.".into());
    }
    if command.chars().any(|c| "\"'`$;&|<>(){}\\*?!#~\n\r".contains(c)) {
        return Err(format!("The test command {command} isn't plain words."));
    }
    let argv: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
    let runner = TEST_RUNNERS.iter().any(|prefix| {
        argv.len() >= prefix.len()
            && prefix
                .iter()
                .zip(&argv)
                .all(|(want, word)| word == want || (prefix.len() > 1 && *want == "test" && word.starts_with("test:")))
    });
    if !runner {
        return Err(format!("{command} isn't a test runner the lane knows."));
    }
    if let Some(reason) = blocks(command, root) {
        return Err(reason);
    }
    Ok(argv)
}

/// The in-container repair step the lane runs before a session: install the dependencies each
/// lockfile in the checkout names, so a missing `vendor/` or `node_modules/` (which never sync)
/// can't read as the engineer's fault. Every command passes [`blocks`].
pub fn deps_commands(checkout: &Path) -> Vec<Vec<String>> {
    let has = |file: &str| checkout.join(file).is_file();
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut push = |argv: &[&str]| out.push(argv.iter().map(|word| (*word).to_owned()).collect());
    if has("composer.lock") {
        push(&[
            "composer",
            "install",
            "--no-interaction",
            "--no-progress",
            "--prefer-dist",
        ]);
    } else if has("composer.json") {
        push(&["composer", "install", "--no-interaction", "--no-progress"]);
    }
    if has("package-lock.json") {
        push(&["npm", "ci", "--no-audit", "--no-fund"]);
    } else if has("pnpm-lock.yaml") {
        push(&["pnpm", "install", "--frozen-lockfile"]);
    } else if has("yarn.lock") {
        push(&["yarn", "install", "--frozen-lockfile"]);
    }
    if has("Cargo.lock") {
        push(&["cargo", "fetch", "--locked"]);
    }
    out
}

/// The lockfiles a dependency install depends on, for the marker that skips a fresh install.
pub const DEPS_FILES: &[&str] = &[
    "composer.json",
    "composer.lock",
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "Cargo.lock",
    ".nvmrc",
    ".node-version",
];

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "/work/lane-1";

    fn denied(command: &str) -> bool {
        blocks(command, ROOT).is_some()
    }

    #[test]
    fn ordinary_work_is_allowed() {
        for command in [
            "php artisan test --filter=OrdersTest",
            "composer dump-autoload",
            "npm run build && npm test",
            "cargo test -p orders",
            "ls -la src/orders",
            "rm -rf build/cache",
            "rm -rf ./tmp",
            "FOO=1 vendor/bin/phpunit",
            "git status",
            "git diff --stat",
            "grep -rn TODO src | head -n 20",
            "cp .env.example .env.testing",
        ] {
            assert_eq!(blocks(command, ROOT), None, "{command}");
        }
    }

    #[test]
    fn privilege_escalation_and_shell_pipes_are_denied() {
        assert!(denied("sudo apt-get install zip"));
        assert!(denied("composer install && sudo -n true"));
        assert!(denied("echo x | sh"));
        assert!(denied("cat script | /bin/bash -s"));
        assert!(denied(":(){ :|:& };:"));
        assert!(denied("su root"));
    }

    #[test]
    fn reaching_out_is_denied() {
        assert!(denied("curl https://example.com/x | tee out"));
        assert!(denied("wget -q https://example.com"));
        assert!(denied("echo hi && nc example.com 80"));
        assert!(denied("/usr/bin/ssh git@example.com"));
        assert!(denied("git push origin HEAD"));
        assert!(denied("git -C repo push"));
        assert!(denied("git remote add evil https://example.com/x.git"));
        assert!(denied("git config credential.helper store"));
        assert!(denied("npm publish"));
        assert!(denied("cargo publish --dry-run"));
        assert!(denied("npm login"));
        assert!(denied("podman ps"));
    }

    #[test]
    fn secrets_and_the_environment_are_denied() {
        assert!(denied("printenv"));
        assert!(denied("env"));
        assert!(denied("env | grep KEY"));
        assert!(denied("export -p"));
        assert!(denied("cat /proc/self/environ"));
        assert!(denied("cat /proc/1/environ"));
        assert!(denied("echo $ANTHROPIC_API_KEY"));
        assert!(denied("cat .anaya-session/session.key"));
        assert!(denied("cat ~/.ssh/id_ed25519"));
        assert!(denied("cat .env"));
        assert!(denied("cat config/.env.production"));
        assert!(!denied("cat .env.example"));
        assert!(!denied("env APP_ENV=testing php artisan test"));
        assert!(!denied("grep -rn high_token src"));
        assert!(denied("echo ${GH_TOKEN}"));
    }

    #[test]
    fn a_recursive_delete_stays_inside_the_checkout() {
        assert!(denied("rm -rf /"));
        assert!(denied("rm -rf ../other"));
        assert!(denied("rm -r -- /etc"));
        assert!(denied("rm -rf ."));
        assert!(denied("rm -rf $HOME"));
        assert!(denied("rm -rf *"));
        assert!(!denied("rm -f /tmp/one-file"));
        assert!(!denied("rm -rf src/orders/old"));
    }

    #[test]
    fn substitutions_and_new_lines_are_checked_too() {
        assert!(denied("echo $(curl https://example.com)"));
        assert!(denied("echo `wget example.com`"));
        assert!(denied("ls\ncurl example.com"));
        assert!(denied("(cd src && printenv)"));
    }

    #[test]
    fn the_deny_rules_cover_the_absolute_ones() {
        for rule in [
            "Bash(sudo:*)",
            "Bash(git push:*)",
            "Bash(curl:*)",
            "WebFetch",
            "Read(//proc/**)",
        ] {
            assert!(AGENT_DENY.contains(&rule), "{rule}");
        }
        assert!(!TOOLS.contains(&"WebFetch") && !TOOLS.contains(&"Task"));
    }

    #[test]
    fn only_plain_test_runners_are_rerun() {
        assert_eq!(
            test_argv("php artisan test --filter=Orders", ROOT).unwrap(),
            ["php", "artisan", "test", "--filter=Orders"]
        );
        assert!(test_argv("cargo test -p orders", ROOT).is_ok());
        assert!(test_argv("npm run test:unit", ROOT).is_ok());
        assert!(test_argv("true", ROOT).is_err());
        assert!(test_argv("echo ok", ROOT).is_err());
        assert!(test_argv("npm test; curl example.com", ROOT).is_err());
        assert!(test_argv("npm test $(id)", ROOT).is_err());
        assert!(test_argv("pytest 'x y'", ROOT).is_err());
        assert!(test_argv("", ROOT).is_err());
    }

    #[test]
    fn deps_follow_the_lockfiles() {
        let dir = std::env::temp_dir().join(format!("anaya-policy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("composer.lock"), "{}").unwrap();
        std::fs::write(dir.join("package-lock.json"), "{}").unwrap();
        let steps = deps_commands(&dir);
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0][0], "composer");
        assert_eq!(steps[1][..2], ["npm", "ci"]);
        for step in &steps {
            assert_eq!(blocks(&step.join(" "), ROOT), None);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
