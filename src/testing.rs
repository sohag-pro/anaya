use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("SEARCH_ENGINE", "database"),
            ("SESSION_DRIVER", "memory"),
            ("SMS_SENDER", "log"),
            ("WORKFLOW_STORE", "memory"),
            ("WEBPUSH_VAPID_PUBLIC_KEY", ""),
            ("WEBPUSH_VAPID_PRIVATE_KEY", ""),
            ("ONEUPTIME_URL", ""),
            ("ONEUPTIME_PROJECT_ID", ""),
            ("ONEUPTIME_API_KEY", ""),
            ("TRUENAS_HOST", ""),
            ("TRUENAS_API_KEY", ""),
            ("TRUENAS_PROBE_TOKEN", ""),
            ("MIKROTIK_HOST", ""),
            ("MIKROTIK_USER", ""),
            ("MIKROTIK_PASSWORD", ""),
            ("GRID_INGEST_TOKEN", ""),
            ("SMS_INGEST_TOKEN", ""),
            ("SMS_RETENTION_DAYS", "180"),
            ("SMS_OTP_RETENTION_DAYS", "2"),
            ("WHATSAPP_PHONE_NUMBER_ID", ""),
            ("WHATSAPP_ACCESS_TOKEN", ""),
            ("WHATSAPP_APP_SECRET", ""),
            ("WHATSAPP_VERIFY_TOKEN", ""),
            ("WHATSAPP_OWNER_NUMBER", ""),
            ("WHATSAPP_GRAPH_URL", "https://graph.example.test"),
            ("RUNNER_ENABLED", "false"),
            ("RUNNER_HOST", ""),
            ("RUNNER_KEY", ""),
            ("ENGINEER_ENABLED", "false"),
            ("ENGINEER_CLI_VERSION", ""),
            ("ENGINEER_CLI_SOURCE", ""),
            ("ENGINEER_LANES_DIR", ""),
            ("BACKUP_ARCHIVE_PASSWORD", ""),
            ("BACKUP_GDRIVE_CLIENT_ID", ""),
            ("BACKUP_GDRIVE_CLIENT_SECRET", ""),
            ("BACKUP_DRIVE_RETRY_SECONDS", "0"),
            ("CAR_TRACKER_URL", ""),
            ("CAR_TRACKER_API_HASH", ""),
            ("CAR_TRACKER_EMAIL", ""),
            ("CAR_TRACKER_PASSWORD", ""),
            ("OPENROUTER_API_KEY", ""),
            ("OPENROUTER_BASE_URL", "https://openrouter.example.test/api/v1"),
            ("MONEY_FX_URL", "https://fx.example.test/latest/{base}"),
            ("ANTHROPIC_API_KEY", ""),
            ("CLAUDE_CODE_OAUTH_TOKEN", ""),
            ("CLAUDE_LIMITS_CONFIG_DIR", ""),
            ("CLAUDE_LIMITS_USE_DEFAULT_LOGIN", "false"),
            ("CLAUDE_SSH_TARGET", ""),
            ("CLAUDE_API_RETRY_SECONDS", "0"),
            ("LLM_MODELS", "first:free,second:free"),
            ("LLM_VISION_MODELS", "eyes:free"),
            ("AI_EMBEDDINGS_PROVIDER", "ollama"),
            ("OLLAMA_URL", "http://ollama.example.test/v1"),
        ])
        .refresh_database()
}
