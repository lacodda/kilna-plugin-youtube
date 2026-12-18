//! Signing a space in to its channel, and keeping it signed in.
//!
//! The person's own Google Cloud project signs every channel in: its
//! desktop OAuth client file is a setting of the plugin. A sign-in is the
//! installed-app flow - the browser asks the person to choose the channel's
//! account, Google hands a code back to a port on 127.0.0.1 this run
//! listens on, and the code is traded for a refresh token, with PKCE so a
//! code caught on the way is worth nothing. The token is kept in the
//! space's own folder kilna hands the plugin, never in the space.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::api::{Failure, Payload, Request, Transport, form};
use crate::words::Words;

/// What a sign-in asks for: uploads and the channel's videos and playlists
/// now, its comments and its numbers for what comes next - each channel
/// signs in once.
pub const SCOPES: [&str; 5] = [
    "https://www.googleapis.com/auth/youtube.upload",
    "https://www.googleapis.com/auth/youtube",
    "https://www.googleapis.com/auth/youtube.force-ssl",
    "https://www.googleapis.com/auth/yt-analytics.readonly",
    "https://www.googleapis.com/auth/yt-analytics-monetary.readonly",
];

const AUTH_URI: &str = "https://accounts.google.com/o/oauth2/auth";
const TOKEN_URI: &str = "https://oauth2.googleapis.com/token";

/// The person's OAuth client, as Google Cloud hands its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub id: String,
    pub secret: String,
    pub auth_uri: String,
    pub token_uri: String,
}

#[derive(Deserialize)]
struct ClientFile {
    installed: Option<ClientEntry>,
    web: Option<ClientEntry>,
}

#[derive(Deserialize)]
struct ClientEntry {
    client_id: String,
    #[serde(default)]
    client_secret: String,
    auth_uri: Option<String>,
    token_uri: Option<String>,
}

impl Client {
    /// The client a setting names; the file unread is said in the window's
    /// words.
    pub fn read(path: &str, words: Words) -> Result<Self, Failure> {
        let bad = |why: String| Failure::Local(words.bad_client(path, &why));
        let text = std::fs::read_to_string(path.trim()).map_err(|cause| bad(cause.to_string()))?;
        Self::parse(&text).map_err(bad)
    }

    fn parse(text: &str) -> Result<Self, String> {
        let file: ClientFile = serde_json::from_str(text).map_err(|cause| cause.to_string())?;
        let entry = file
            .installed
            .or(file.web)
            .ok_or_else(|| "no \"installed\" client in it".to_owned())?;
        Ok(Self {
            id: entry.client_id,
            secret: entry.client_secret,
            auth_uri: entry.auth_uri.unwrap_or_else(|| AUTH_URI.to_owned()),
            token_uri: entry.token_uri.unwrap_or_else(|| TOKEN_URI.to_owned()),
        })
    }

    /// The client of this machine. One Cloud project signs every channel
    /// in, and a plugin's settings belong to a space: so the file a setting
    /// names is kept as a copy in the machine's folder, and a space whose
    /// setting is empty uses that copy. The client named last wins.
    pub fn of_machine(setting: &str, machine: &Path, words: Words) -> Result<Self, Failure> {
        let kept = machine.join("client.json");
        if setting.trim().is_empty() {
            let text =
                std::fs::read_to_string(&kept).map_err(|_| Failure::Local(words.no_client()))?;
            return Self::parse(&text).map_err(|why| {
                Failure::Local(words.bad_client(&kept.display().to_string(), &why))
            });
        }
        let client = Self::read(setting, words)?;
        let text = std::fs::read_to_string(setting.trim()).unwrap_or_default();
        if std::fs::read_to_string(&kept).ok().as_deref() != Some(text.as_str()) {
            let _ = std::fs::create_dir_all(machine);
            let landing = machine.join("client.json.part");
            if write_private(&landing, text.as_bytes()).is_ok() {
                let _ = std::fs::rename(&landing, &kept);
            }
        }
        Ok(client)
    }

