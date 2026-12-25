#!/bin/sh
# anaya-session.sh: one engineer session in a mission's build environment.
#
# Runs in the environment's `app` container, in the task's workspace slot (/work/<slot>), which
# Anaya synced up from its own checkout of the task. POSIX sh only, and no network calls of its
# own. Installed on the runner by `cargo run -- missions:engineer-kit` next to the pinned Claude
# Code CLI, and copied into the container at /anaya-agent before every session.
#
# Inputs, all under .anaya-session/ in the slot:
#   TASK.md system.md settings.json schema.json
#   session.env  SESSION_ID MODEL EFFORT BUDGET_USD WALL_SECONDS ROUTE=api|subscription
#                CREDPROXY=<gateway>:<port> MAX_STREAM
#   session.key  the credential proxy's key for this session alone, deleted once read. The lane
#                never holds a Claude credential: ANTHROPIC_BASE_URL is the proxy, which swaps
#                the key for the real one and forwards only the Messages API.
#
# Output goes to stdout, never to a file the engineer could rewrite: the CLI's stream-json
# events, cut at MAX_STREAM bytes, then `@@ANAYA_EXIT@@ <code>`. A start failure prints
# `@@ANAYA_FAIL@@ <reason>` and exits 3. The CLI's stderr tail follows on stderr.
#
# Test-only overrides, honoured only when set: ANAYA_SESSION_DIR, ANAYA_AGENT_BIN.
set -u
umask 022

S="${ANAYA_SESSION_DIR:-$PWD/.anaya-session}"
AGENT="${ANAYA_AGENT_BIN:-/anaya-agent/claude}"
PROMPT="Read .anaya-session/TASK.md, do the task under the rules you were given, then return the result object."
TOOLS="Bash,Read,Edit,Write,Glob,Grep,TodoWrite"

fail() {
  printf '@@ANAYA_FAIL@@ %s\n' "$1"
  exit 3
}

[ -r "$S/session.env" ] || fail no_session_env
# shellcheck disable=SC1091
. "$S/session.env"
for v in SESSION_ID MODEL EFFORT BUDGET_USD WALL_SECONDS ROUTE CREDPROXY MAX_STREAM; do
  eval "val=\${$v:-}"
  [ -n "$val" ] || fail "missing_$v"
done
case "$ROUTE" in api|subscription) ;; *) fail bad_route ;; esac

[ -s "$S/session.key" ] || fail no_session_key
KEY="$(cat "$S/session.key")"
rm -f "$S/session.key"
case "$KEY" in ""|*[!0-9a-f]*) fail bad_session_key ;; esac
[ -x "$AGENT" ] || fail no_cli

HOME="$S/home"
mkdir -p "$HOME" || fail no_home
export HOME
export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1 DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1
unset ANTHROPIC_API_KEY CLAUDE_CODE_OAUTH_TOKEN ANTHROPIC_AUTH_TOKEN GH_TOKEN GITHUB_TOKEN
ANTHROPIC_BASE_URL="http://$CREDPROXY"
export ANTHROPIC_BASE_URL
if [ "$ROUTE" = "subscription" ]; then
  CLAUDE_CODE_OAUTH_TOKEN="$KEY"
  export CLAUDE_CODE_OAUTH_TOKEN
else
  ANTHROPIC_API_KEY="$KEY"
  export ANTHROPIC_API_KEY
fi
unset KEY

# --setting-sources user with an empty HOME: the repository's own .claude settings and hooks
# never load. --strict-mcp-config: nor its MCP servers. --permission-mode dontAsk: a tool the
# settings don't allow is refused, never asked about.
{
  timeout -k 30 "$WALL_SECONDS" "$AGENT" -p "$PROMPT" \
    --output-format stream-json --verbose \
    --model "$MODEL" --effort "$EFFORT" \
    --max-budget-usd "$BUDGET_USD" \
    --tools "$TOOLS" \
    --permission-mode dontAsk \
    --settings "$S/settings.json" \
    --setting-sources user \
    --strict-mcp-config \
    --disable-slash-commands \
    --append-system-prompt-file "$S/system.md" \
    --json-schema "$(cat "$S/schema.json")" \
    --no-session-persistence \
    < /dev/null 2> "$S/stderr.log"
  printf '\n@@ANAYA_EXIT@@ %s\n' "$?"
} | head -c "$MAX_STREAM"
tail -c 4000 "$S/stderr.log" >&2
rm -f "$S/stderr.log"
exit 0
