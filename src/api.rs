//! Talking to Google: one request at a time, through a transport a test can
//! stand in for, with the space's sign-in and the day's quota on every call.

use std::time::Duration;

use serde_json::Value;

use crate::auth::Session;
use crate::quota::{Count, Ledger};

/// What a request carries.
#[derive(Debug, Clone)]
pub enum Payload {
    Empty,
    Json(Value),
    Form(Vec<(String, String)>),
    Bytes { data: Vec<u8>, kind: String },
}

#[derive(Debug, Clone)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub payload: Payload,
}

impl Request {
    pub fn new(method: &'static str, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            payload: Payload::Empty,
        }
    }

    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }

    pub fn payload(mut self, payload: Payload) -> Self {
        self.payload = payload;
        self
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

/// Where requests go: the web, or a test's script.
pub trait Transport {
    /// Send one request and read its whole answer; `Err` only when no
    /// answer came - an answer with an error status is still an answer.
    fn send(&mut self, request: &Request) -> Result<Response, String>;
}

/// The web, through ureq: no redirects followed (a resumable upload answers
/// 308 to say how much it holds), every status read as an answer.
pub struct Web {
    agent: ureq::Agent,
}

impl Web {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_send_body(Some(Duration::from_secs(600)))
            .timeout_recv_response(Some(Duration::from_secs(300)))
            .timeout_recv_body(Some(Duration::from_secs(120)))
            .user_agent(concat!("kilna-plugin-youtube/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl Transport for Web {
    fn send(&mut self, request: &Request) -> Result<Response, String> {
        let mut builder = ureq::http::Request::builder()
            .method(request.method)
            .uri(&request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        let body = match &request.payload {
            Payload::Empty => None,
            Payload::Json(value) => {
                builder = builder.header("Content-Type", "application/json; charset=UTF-8");
                Some(serde_json::to_vec(value).map_err(|cause| cause.to_string())?)
            }
            Payload::Form(pairs) => {
                builder = builder.header("Content-Type", "application/x-www-form-urlencoded");
                Some(form(pairs).into_bytes())
            }
            Payload::Bytes { data, kind } => {
                builder = builder.header("Content-Type", kind);
                Some(data.clone())
            }
        };
        let answer = match body {
            Some(bytes) => self
                .agent
                .run(builder.body(bytes).map_err(|cause| cause.to_string())?),
            None => self
                .agent
                .run(builder.body(()).map_err(|cause| cause.to_string())?),
        };
        let mut answer = answer.map_err(|cause| cause.to_string())?;
        let status = answer.status().as_u16();
        let headers = answer
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                value
                    .to_str()
                    .ok()
                    .map(|value| (name.as_str().to_owned(), value.to_owned()))
            })
            .collect();
        let body = answer
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_vec()
            .map_err(|cause| cause.to_string())?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }
}

/// Pairs as a form or a query string, every value escaped.
pub fn form(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", escape(key), escape(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// A value escaped for a URL: what is not unreserved is written as bytes.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A URL with its query.
pub fn with_query(base: &str, query: &[(&str, &str)]) -> String {
    if query.is_empty() {
        return base.to_owned();
    }
    let pairs: Vec<(String, String)> = query
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    format!("{base}?{}", form(&pairs))
}

/// Why a call did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The day's quota cannot pay for what is asked: nothing was sent.
    DayCannotPay { needs: u32, left: u32 },
    /// The day's uploads are all opened: nothing was sent.
    NoUploadsLeft,
    /// YouTube said the project's quota is spent: which of the two.
    Quota(Count),
    /// The space's sign-in is gone, withdrawn or never made.
    SignedOut,
    /// YouTube answered no.
    Refused {
        status: u16,
        reason: String,
        message: String,
    },
    /// No answer came.
    Network(String),
    /// Something on this machine: a file, a setting.
    Local(String),
}

impl Failure {
    /// Why a run stopped, as kilna reads it beside the error: the day's
    /// quota is spent, or the space is not signed in - either way the
    /// release can still go out by hand.
    pub fn stop(&self) -> Option<&'static str> {
        match self {
            Self::DayCannotPay { .. } | Self::NoUploadsLeft | Self::Quota(_) => Some("quota"),
            Self::SignedOut => Some("signed_out"),
            _ => None,
        }
    }

    /// Whether it is the day's uploads that ran out, and not its units.
    pub fn of_uploads(&self) -> bool {
        matches!(self, Self::NoUploadsLeft | Self::Quota(Count::Uploads))
    }

    /// The reason Google gives in an error answer to a call that spends
    /// units; `of_upload` reads the answer to an upload.
    pub fn of(response: &Response) -> Self {
        Self::read(response, Count::Units)
    }

    pub fn of_upload(response: &Response) -> Self {
        Self::read(response, Count::Uploads)
    }

    fn read(response: &Response, spends: Count) -> Self {
        let body = response.json();
        let error = &body["error"];
        let reason = error["errors"][0]["reason"]
            .as_str()
            .or_else(|| error["status"].as_str())
            .or_else(|| error.as_str())
            .unwrap_or_default()
            .to_owned();
        let message = error["message"]
            .as_str()
            .or_else(|| body["error_description"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                String::from_utf8_lossy(&response.body)
                    .chars()
                    .take(300)
                    .collect()
            });
        if matches!(reason.as_str(), "quotaExceeded" | "dailyLimitExceeded") {
            return Self::Quota(spends);
        }
        Self::Refused {
            status: response.status,
            reason,
            message,
        }
    }
}

const BASE: &str = "https://www.googleapis.com/youtube/v3";
const UPLOAD_BASE: &str = "https://www.googleapis.com/upload/youtube/v3";

/// One run's way to YouTube: the transport, the space's sign-in, the day's
/// quota, and how to wait.
pub struct Api<'a> {
    transport: &'a mut dyn Transport,
    pub session: &'a mut Session,
    pub ledger: &'a mut Ledger,
    pause: &'a dyn Fn(Duration),
}

