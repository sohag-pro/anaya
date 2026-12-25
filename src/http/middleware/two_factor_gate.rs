use laravel::auth::Auth;
use laravel::http::{Method, Next, middleware};
use laravel::prelude::*;

use crate::models::User;
use crate::two_factor::{MUST_ENROLL, PASSED, PENDING_REMEMBER, PENDING_USER, trusted};

/// Paths a signed-in user without a second factor may still reach, so that they can enroll one
/// or leave.
fn reachable_without_factor(path: &str) -> bool {
    path == "/logout" || path == "/settings/security" || path.starts_with("/settings/security/")
}

/// Holds every signed-in request, page visits and form posts alike, until the session has passed
/// a second factor. An account with no factor may only enroll one. A session that arrived by a
/// remember cookie on an untrusted browser is sent back through the challenge.
#[middleware]
pub async fn ensure_two_factor(
    auth: Auth<User>,
    session: Session,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(next.run(request).await);
    };

    if !user.has_second_factor().await? {
        if reachable_without_factor(request.path()) {
            return Ok(next.run(request).await);
        }
        session.flash(MUST_ENROLL, true);
        return Ok(Redirect::to("/settings/security").into_response());
    }

    if session.get::<bool>(PASSED).unwrap_or(false) {
        return Ok(next.run(request).await);
    }

    if trusted::is_trusted(&user, &request).await? {
        session.put(PASSED, true);
        return Ok(next.run(request).await);
    }

    let remember = auth.via_remember().await?;
    auth.logout_current_device().await?;
    if *request.method() == Method::GET {
        session.put("url.intended", request.full_url());
    }
    session.put(PENDING_USER, user.id);
    session.put(PENDING_REMEMBER, remember);

    Ok(Redirect::to("/login/two-factor").into_response())
}
