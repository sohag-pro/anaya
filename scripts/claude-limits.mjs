// Prints the Claude plan-limit windows (five-hour, weekly, per-model, extra spend) as JSON.
//
// Starts the Claude Code CLI through the Agent SDK with a prompt stream that never yields, so no
// message reaches the model: only the CLI's own usage data is read, then the session is aborted.
// Auth comes from the environment Anaya passes (CLAUDE_CONFIG_DIR for the probe's own login).
//
// The Agent SDK (`@anthropic-ai/claude-agent-sdk`) must be installed where this runs. Without it
// the probe reports a failure instead of crashing.
//
// Output: {"ok":true,"subscription_type":...,"rate_limits_available":...,"rate_limits":{...}}
//     or: {"ok":false,"error":"..."}

const abort = new AbortController();
const timeoutMs = Number(process.env.CLAUDE_LIMITS_TIMEOUT_MS || 45000);
const timer = setTimeout(() => abort.abort(), timeoutMs);

// A prompt stream that never yields, so nothing is sent to the model.
// oxlint-disable-next-line require-yield
async function* silent() {
  await new Promise((resolve) => abort.signal.addEventListener('abort', resolve, { once: true }));
}

function done(payload, code = 0) {
  clearTimeout(timer);
  if (!abort.signal.aborted) abort.abort();
  process.stdout.write(JSON.stringify(payload));
  process.exit(code);
}

try {
  let sdk;
  try {
    sdk = await import('@anthropic-ai/claude-agent-sdk');
  } catch {
    done({ ok: false, error: 'The Claude Agent SDK is not installed.' }, 1);
  }
  const options = { abortController: abort, settingSources: [], persistSession: false };
  if (process.env.CLAUDE_BINARY_PATH) options.pathToClaudeCodeExecutable = process.env.CLAUDE_BINARY_PATH;

  const q = sdk.query({ prompt: silent(), options });
  await q.initializationResult();
  const usage = await q.usage_EXPERIMENTAL_MAY_CHANGE_DO_NOT_RELY_ON_THIS_API_YET({ skipBehaviors: true });

  done({
    ok: true,
    subscription_type: usage.subscription_type ?? null,
    rate_limits_available: Boolean(usage.rate_limits_available),
    rate_limits: usage.rate_limits ?? null,
  });
} catch (e) {
  done({ ok: false, error: String(e?.message || e).slice(0, 300) }, 1);
}