    #[cfg(test)]
    pub fn example() -> Self {
        Self {
            id: "client.apps.googleusercontent.com".to_owned(),
            secret: "secret".to_owned(),
            auth_uri: AUTH_URI.to_owned(),
            token_uri: TOKEN_URI.to_owned(),
        }
    }
}

/// A space's sign-in, as the plugin keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    /// The OAuth client it was given to: another client cannot renew it.
    pub client: String,
    pub refresh: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<String>,
    /// When `access` runs out, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
    /// The channel it signed in to, by YouTube's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The channel as a person reads it: `Title (@handle)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl Token {
    pub fn path(space: &Path) -> PathBuf {
        space.join("token.json")
    }

    pub fn load(space: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(Self::path(space)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Keep it, whole or not at all, readable by this user alone where the
    /// system can say so.
    pub fn save(&self, space: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(space)?;
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let landing = space.join("token.json.part");
        write_private(&landing, text.as_bytes())?;
        std::fs::rename(&landing, Self::path(space))
    }

    #[cfg(test)]
    pub fn example() -> Self {
        Self {
            client: "client.apps.googleusercontent.com".to_owned(),
            refresh: "refresh".to_owned(),
            access: Some("stale".to_owned()),
            expires: Some(i64::MAX / 2),
            channel: Some("UCchannel".to_owned()),
            account: Some("Example Channel (@example)".to_owned()),
        }
    }
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

fn now_seconds() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// A space's sign-in in use: renewed when its access runs out, and kept
/// again where it came from.
#[derive(Debug)]
pub struct Session {
    pub client: Client,
    pub token: Token,
    space: Option<PathBuf>,
}

impl Session {
    pub fn new(client: Client, token: Token, space: Option<PathBuf>) -> Self {
        Self {
            client,
            token,
            space,
        }
    }

    /// An access token good for the next minute at least.
    pub fn access(&mut self, transport: &mut dyn Transport) -> Result<String, Failure> {
        if let (Some(access), Some(expires)) = (&self.token.access, self.token.expires)
            && expires > now_seconds() + 60
        {
            return Ok(access.clone());
        }
        self.renew(transport)?;
        self.token.access.clone().ok_or(Failure::SignedOut)
    }

    pub fn forget_access(&mut self) {
        self.token.access = None;
        self.token.expires = None;
    }

    fn renew(&mut self, transport: &mut dyn Transport) -> Result<(), Failure> {
        let request =
            Request::new("POST", self.client.token_uri.clone()).payload(Payload::Form(vec![
                ("client_id".into(), self.client.id.clone()),
                ("client_secret".into(), self.client.secret.clone()),
                ("refresh_token".into(), self.token.refresh.clone()),
                ("grant_type".into(), "refresh_token".into()),
            ]));
        let answer = transport.send(&request).map_err(Failure::Network)?;
        let body = answer.json();
        if answer.status == 400 || answer.status == 401 {
            // invalid_grant: withdrawn, run out, or the client's test users
            // changed; invalid_client: the client file is another one.
            return Err(Failure::SignedOut);
        }
        if answer.status >= 300 {
            return Err(Failure::of(&answer));
        }
        let access = body["access_token"].as_str().ok_or(Failure::SignedOut)?;
        self.token.access = Some(access.to_owned());
        self.token.expires = Some(now_seconds() + body["expires_in"].as_i64().unwrap_or(3600));
        if let Some(refresh) = body["refresh_token"].as_str() {
            self.token.refresh = refresh.to_owned();
        }
        self.keep();
        Ok(())
    }

    /// Keep the token as it stands now; a token that cannot be kept is
    /// renewed again next time, which costs nothing.
    pub fn keep(&self) {
        if let Some(space) = &self.space {
            let _ = self.token.save(space);
        }
    }
}

/// Random bytes as URL-safe text.
fn random(bytes: usize) -> Result<String, Failure> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|cause| Failure::Local(cause.to_string()))?;
    Ok(URL_SAFE_NO_PAD.encode(buffer))
}

