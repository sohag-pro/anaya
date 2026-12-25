use qrcode::QrCode;
use qrcode::render::svg;
use totp_rs::{Builder, Secret, Totp};

/// A new base32 secret: 160 random bits, which authenticator apps show as 32 characters.
pub fn generate_secret() -> String {
    Secret::generate().to_base32()
}

fn totp(secret: &str, account: &str) -> Option<Totp> {
    Builder::new()
        .with_secret(Secret::try_from_base32(secret).ok()?)
        .with_digits(6)
        .with_step_duration(30)
        .with_skew(1)
        .with_issuer(Some("Anaya"))
        .with_account_name(account)
        .build()
        .ok()
}

/// The time step a code matches, if it is within one step of `now` and newer than `last_used_step`.
/// Accepting only newer steps stops a code from being used twice.
pub fn verify(secret: &str, code: &str, now: u64, last_used_step: Option<i64>) -> Option<i64> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let step = i64::try_from(totp(secret, "operator")?.check(&code, now)?).ok()?;
    match last_used_step {
        Some(last) if step <= last => None,
        _ => Some(step),
    }
}

/// The code an authenticator app shows at `time`.
pub fn code_at(secret: &str, time: u64) -> Option<String> {
    Some(totp(secret, "operator")?.generate(time).to_string())
}

/// The `otpauth://` link an authenticator app scans.
pub fn provisioning_url(secret: &str, account: &str) -> Option<String> {
    totp(secret, account)?.to_url().ok()
}

/// The provisioning link as an SVG QR code, drawn with the current text colour.
pub fn qr_svg(url: &str) -> Option<String> {
    let code = QrCode::new(url.as_bytes()).ok()?;
    Some(
        code.render::<svg::Color<'_>>()
            .min_dimensions(200, 200)
            .quiet_zone(true)
            .dark_color(svg::Color("currentColor"))
            .light_color(svg::Color("transparent"))
            .build(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

    fn code(time: u64) -> String {
        code_at(SECRET, time).unwrap()
    }

    #[test]
    fn a_current_code_matches_its_step() {
        let now = 1_800_000_000;
        assert_eq!(verify(SECRET, &code(now), now, None), Some((now / 30) as i64));
    }

    #[test]
    fn codes_one_step_away_still_match() {
        let now = 1_800_000_000;
        assert!(verify(SECRET, &code(now - 30), now, None).is_some());
        assert!(verify(SECRET, &code(now + 30), now, None).is_some());
        assert!(verify(SECRET, &code(now - 90), now, None).is_none());
    }

    #[test]
    fn a_used_code_is_refused_the_second_time() {
        let now = 1_800_000_000;
        let step = verify(SECRET, &code(now), now, None);
        assert!(step.is_some());
        assert_eq!(verify(SECRET, &code(now), now, step), None);
    }

    #[test]
    fn spaces_are_ignored_and_other_shapes_refused() {
        let now = 1_800_000_000;
        let code = code(now);
        assert!(verify(SECRET, &format!("{} {}", &code[..3], &code[3..]), now, None).is_some());
        assert!(verify(SECRET, "12345", now, None).is_none());
        assert!(verify(SECRET, "abcdef", now, None).is_none());
    }

    #[test]
    fn a_secret_is_32_base32_characters() {
        let secret = generate_secret();
        assert_eq!(secret.len(), 32);
        assert!(
            provisioning_url(&secret, "operator@example.com")
                .unwrap()
                .starts_with("otpauth://totp/")
        );
        assert!(qr_svg("otpauth://totp/x").unwrap().contains("currentColor"));
    }
}
