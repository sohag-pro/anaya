pub mod passkeys;
pub mod sudo;
pub mod totp;
pub mod trusted;

/// The user who passed the password step and still owes a second factor.
pub const PENDING_USER: &str = "two_factor.pending_user";
/// Whether that user ticked "Keep me signed in".
pub const PENDING_REMEMBER: &str = "two_factor.remember";
/// Set once this session has passed the second factor, or skipped it on a trusted browser.
pub const PASSED: &str = "two_factor.passed";
/// Flashed when the gate sends a user without a factor to Settings → Security.
pub const MUST_ENROLL: &str = "must_enroll";
