//! IMAP behind a small trait. [`Tls`] talks to real servers with `async-imap` over rustls;
//! [`FakeImap`] is an in-memory inbox for tests. Both choose what to read with [`plan`], so a
//! new inbox or a UIDVALIDITY change starts at the top without reading old mail.

use std::collections::BTreeMap;
use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use async_imap::types::NameAttribute;
use async_trait::async_trait;
use futures_util::{StreamExt, TryStreamExt};
use laravel::container::singleton;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use tokio_rustls::rustls::crypto::{CryptoProvider, aws_lc_rs};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{self, ClientConfig, DigitallySignedStruct, SignatureScheme};

use crate::config::mail::Mail;
use crate::deadlines::guard;
use crate::models::{MailAccount, MailEncryption};

/// What it takes to sign in to an inbox.
#[derive(Clone)]
pub struct Login {
    pub host: String,
    pub port: u16,
    pub encryption: MailEncryption,
    pub validate_cert: bool,
    pub email: String,
    pub password: String,
}

impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Login")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

impl Login {
    pub fn of(account: &MailAccount) -> Self {
        Self {
            host: account.imap_host.clone(),
            port: u16::try_from(account.imap_port).unwrap_or(993),
            encryption: account.imap_encryption,
            validate_cert: account.validate_cert,
            email: account.email.clone(),
            password: account.app_password.to_string(),
        }
    }
}

/// Where the last poll stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor {
    pub uid_validity: Option<u32>,
    pub last_uid: Option<u32>,
}

/// A mail's UID and its raw bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMail {
    pub uid: u32,
    pub bytes: Vec<u8>,
}

/// What a poll read, and where the next one starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub cursor: Cursor,
    pub mails: Vec<RawMail>,
}

/// What to read from an inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// New inbox, or its UIDs were reset: start after this UID and read nothing now.
    Baseline(u32),
    /// Read mail above this UID.
    After(u32),
}

/// Decides what to read: mail above the last UID while the inbox's UIDVALIDITY holds, otherwise
/// nothing, starting from the current top.
pub fn plan(cursor: Cursor, uid_validity: u32, top_uid: u32) -> Plan {
    match (cursor.uid_validity, cursor.last_uid) {
        (Some(validity), Some(last)) if validity == uid_validity => Plan::After(last),
        _ => Plan::Baseline(top_uid),
    }
}

/// The UIDs to read after `last`, oldest first, at most `limit`.
pub fn pick(uids: impl IntoIterator<Item = u32>, last: u32, limit: u32) -> Vec<u32> {
    let mut picked: Vec<u32> = uids.into_iter().filter(|uid| *uid > last).collect();
    picked.sort_unstable();
    picked.dedup();
    picked.truncate(limit as usize);
    picked
}

/// An IMAP failure, in words the Mail page can show.
pub type ImapResult<T> = Result<T, String>;

#[async_trait]
pub trait Imap: Send + Sync {
    /// Signs in and opens the inbox, to test an account before it is saved.
    async fn check(&self, login: &Login) -> ImapResult<()>;
    /// Reads up to `limit` new mails from the inbox.
    async fn fetch(&self, login: &Login, cursor: Cursor, limit: u32) -> ImapResult<Fetched>;
    /// Marks a mail read and leaves it in the inbox.
    async fn mark_read(&self, login: &Login, uid: u32) -> ImapResult<()>;
    /// Marks a mail read and moves it to the archive (or All Mail) folder.
    async fn archive(&self, login: &Login, uid: u32) -> ImapResult<()>;
}

#[singleton(as = dyn Imap)]
async fn imap() -> laravel::Result<Tls> {
    let seconds = laravel::config().section::<Mail>().imap_timeout;
    Ok(Tls {
        timeout: Duration::from_secs(seconds.max(1)),
    })
}

/// The real client.
pub struct Tls {
    timeout: Duration,
}

enum Stream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stream::Plain(_) => "Stream::Plain",
            Stream::Tls(_) => "Stream::Tls",
        })
    }
}

impl AsyncRead for Stream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(stream) => Pin::new(stream).poll_read(cx, buf),
            Stream::Tls(stream) => Pin::new(stream.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Stream::Plain(stream) => Pin::new(stream).poll_write(cx, buf),
            Stream::Tls(stream) => Pin::new(stream.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(stream) => Pin::new(stream).poll_flush(cx),
            Stream::Tls(stream) => Pin::new(stream.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
            Stream::Tls(stream) => Pin::new(stream.as_mut()).poll_shutdown(cx),
        }
    }
}