impl<'a> Api<'a> {
    pub fn new(
        transport: &'a mut dyn Transport,
        session: &'a mut Session,
        ledger: &'a mut Ledger,
        pause: &'a dyn Fn(Duration),
    ) -> Self {
        Self {
            transport,
            session,
            ledger,
            pause,
        }
    }

    pub fn pause(&self, how_long: Duration) {
        (self.pause)(how_long);
    }

    pub fn url(path: &str, query: &[(&str, &str)]) -> String {
        with_query(&format!("{BASE}/{path}"), query)
    }

    pub fn upload_url(path: &str, query: &[(&str, &str)]) -> String {
        with_query(&format!("{UPLOAD_BASE}/{path}"), query)
    }

    /// Send a request signed as the space, once more after a fresh token
    /// when the first is refused as unsigned; the answer as it came.
    pub fn signed(&mut self, request: Request) -> Result<Response, Failure> {
        let mut retried = false;
        loop {
            let token = self.session.access(self.transport)?;
            let signed = request
                .clone()
                .header("Authorization", format!("Bearer {token}"));
            let answer = self.transport.send(&signed).map_err(Failure::Network)?;
            if answer.status == 401 && !retried {
                retried = true;
                self.session.forget_access();
                continue;
            }
            if answer.status == 401 {
                return Err(Failure::SignedOut);
            }
            return Ok(answer);
        }
    }

    /// Send a request as anyone would, without the space's sign-in: for what
    /// YouTube says to everyone, at no cost to the day.
    pub fn unsigned(&mut self, request: Request) -> Result<Response, Failure> {
        self.transport.send(&request).map_err(Failure::Network)
    }

    /// A call that costs `units`: refused before it goes when the day
    /// cannot pay, counted once answered, an error status made a failure.
    pub fn call(&mut self, request: Request, units: u32) -> Result<Response, Failure> {
        if !self.ledger.affords(units) {
            return Err(Failure::DayCannotPay {
                needs: units,
                left: self.ledger.left(),
            });
        }
        let answer = self.signed(request)?;
        self.ledger.spend(units);
        if answer.status >= 400 {
            let failure = Failure::of(&answer);
            if let Failure::Quota(count) = failure {
                self.ledger.exhausted(count);
            }
            return Err(failure);
        }
        Ok(answer)
    }

    /// The call that opens an upload: one of the day's uploads and none of
    /// its units, refused before it goes when there is none left.
    pub fn open_upload(&mut self, request: Request) -> Result<Response, Failure> {
        if self.ledger.uploads_left() == 0 {
            return Err(Failure::NoUploadsLeft);
        }
        let answer = self.signed(request)?;
        self.ledger.spend_upload();
        if answer.status >= 400 {
            let failure = Failure::of_upload(&answer);
            if let Failure::Quota(count) = failure {
                self.ledger.exhausted(count);
            }
            return Err(failure);
        }
        Ok(answer)
    }

    pub fn get(
        &mut self,
        path: &str,
        query: &[(&str, &str)],
        units: u32,
    ) -> Result<Value, Failure> {
        let answer = self.call(Request::new("GET", Self::url(path, query)), units)?;
        Ok(answer.json())
    }

    pub fn post(
        &mut self,
        path: &str,
        query: &[(&str, &str)],
        body: Value,
        units: u32,
    ) -> Result<Value, Failure> {
        let request = Request::new("POST", Self::url(path, query)).payload(Payload::Json(body));
        Ok(self.call(request, units)?.json())
    }

    pub fn put(
        &mut self,
        path: &str,
        query: &[(&str, &str)],
        body: Value,
        units: u32,
    ) -> Result<Value, Failure> {
        let request = Request::new("PUT", Self::url(path, query)).payload(Payload::Json(body));
        Ok(self.call(request, units)?.json())
    }

    /// A deletion, which answers with nothing.
    pub fn delete(
        &mut self,
        path: &str,
        query: &[(&str, &str)],
        units: u32,
    ) -> Result<(), Failure> {
        self.call(Request::new("DELETE", Self::url(path, query)), units)
            .map(|_| ())
    }
}

#[cfg(test)]
pub mod script {
    //! A transport that answers from a script, and keeps what it was sent.

    use std::collections::VecDeque;

    use super::{Request, Response, Transport};