/// The PKCE challenge of a verifier.
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Where the browser is sent to choose the account.
pub fn consent_url(client: &Client, redirect: &str, challenge: &str, state: &str) -> String {
    let pairs: Vec<(String, String)> = [
        ("client_id", client.id.as_str()),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", &SCOPES.join(" ")),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
        ("access_type", "offline"),
        // The chooser every time: a browser signed in to one account would
        // otherwise sign another channel's space in to it without asking.
        ("prompt", "select_account consent"),
        ("include_granted_scopes", "true"),
    ]
    .iter()
    .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
    .collect();
    format!("{}?{}", client.auth_uri, form(&pairs))
}

/// What Google sent back to the loopback port.
#[derive(Debug, PartialEq, Eq)]
pub enum Came {
    Code {
        code: String,
        state: String,
    },
    Refused(String),
    /// Anything else the browser asks for: the icon, a stray request.
    Other,
}

/// Read the request line of what the browser sent.
pub fn came(request: &str) -> Came {
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or_default();
    let Some((_, query)) = target.split_once('?') else {
        return Came::Other;
    };
    let mut code = None;
    let mut state = String::new();
    let mut error = None;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = unescape(value);
        match key {
            "code" => code = Some(value),
            "state" => state = value,
            "error" => error = Some(value),
            _ => {}
        }
    }
    match (code, error) {
        (_, Some(error)) => Came::Refused(error),
        (Some(code), None) => Came::Code { code, state },
        (None, None) => Came::Other,
    }
}

fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => out.push(b' '),
            b'%' if at + 2 < bytes.len() => {
                let hex = |byte: u8| char::from(byte).to_digit(16);
                match (hex(bytes[at + 1]), hex(bytes[at + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        at += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn answer_browser(mut stream: TcpStream, status: &str, text: &str) {
    let page = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>kilna</title></head>\
         <body style=\"font:16px system-ui,sans-serif;margin:4rem auto;max-width:32rem\"><p>{}</p></body></html>",
        text.replace('&', "&amp;").replace('<', "&lt;")
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = stream.flush();
}

fn read_head(stream: &mut TcpStream) -> String {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut head = Vec::new();
    let mut buffer = [0u8; 2048];
    while !head.windows(4).any(|four| four == b"\r\n\r\n") && head.len() < 16 * 1024 {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => head.extend_from_slice(&buffer[..read]),
        }
    }
    String::from_utf8_lossy(&head).into_owned()
}

/// Wait on the loopback port for the code Google hands back, until
/// `deadline`.
fn wait_for_code(
    listener: &TcpListener,
    state: &str,
    deadline: Instant,
    words: Words,
) -> Result<String, Failure> {
    listener
        .set_nonblocking(true)
        .map_err(|cause| Failure::Local(cause.to_string()))?;
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => match came(&read_head(&mut stream)) {
                Came::Code { code, state: given } if given == state => {
                    answer_browser(stream, "200 OK", &words.page_signed_in());
                    return Ok(code);
                }
                Came::Refused(why) => {
                    let said = words.sign_in_refused(&why);
                    answer_browser(stream, "200 OK", &said);
                    return Err(Failure::Local(said));
                }
                // A code for another sign-in, or no code at all: not this one.
                _ => answer_browser(stream, "404 Not Found", ""),
            },
            Err(cause) if cause.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(Failure::Local(words.sign_in_timed_out()));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(cause) => return Err(Failure::Local(cause.to_string())),
        }
    }
}

/// Sign a space in: the browser is opened on Google's chooser, the code
/// that comes back is traded for a token. The token knows nothing yet of
/// the channel; the caller asks YouTube which it is before keeping it.
pub fn sign_in(
    transport: &mut dyn Transport,
    client: &Client,
    words: Words,
    open: &dyn Fn(&str) -> Result<(), String>,
    within: Duration,
) -> Result<Token, Failure> {
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|cause| Failure::Local(cause.to_string()))?;
    let port = listener
        .local_addr()
        .map_err(|cause| Failure::Local(cause.to_string()))?
        .port();
    let redirect = format!("http://127.0.0.1:{port}");
    let verifier = random(32)?;
    let state = random(16)?;
    let url = consent_url(client, &redirect, &challenge(&verifier), &state);
    open(&url).map_err(|why| Failure::Local(format!("{why}: {url}")))?;
    let code = wait_for_code(&listener, &state, Instant::now() + within, words)?;

    let request = Request::new("POST", client.token_uri.clone()).payload(Payload::Form(vec![
        ("code".into(), code),
        ("client_id".into(), client.id.clone()),
        ("client_secret".into(), client.secret.clone()),
        ("redirect_uri".into(), redirect),
        ("grant_type".into(), "authorization_code".into()),
        ("code_verifier".into(), verifier),
    ]));
    let answer = transport.send(&request).map_err(Failure::Network)?;
    if answer.status >= 300 {
        let body = answer.json();
        let why = body["error_description"]
            .as_str()
            .or_else(|| body["error"].as_str())
            .unwrap_or("no token");
        return Err(Failure::Local(words.sign_in_refused(why)));
    }
    let body: Value = answer.json();
    let refresh = body["refresh_token"]
        .as_str()
        .ok_or_else(|| Failure::Local(words.sign_in_refused("Google gave no refresh token")))?;
    Ok(Token {
        client: client.id.clone(),
        refresh: refresh.to_owned(),
        access: body["access_token"].as_str().map(str::to_owned),
        expires: Some(now_seconds() + body["expires_in"].as_i64().unwrap_or(3600)),
        channel: None,
        account: None,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::*;
    use crate::api::script::{Script, answer};

    #[test]
    fn the_client_file_is_read_as_google_hands_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("client_secret.json");
        std::fs::write(
            &path,
            r#"{"installed":{"client_id":"id.apps","client_secret":"s","token_uri":"https://oauth2.googleapis.com/token"}}"#,
        )
        .unwrap();
        let client = Client::read(path.to_str().unwrap(), Words::En).unwrap();
        assert_eq!(client.id, "id.apps");
        assert_eq!(client.auth_uri, AUTH_URI);
        assert!(matches!(
            Client::read("", Words::En),
            Err(Failure::Local(_))
        ));
        assert!(
            matches!(Client::read("/no/such/file.json", Words::Ru), Err(Failure::Local(why)) if why.contains("не читается"))
        );
    }

    #[test]
    fn the_client_named_once_serves_every_space_of_the_machine() {
        let dir = tempfile::tempdir().unwrap();
        let machine = dir.path().join("machine");
        let path = dir.path().join("client_secret.json");
        std::fs::write(
            &path,
            r#"{"installed":{"client_id":"one.apps","client_secret":"s"}}"#,
        )
        .unwrap();
        assert_eq!(
            Client::of_machine("", &machine, Words::En),
            Err(Failure::Local(Words::En.no_client()))
        );
        let named = Client::of_machine(path.to_str().unwrap(), &machine, Words::En).unwrap();
        assert_eq!(named.id, "one.apps");
        // Another space, its setting empty, the file itself gone.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            Client::of_machine(" ", &machine, Words::En).unwrap().id,
            "one.apps"
        );
        assert!(matches!(
            Client::of_machine(path.to_str().unwrap(), &machine, Words::En),
            Err(Failure::Local(_))
        ));
    }

    #[test]
    fn a_token_is_kept_in_the_space_folder_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let space = dir.path().join("spaces").join("one");
        Token::example().save(&space).unwrap();
        assert_eq!(Token::load(&space), Some(Token::example()));
        assert!(!space.join("token.json.part").exists());
    }

    #[test]
    fn the_challenge_is_rfc_7636_s256() {
        // The RFC's own example.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn the_consent_asks_for_the_chooser_and_an_offline_token() {
        let url = consent_url(&Client::example(), "http://127.0.0.1:5000", "ch", "st");
        assert!(url.starts_with(AUTH_URI));
        assert!(url.contains("prompt=select_account%20consent"));
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5000"));
        assert!(url.contains("youtube.upload"));
    }

    #[test]
    fn what_comes_back_is_read_from_the_request_line() {
        assert_eq!(
            came("GET /?state=a%2Bb&code=4%2F0Ab+c&scope=x HTTP/1.1\r\nHost: h\r\n\r\n"),
            Came::Code {
                code: "4/0Ab c".to_owned(),
                state: "a+b".to_owned()
            }
        );
        assert_eq!(
            came("GET /?error=access_denied HTTP/1.1"),
            Came::Refused("access_denied".to_owned())
        );
        assert_eq!(came("GET /favicon.ico HTTP/1.1"), Came::Other);
    }

    #[test]
    fn a_sign_in_trades_the_code_the_browser_brings_back_for_a_token() {
        let mut script = Script::default();
        script.on(
            "POST",
            "oauth2.googleapis.com/token",
            answer(
                200,
                json!({"access_token": "a", "refresh_token": "r", "expires_in": 3599}),
            ),
        );
        let opened = Arc::new(Mutex::new(String::new()));
        let seen = Arc::clone(&opened);
        // The "browser": a stray request first, then Google's redirect with
        // the state it was given.
        let open = move |url: &str| -> Result<(), String> {
            *seen.lock().unwrap() = url.to_owned();
            let redirect = url
                .split("redirect_uri=")
                .nth(1)
                .unwrap()
                .split('&')
                .next()
                .unwrap()
                .replace("%3A", ":")
                .replace("%2F", "/");
            let state = url
                .split("state=")
                .nth(1)
                .unwrap()
                .split('&')
                .next()
                .unwrap()
                .to_owned();
            let address = redirect.trim_start_matches("http://").to_owned();
            std::thread::spawn(move || {
                for path in [
                    "/favicon.ico".to_owned(),
                    format!("/?state={state}&code=the-code"),
                ] {
                    let mut stream = TcpStream::connect(&address).unwrap();
                    write!(stream, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
                    let mut page = String::new();
                    let _ = stream.read_to_string(&mut page);
                }
            });
            Ok(())
        };
        let token = sign_in(
            &mut script,
            &Client::example(),
            Words::En,
            &open,
            Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!(token.refresh, "r");
        assert_eq!(token.client, Client::example().id);
        let sent = &script.sent[0];
        let Payload::Form(pairs) = &sent.payload else {
            panic!("a form")
        };
        assert!(
            pairs
                .iter()
                .any(|(key, value)| key == "code" && value == "the-code")
        );
        assert!(pairs.iter().any(|(key, _)| key == "code_verifier"));
        assert!(
            opened
                .lock()
                .unwrap()
                .contains("code_challenge_method=S256")
        );
    }

    #[test]
    fn nobody_signing_in_ends_the_wait() {
        let mut script = Script::default();
        let failed = sign_in(
            &mut script,
            &Client::example(),
            Words::En,
            &|_| Ok(()),
            Duration::from_millis(300),
        );
        assert_eq!(failed, Err(Failure::Local(Words::En.sign_in_timed_out())));
    }

    #[test]
    fn a_withdrawn_sign_in_is_said_as_signed_out() {
        let mut script = Script::default();
        script.on(
            "POST",
            "oauth2.googleapis.com/token",
            answer(400, json!({"error": "invalid_grant"})),
        );
        let mut token = Token::example();
        token.access = None;
        let mut session = Session::new(Client::example(), token, None);
        assert_eq!(session.access(&mut script), Err(Failure::SignedOut));
    }
}