type Session = async_imap::Session<Stream>;

/// Accepts any certificate, for servers the owner chose not to verify (a self-signed cPanel host).
#[derive(Debug)]
struct AnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn tls_config(validate: bool) -> ImapResult<ClientConfig> {
    use rustls_platform_verifier::BuilderVerifierExt;

    let provider = Arc::new(aws_lc_rs::default_provider());
    let builder = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?;
    let config = if validate {
        builder
            .with_platform_verifier()
            .map_err(|error| error.to_string())?
            .with_no_client_auth()
    } else {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
            .with_no_client_auth()
    };
    Ok(config)
}

fn plain_error(error: impl fmt::Display) -> String {
    let text = error.to_string();
    let text = text
        .strip_prefix("no response: ")
        .or_else(|| text.strip_prefix("bad response: "))
        .unwrap_or(&text);
    text.chars().take(300).collect()
}

/// Resolves the host and refuses private addresses, so a typed host can't reach the home network.
async fn resolve(host: &str, port: u16) -> ImapResult<std::net::SocketAddr> {
    if host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".localhost") {
        return Err(guard::BLOCKED.to_owned());
    }
    let addresses: Vec<_> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| "Couldn't find that server. Check the host name.".to_owned())?
        .collect();
    if addresses.is_empty() {
        return Err("Couldn't find that server. Check the host name.".to_owned());
    }
    if addresses.iter().any(|address| guard::is_private(address.ip())) {
        return Err(guard::BLOCKED.to_owned());
    }
    Ok(addresses[0])
}

async fn wrap(tcp: TcpStream, login: &Login) -> ImapResult<Stream> {
    let name = ServerName::try_from(login.host.clone()).map_err(|_| "That host name isn't valid.".to_owned())?;
    let connector = TlsConnector::from(Arc::new(tls_config(login.validate_cert)?));
    let stream = connector
        .connect(name, tcp)
        .await
        .map_err(|error| format!("The secure connection failed: {}", plain_error(error)))?;
    Ok(Stream::Tls(Box::new(stream)))
}

async fn open(login: &Login) -> ImapResult<Session> {
    let address = resolve(&login.host, login.port).await?;
    let tcp = TcpStream::connect(address)
        .await
        .map_err(|error| format!("Couldn't connect: {}", plain_error(error)))?;
    let client = match login.encryption {
        MailEncryption::Ssl => {
            let mut client = async_imap::Client::new(wrap(tcp, login).await?);
            client.read_response().await.map_err(plain_error)?;
            client
        }
        MailEncryption::Starttls => {
            let mut plain = async_imap::Client::new(Stream::Plain(tcp));
            plain.read_response().await.map_err(plain_error)?;
            plain
                .run_command_and_check_ok("STARTTLS", None)
                .await
                .map_err(plain_error)?;
            let Stream::Plain(tcp) = plain.into_inner() else {
                return Err("STARTTLS failed.".to_owned());
            };
            async_imap::Client::new(wrap(tcp, login).await?)
        }
        MailEncryption::None => {
            let mut client = async_imap::Client::new(Stream::Plain(tcp));
            client.read_response().await.map_err(plain_error)?;
            client
        }
    };
    client
        .login(&login.email, &login.password)
        .await
        .map_err(|(error, _)| format!("Sign-in refused: {}", plain_error(error)))
}

/// The inbox's UIDVALIDITY and its highest UID.
async fn select_inbox(session: &mut Session) -> ImapResult<(u32, u32)> {
    let inbox = session.select("INBOX").await.map_err(plain_error)?;
    let validity = inbox.uid_validity.unwrap_or(0);
    let top = match inbox.uid_next {
        Some(next) => next.saturating_sub(1),
        None => session
            .uid_search("ALL")
            .await
            .map_err(plain_error)?
            .into_iter()
            .max()
            .unwrap_or(0),
    };
    Ok((validity, top))
}

async fn set_seen(session: &mut Session, uid: u32) -> ImapResult<()> {
    let updates = session
        .uid_store(uid.to_string(), "+FLAGS.SILENT (\\Seen)")
        .await
        .map_err(plain_error)?;
    updates.try_collect::<Vec<_>>().await.map_err(plain_error)?;
    Ok(())
}

