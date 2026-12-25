use laravel::http::{Next, middleware};
use laravel::prelude::*;

const PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="refresh" content="15"><title>Restoring a backup</title></head>
<body>
<h1>Anaya is restoring a backup</h1>
<p>The database and files are being replaced. This page reloads on its own and Anaya comes back in a few minutes.
You may need to sign in again afterwards.</p></body></html>"#;

/// While a restore replaces the database, every web request gets a short holding page.
#[middleware]
pub async fn restore_gate(request: Request, next: Next) -> laravel::Result<Response> {
    if crate::backups::restore::restoring() {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            [("content-type", "text/html; charset=utf-8"), ("retry-after", "15")],
            PAGE,
        )
            .into_response());
    }
    Ok(next.run(request).await)
}
