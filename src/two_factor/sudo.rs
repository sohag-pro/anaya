//! The sudo window: after the operator re-enters their password, they may change sign-in factors
//! for ten minutes.

use laravel::prelude::Session;

const KEY: &str = "auth.password_confirmed_at";
const WINDOW_SECONDS: i64 = 10 * 60;

fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

pub fn open(session: &Session) {
    session.put(KEY, now());
}

pub fn close(session: &Session) {
    session.forget(KEY);
}

/// Seconds left in the window, or `None` once it has closed.
pub fn remaining(session: &Session) -> Option<i64> {
    let confirmed_at = session.get::<i64>(KEY)?;
    let left = confirmed_at + WINDOW_SECONDS - now();
    (left > 0).then_some(left)
}

pub fn is_open(session: &Session) -> bool {
    remaining(session).is_some()
}