/// The special-use folder archived mail goes to: Archive first, else All Mail.
async fn archive_folder(session: &mut Session) -> ImapResult<Option<String>> {
    let names: Vec<_> = session
        .list(Some(""), Some("*"))
        .await
        .map_err(plain_error)?
        .filter_map(|name| async move { name.ok() })
        .collect()
        .await;
    let find = |wanted: &NameAttribute<'_>| {
        names
            .iter()
            .find(|name| name.attributes().contains(wanted))
            .map(|name| name.name().to_owned())
    };
    Ok(find(&NameAttribute::Archive).or_else(|| find(&NameAttribute::All)))
}

impl Tls {
    async fn timed<T>(&self, work: impl Future<Output = ImapResult<T>>) -> ImapResult<T> {
        tokio::time::timeout(self.timeout, work)
            .await
            .unwrap_or_else(|_| Err("The mail server didn't answer in time.".to_owned()))
    }
}

#[async_trait]
impl Imap for Tls {
    async fn check(&self, login: &Login) -> ImapResult<()> {
        self.timed(async {
            let mut session = open(login).await?;
            select_inbox(&mut session).await?;
            let _ = session.logout().await;
            Ok(())
        })
        .await
    }

    async fn fetch(&self, login: &Login, cursor: Cursor, limit: u32) -> ImapResult<Fetched> {
        self.timed(async {
            let mut session = open(login).await?;
            let (validity, top) = select_inbox(&mut session).await?;
            let last = match plan(cursor, validity, top) {
                Plan::Baseline(top) => {
                    let _ = session.logout().await;
                    return Ok(Fetched {
                        cursor: Cursor {
                            uid_validity: Some(validity),
                            last_uid: Some(top),
                        },
                        mails: Vec::new(),
                    });
                }
                Plan::After(last) => last,
            };
            let uids = session
                .uid_search(format!("UID {}:*", last.saturating_add(1)))
                .await
                .map_err(plain_error)?;
            let picked = pick(uids, last, limit);
            let mut mails = Vec::new();
            if !picked.is_empty() {
                let set = picked.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
                let fetches: Vec<_> = session
                    .uid_fetch(set, "(UID BODY.PEEK[])")
                    .await
                    .map_err(plain_error)?
                    .try_collect()
                    .await
                    .map_err(plain_error)?;
                for fetch in fetches {
                    if let (Some(uid), Some(body)) = (fetch.uid, fetch.body()) {
                        mails.push(RawMail {
                            uid,
                            bytes: body.to_vec(),
                        });
                    }
                }
                mails.sort_by_key(|mail| mail.uid);
            }
            let _ = session.logout().await;
            Ok(Fetched {
                cursor: Cursor {
                    uid_validity: Some(validity),
                    last_uid: Some(picked.last().copied().unwrap_or(last)),
                },
                mails,
            })
        })
        .await
    }

    async fn mark_read(&self, login: &Login, uid: u32) -> ImapResult<()> {
        self.timed(async {
            let mut session = open(login).await?;
            session.select("INBOX").await.map_err(plain_error)?;
            set_seen(&mut session, uid).await?;
            let _ = session.logout().await;
            Ok(())
        })
        .await
    }

    async fn archive(&self, login: &Login, uid: u32) -> ImapResult<()> {
        self.timed(async {
            let mut session = open(login).await?;
            let folder = archive_folder(&mut session)
                .await?
                .ok_or_else(|| "This inbox has no archive or All Mail folder.".to_owned())?;
            session.select("INBOX").await.map_err(plain_error)?;
            set_seen(&mut session, uid).await?;
            let capabilities = session.capabilities().await.map_err(plain_error)?;
            if capabilities.has_str("MOVE") {
                session.uid_mv(uid.to_string(), &folder).await.map_err(plain_error)?;
            } else {
                session.uid_copy(uid.to_string(), &folder).await.map_err(plain_error)?;
                let updates = session
                    .uid_store(uid.to_string(), "+FLAGS.SILENT (\\Deleted)")
                    .await
                    .map_err(plain_error)?;
                updates.try_collect::<Vec<_>>().await.map_err(plain_error)?;
                let expunged = session.uid_expunge(uid.to_string()).await.map_err(plain_error)?;
                expunged.try_collect::<Vec<_>>().await.map_err(plain_error)?;
            }
            let _ = session.logout().await;
            Ok(())
        })
        .await
    }
}

