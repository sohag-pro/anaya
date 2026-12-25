//! Adding and removing passkeys on Settings → Security. Both need the sudo window.

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::json;
use webauthn_rs::prelude::RegisterPublicKeyCredential;

use crate::models::{Passkey, User};
use crate::two_factor::{PASSED, passkeys, sudo};

const NAME_LIMIT: usize = 80;

#[derive(Deserialize)]
struct AddPasskey {
    #[serde(default)]
    name: String,
    credential: RegisterPublicKeyCredential,
}

fn refused(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "message": message }))).into_response()
}

fn sudo_expired() -> Response {
    refused(StatusCode::LOCKED, "Confirm your password to change passkeys.")
}

/// A label for the list. A blank one becomes "Passkey added" and the date.
fn label(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return format!("Passkey added {}", laravel::now().strftime("%-d %b %Y"));
    }
    name.chars().take(NAME_LIMIT).collect()
}

pub async fn options(user: Authenticated<User>, session: Session) -> laravel::Result<Response> {
    if !sudo::is_open(&session) {
        return Ok(sudo_expired());
    }
    Ok(Json(passkeys::start_registration(&user, &session).await?).into_response())
}

pub async fn store(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<Response> {
    if !sudo::is_open(&session) {
        return Ok(sudo_expired());
    }
    let Ok(body) = serde_json::from_value::<AddPasskey>(request.json::<serde_json::Value>()?) else {
        return Ok(refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Your browser sent an answer Anaya couldn't read.",
        ));
    };
    let Some(credential) = passkeys::finish_registration(&session, &body.credential)? else {
        return Ok(refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "That passkey couldn't be verified. Try again.",
        ));
    };

    let name = label(&body.name);
    create!(Passkey {
        user_id: user.id,
        name: &name,
        credential_id: passkeys::credential_key(credential.cred_id()),
        credential: serde_json::to_string(&credential)?,
    })
    .await?;
    // Enrolling the first factor counts as passing it on this browser.
    session.put(PASSED, true);
    session.flash("status", format!("Passkey added: {name}."));

    Ok(Json(json!({ "name": name })).into_response())
}

pub async fn destroy(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<u64>,
) -> laravel::Result<Response> {
    if !sudo::is_open(&session) {
        return Ok(sudo_expired());
    }
    let passkey = Passkey::query()
        .filter(Passkey::id.eq(id))
        .filter(Passkey::user_id.eq(user.id))
        .first()
        .await?;
    let Some(passkey) = passkey else {
        laravel::abort!(404);
    };
    passkey.delete().await?;

    Ok(Redirect::back().with("status", "Passkey removed.").into_response())
}