    pub struct Step {
        pub method: &'static str,
        /// What the URL must hold.
        pub url: String,
        pub answer: Result<Response, String>,
    }

    #[derive(Default)]
    pub struct Script {
        pub steps: VecDeque<Step>,
        pub sent: Vec<Request>,
    }

    pub fn answer(status: u16, body: serde_json::Value) -> Response {
        Response {
            status,
            headers: Vec::new(),
            body: serde_json::to_vec(&body).unwrap(),
        }
    }

    impl Script {
        pub fn on(&mut self, method: &'static str, url: &str, answer: Response) -> &mut Self {
            self.steps.push_back(Step {
                method,
                url: url.to_owned(),
                answer: Ok(answer),
            });
            self
        }

        pub fn fails(&mut self, method: &'static str, url: &str, why: &str) -> &mut Self {
            self.steps.push_back(Step {
                method,
                url: url.to_owned(),
                answer: Err(why.to_owned()),
            });
            self
        }

        /// The requests sent whose URL holds `part`.
        pub fn sent_to(&self, part: &str) -> Vec<&Request> {
            self.sent
                .iter()
                .filter(|one| one.url.contains(part))
                .collect()
        }
    }

    impl Transport for Script {
        fn send(&mut self, request: &Request) -> Result<Response, String> {
            self.sent.push(request.clone());
            let step = self.steps.pop_front().unwrap_or_else(|| {
                panic!("nothing scripted for {} {}", request.method, request.url)
            });
            assert_eq!(step.method, request.method, "for {}", request.url);
            assert!(
                request.url.contains(&step.url),
                "expected a call to {}, got {}",
                step.url,
                request.url
            );
            step.answer
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::script::{Script, answer};
    use super::*;
    use crate::auth::{Client, Session, Token};

    fn session() -> Session {
        Session::new(Client::example(), Token::example(), None)
    }

    #[test]
    fn a_value_is_escaped_for_a_url() {
        assert_eq!(escape("a b&c/ä"), "a%20b%26c%2F%C3%A4");
        assert_eq!(
            with_query("https://x/y", &[("part", "snippet,status")]),
            "https://x/y?part=snippet%2Cstatus"
        );
    }

    #[test]
    fn google_s_quota_refusal_is_told_from_any_other() {
        let quota = answer(
            403,
            json!({"error": {"errors": [{"reason": "quotaExceeded"}], "message": "q"}}),
        );
        assert_eq!(Failure::of(&quota), Failure::Quota(Count::Units));
        assert_eq!(Failure::of_upload(&quota), Failure::Quota(Count::Uploads));
        let other = answer(
            400,
            json!({"error": {"errors": [{"reason": "invalidTitle"}], "message": "bad"}}),
        );
        assert_eq!(other.status, 400);
        assert!(
            matches!(Failure::of(&other), Failure::Refused { reason, .. } if reason == "invalidTitle")
        );
    }

    #[test]
    fn a_call_the_day_cannot_pay_for_is_never_sent() {
        let dir = tempfile::tempdir().unwrap();
        let mut ledger = Ledger::open_on(dir.path(), 100, "2026-12-17");
        ledger.spend(90);
        let mut script = Script::default();
        let mut session = session();
        let mut api = Api::new(&mut script, &mut session, &mut ledger, &|_| {});
        let refused = api.post("videos", &[], json!({}), 50).unwrap_err();
        assert_eq!(
            refused,
            Failure::DayCannotPay {
                needs: 50,
                left: 10
            }
        );
        assert!(script.sent.is_empty());
    }

    #[test]
    fn a_quota_refusal_spends_the_day_for_every_space() {
        let dir = tempfile::tempdir().unwrap();
        let mut ledger = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        let mut script = Script::default();
        script.on(
            "GET",
            "/channels",
            answer(
                403,
                json!({"error": {"errors": [{"reason": "quotaExceeded"}]}}),
            ),
        );
        let mut session = session();
        let mut api = Api::new(&mut script, &mut session, &mut ledger, &|_| {});
        assert_eq!(
            api.get("channels", &[("mine", "true")], 1),
            Err(Failure::Quota(Count::Units))
        );
        assert_eq!(ledger.left(), 0);
        assert_eq!(ledger.uploads_left(), 100, "the uploads are counted apart");
    }

    #[test]
    fn an_expired_token_is_renewed_once_and_the_call_made_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut ledger = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        let mut script = Script::default();
        script
            .on("GET", "/channels", answer(401, json!({})))
            .on(
                "POST",
                "oauth2.googleapis.com/token",
                answer(200, json!({"access_token": "fresh", "expires_in": 3599})),
            )
            .on("GET", "/channels", answer(200, json!({"items": []})));
        let mut session = session();
        let mut api = Api::new(&mut script, &mut session, &mut ledger, &|_| {});
        assert_eq!(api.get("channels", &[], 1).unwrap(), json!({"items": []}));
        let last = script.sent.last().unwrap();
        assert!(
            last.headers
                .iter()
                .any(|(_, value)| value == "Bearer fresh")
        );
        assert_eq!(ledger.used(), 1);
    }
}