/// An in-memory inbox for tests.
#[derive(Default)]
pub struct FakeImap {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    uid_validity: u32,
    mails: BTreeMap<u32, Vec<u8>>,
    seen: Vec<u32>,
    archived: Vec<u32>,
    failure: Option<String>,
    logins: Vec<String>,
}

impl FakeImap {
    pub fn new(uid_validity: u32) -> Self {
        let fake = Self::default();
        fake.state.lock().expect("fake lock").uid_validity = uid_validity;
        fake
    }

    /// Delivers a mail with this UID.
    pub fn deliver(&self, uid: u32, raw: impl Into<Vec<u8>>) {
        self.state.lock().expect("fake lock").mails.insert(uid, raw.into());
    }

    /// Resets the inbox's UIDs, as a server does after a rebuild.
    pub fn reset_uids(&self, uid_validity: u32) {
        self.state.lock().expect("fake lock").uid_validity = uid_validity;
    }

    /// Makes every call fail with this message, or succeed again with None.
    pub fn fail(&self, message: Option<&str>) {
        self.state.lock().expect("fake lock").failure = message.map(str::to_owned);
    }

    pub fn seen(&self) -> Vec<u32> {
        self.state.lock().expect("fake lock").seen.clone()
    }

    pub fn archived(&self) -> Vec<u32> {
        self.state.lock().expect("fake lock").archived.clone()
    }

    /// The addresses that signed in, in order.
    pub fn logins(&self) -> Vec<String> {
        self.state.lock().expect("fake lock").logins.clone()
    }

    fn begin(&self, login: &Login) -> ImapResult<std::sync::MutexGuard<'_, FakeState>> {
        let mut state = self.state.lock().expect("fake lock");
        if let Some(failure) = &state.failure {
            return Err(failure.clone());
        }
        state.logins.push(login.email.clone());
        Ok(state)
    }
}

#[async_trait]
impl Imap for FakeImap {
    async fn check(&self, login: &Login) -> ImapResult<()> {
        self.begin(login).map(|_| ())
    }

    async fn fetch(&self, login: &Login, cursor: Cursor, limit: u32) -> ImapResult<Fetched> {
        let state = self.begin(login)?;
        let top = state.mails.keys().next_back().copied().unwrap_or(0);
        let validity = state.uid_validity;
        let (last, mails) = match plan(cursor, validity, top) {
            Plan::Baseline(top) => (top, Vec::new()),
            Plan::After(last) => {
                let picked = pick(state.mails.keys().copied(), last, limit);
                let mails: Vec<RawMail> = picked
                    .iter()
                    .map(|uid| RawMail {
                        uid: *uid,
                        bytes: state.mails[uid].clone(),
                    })
                    .collect();
                (picked.last().copied().unwrap_or(last), mails)
            }
        };
        Ok(Fetched {
            cursor: Cursor {
                uid_validity: Some(validity),
                last_uid: Some(last),
            },
            mails,
        })
    }

    async fn mark_read(&self, login: &Login, uid: u32) -> ImapResult<()> {
        let mut state = self.begin(login)?;
        state.seen.push(uid);
        Ok(())
    }

    async fn archive(&self, login: &Login, uid: u32) -> ImapResult<()> {
        let mut state = self.begin(login)?;
        state.seen.push(uid);
        state.archived.push(uid);
        state.mails.remove(&uid);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_inbox_starts_at_the_top() {
        assert_eq!(plan(Cursor::default(), 7, 120), Plan::Baseline(120));
    }

    #[test]
    fn a_uid_reset_starts_again_at_the_top() {
        let cursor = Cursor {
            uid_validity: Some(7),
            last_uid: Some(100),
        };
        assert_eq!(plan(cursor, 7, 120), Plan::After(100));
        assert_eq!(plan(cursor, 8, 3), Plan::Baseline(3));
    }

    #[test]
    fn picks_are_new_sorted_and_capped() {
        assert_eq!(pick([105, 101, 99, 103, 100, 102], 100, 2), vec![101, 102]);
        assert_eq!(
            pick([100], 100, 50),
            Vec::<u32>::new(),
            "`n:*` returns the last mail even when it is old"
        );
    }
}
