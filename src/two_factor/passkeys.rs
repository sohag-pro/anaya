//! Passkey ceremonies. The challenge state lives in the server-side session between the options
//! request and the browser's answer, so each challenge is answered at most once.

use laravel::prelude::*;
use url::Url;
use webauthn_rs::prelude::{
    CreationChallengeResponse, CredentialID, Passkey as Credential, PasskeyAuthentication, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, RequestChallengeResponse, Uuid,
};
use webauthn_rs::{Webauthn, WebauthnBuilder};

use crate::models::{Passkey, User};

const REGISTRATION: &str = "webauthn.registration";
const AUTHENTICATION: &str = "webauthn.authentication";

/// The relying party is the host in `APP_URL`, so a passkey works only on that site.
fn webauthn() -> laravel::Result<Webauthn> {
    let origin = Url::parse(&laravel::config().app.url)?;
    let host = origin
        .host_str()
        .ok_or_else(|| laravel::Error::msg("APP_URL has no host"))?
        .to_owned();
    Ok(WebauthnBuilder::new(&host, &origin)?.rp_name("Anaya").build()?)
}

/// The opaque handle the authenticator stores for the account: "anaya" in ASCII, then the id.
fn user_handle(user: &User) -> Uuid {
    Uuid::from_u64_pair(0x0061_6e61_7961, user.id)
}

/// How a credential id is stored: the same base64url text the browser sends.
pub fn credential_key(id: &CredentialID) -> String {
    serde_json::to_value(id)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn credential(passkey: &Passkey) -> laravel::Result<Credential> {
    Ok(serde_json::from_str(&passkey.credential)?)
}

pub async fn of(user: &User) -> laravel::Result<Vec<Passkey>> {
    Passkey::query()
        .filter(Passkey::user_id.eq(user.id))
        .order_by(Passkey::created_at.asc())
        .get()
        .await
}

/// Starts adding a passkey. Credentials the account already has are excluded, so one device
/// can't be added twice.
pub async fn start_registration(user: &User, session: &Session) -> laravel::Result<CreationChallengeResponse> {
    let existing = of(user)
        .await?
        .iter()
        .map(credential)
        .collect::<laravel::Result<Vec<_>>>()?;
    let exclude = existing.iter().map(|credential| credential.cred_id().clone()).collect();
    let (options, state) =
        webauthn()?.start_passkey_registration(user_handle(user), &user.email, &user.name, Some(exclude))?;
    session.put(REGISTRATION, &state);
    Ok(options)
}

/// Checks the browser's answer to the registration challenge. `None` means it didn't verify.
pub fn finish_registration(
    session: &Session,
    answer: &RegisterPublicKeyCredential,
) -> laravel::Result<Option<Credential>> {
    let Some(state) = session.pull::<PasskeyRegistration>(REGISTRATION) else {
        return Ok(None);
    };
    Ok(webauthn()?.finish_passkey_registration(answer, &state).ok())
}

/// Starts a passkey sign-in for an account. `None` when the account has no passkeys.
pub async fn start_authentication(user: &User, session: &Session) -> laravel::Result<Option<RequestChallengeResponse>> {
    let credentials = of(user)
        .await?
        .iter()
        .map(credential)
        .collect::<laravel::Result<Vec<_>>>()?;
    if credentials.is_empty() {
        return Ok(None);
    }
    let (options, state) = webauthn()?.start_passkey_authentication(&credentials)?;
    session.put(AUTHENTICATION, (user.id, &state));
    Ok(Some(options))
}

/// Checks the browser's answer to the sign-in challenge and returns the account it proves.
/// The stored signature counter moves forward, which exposes a cloned authenticator.
pub async fn finish_authentication(session: &Session, answer: &PublicKeyCredential) -> laravel::Result<Option<User>> {
    let Some((user_id, state)) = session.pull::<(u64, PasskeyAuthentication)>(AUTHENTICATION) else {
        return Ok(None);
    };
    let Ok(result) = webauthn()?.finish_passkey_authentication(answer, &state) else {
        return Ok(None);
    };

    let stored = Passkey::query()
        .filter(Passkey::user_id.eq(user_id))
        .filter(Passkey::credential_id.eq(credential_key(result.cred_id())))
        .first()
        .await?;
    let Some(mut stored) = stored else {
        return Ok(None);
    };

    let mut updated = credential(&stored)?;
    updated.update_credential(&result);
    laravel::model::update!(stored {
        credential: serde_json::to_string(&updated)?,
        last_used_at: laravel::now(),
    })
    .await?;

    User::find(user_id).await
}
