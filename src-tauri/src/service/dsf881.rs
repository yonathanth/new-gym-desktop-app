//! Driver for the Daosafe DS-F881 face terminal.
//!
//! The DS-F881 is not a ZKTeco device and does not speak the PUSH protocol the
//! SenseFace uses. It runs its own HTTP/JSON API on port 80 (the same API its built-in
//! web admin uses), and the app calls it, rather than the terminal calling the app.
//! Everything here was worked out from that web admin, since the vendor publishes no
//! documentation, so each call mirrors exactly what the admin page sends.
//!
//! Wire format: every call is a `POST` of JSON, answered with
//! `{ "result": bool, "content": ..., "errCode": n, "error": "..." }`. Authentication
//! is a bearer token from `/api/User/Login`, where the password is sent as
//! `MD5(salt + password + salt)` in upper-case hex together with the salt.
//!
//! Two device behaviours shape this module:
//! - A wrong password counts toward a lockout on the terminal (`errCode` 2). So a
//!   failed login is remembered and not retried for a while, instead of letting a
//!   background loop lock staff out of their own door.
//! - `People/Delete` with an empty list deletes every user on the terminal. The
//!   delete call here always sends an explicit list and refuses an empty one.

use md5::{Digest, Md5};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Port the terminal's web API listens on out of the box.
pub const DEFAULT_PORT: i64 = 80;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Saving a user can carry a photo of a few hundred KB, which the terminal then
/// processes before answering.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(45);
/// Enrolment waits for the member to look at the camera. Kept close to how long the
/// terminal itself waits: when a capture is cancelled on the terminal it sends no
/// answer, so this is how long staff would otherwise be left waiting.
const ENROLL_TIMEOUT: Duration = Duration::from_secs(40);

/// The terminal answers an expired, invalid or missing token with this code.
const ERR_TOKEN: i64 = 10000;
/// Login refused: wrong password.
const ERR_LOGIN_WRONG_PASSWORD: i64 = 1;
/// Login refused: too many wrong passwords, the terminal has locked logins.
const ERR_LOGIN_LOCKED: i64 = 2;

/// Renew a token this long before the terminal says it expires.
const TOKEN_RENEW_MARGIN_SECS: i64 = 60;
/// After a wrong password, wait this long before letting anything try again.
const FAILED_LOGIN_BACKOFF: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
pub enum Dsf881Error {
    #[error("No IP address set for this terminal")]
    NotConfigured,
    #[error("Could not reach the terminal: {0}")]
    Unreachable(String),
    /// Connected, but no answer in time. Not the same as offline: during enrolment it
    /// usually means the capture was cancelled at the terminal.
    #[error("The terminal did not answer in time")]
    TimedOut,
    #[error("The terminal rejected the admin password")]
    WrongPassword,
    #[error("The terminal has locked logins after too many wrong passwords. Wait a few minutes, then check the password")]
    LockedOut,
    #[error("Recently rejected the admin password. Fix the password in settings, then try again")]
    LoginBackoff,
    #[error("The terminal refused the request: {message} (code {code})")]
    Device { code: i64, message: String },
    #[error("Unexpected answer from the terminal: {0}")]
    Protocol(String),
    #[error("{0}")]
    Invalid(String),
}

/// The envelope every API call answers with.
#[derive(Debug, Deserialize)]
struct Envelope {
    result: bool,
    #[serde(default)]
    content: Value,
    #[serde(default, rename = "errCode")]
    err_code: Option<i64>,
    #[serde(default)]
    error: Option<String>,
}

impl Envelope {
    fn into_content(self) -> Result<Value, Dsf881Error> {
        if self.result {
            Ok(self.content)
        } else {
            Err(Dsf881Error::Device {
                code: self.err_code.unwrap_or(-1),
                message: self.error.unwrap_or_else(|| "no reason given".to_string()),
            })
        }
    }
}

#[derive(Clone)]
struct CachedToken {
    token: String,
    /// Unix seconds, as reported by the terminal.
    expires_at: i64,
}

/// Tokens per terminal address and password. Keyed by both, so changing either in
/// settings starts a fresh login instead of reusing a token for the old one.
static TOKENS: Lazy<Mutex<HashMap<String, CachedToken>>> = Lazy::new(|| Mutex::new(HashMap::new()));
/// When a password was last rejected, per terminal address and password.
static FAILED_LOGINS: Lazy<Mutex<HashMap<String, Instant>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// `MD5(salt + password + salt)` as upper-case hex: what `/api/User/Login` expects.
pub fn login_hash(salt: &str, password: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(salt.as_bytes());
    hasher.update(password.as_bytes());
    hasher.update(salt.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect()
}

/// What can be captured at the terminal on the app's request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnrollKind {
    Face,
    /// Fingerprint slots 0 to 2; the terminal holds at most three per person.
    Fingerprint,
}

impl EnrollKind {
    fn wire(self) -> &'static str {
        match self {
            EnrollKind::Face => "Face",
            EnrollKind::Fingerprint => "FP",
        }
    }
}

/// Highest fingerprint slot the terminal accepts (slots are 0, 1 and 2).
pub const MAX_FINGER_INDEX: i64 = 2;

/// How a capture at the terminal ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnrollResult {
    Captured,
    Failed,
    /// The face or finger already belongs to another user on this terminal, by its UserID.
    Duplicate(String),
    Other(i64),
}

impl EnrollResult {
    /// Reads the `content` of an `EnrollUserMediaData` answer: `Result` 1 captured,
    /// 2 failed or timed out, 3 already registered to the user in `Repetition`.
    pub fn from_content(content: &Value) -> Self {
        match content.get("Result").and_then(Value::as_i64) {
            Some(1) => EnrollResult::Captured,
            Some(2) => EnrollResult::Failed,
            Some(3) => EnrollResult::Duplicate(
                content
                    .get("Repetition")
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default(),
            ),
            Some(code) => EnrollResult::Other(code),
            None => EnrollResult::Other(-1),
        }
    }
}

/// Door commands. Deliberately only opening: the remote page also exposes keep-open,
/// lock-down, fire alarm and restart, none of which belong behind a casual button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorCommand {
    OpenDoor,
}

impl DoorCommand {
    fn wire(self) -> &'static str {
        match self {
            DoorCommand::OpenDoor => "OpenDoor",
        }
    }
}

/// One page of a list endpoint.
#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub total: i64,
    pub items: Vec<Value>,
}

impl Page {
    fn from_content(content: Value) -> Result<Self, Dsf881Error> {
        let total = content
            .get("TotalCount")
            .and_then(Value::as_i64)
            .ok_or_else(|| Dsf881Error::Protocol("list without TotalCount".to_string()))?;
        let items = content
            .get("DataList")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(Page { total, items })
    }
}

/// A connection to one terminal. Cheap to build: tokens are cached across clients.
pub struct Dsf881Client {
    base: String,
    password: String,
    http: reqwest::Client,
}

impl Dsf881Client {
    pub fn new(ip: &str, port: i64, password: &str) -> Result<Self, Dsf881Error> {
        let ip = ip.trim();
        if ip.is_empty() {
            return Err(Dsf881Error::NotConfigured);
        }
        let base = if port == 80 || port <= 0 {
            format!("http://{}", ip)
        } else {
            format!("http://{}:{}", ip, port)
        };
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|e| Dsf881Error::Protocol(format!("http client: {}", e)))?;
        Ok(Dsf881Client {
            base,
            password: password.to_string(),
            http,
        })
    }

    fn cache_key(&self) -> String {
        // The password itself is not kept in the key, only its hash.
        format!("{}#{}", self.base, login_hash("", &self.password))
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base, path.trim_start_matches('/'))
    }

    // --- unauthenticated -----------------------------------------------------------

    /// The terminal's serial number. Needs no login, so it doubles as a reachability check.
    pub async fn device_sn(&self) -> Result<String, Dsf881Error> {
        let content = self.get_open("/api/GetDeviceSN").await?;
        content
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| Dsf881Error::Protocol("serial number is not a string".to_string()))
    }

    /// True while the terminal has no admin password yet. It then refuses every
    /// authenticated call until one is set at `http://<ip>`.
    pub async fn admin_password_is_empty(&self) -> Result<bool, Dsf881Error> {
        let content = self.get_open("/api/User/CheckAdminPasswordIsEmpty").await?;
        Ok(content.get("IsEmpty").and_then(Value::as_i64) == Some(1))
    }

    async fn get_open(&self, path: &str) -> Result<Value, Dsf881Error> {
        let response = self
            .http
            .get(self.url(path))
            .send()
            .await
            .map_err(send_error)?;
        parse_envelope(response).await?.into_content()
    }

    // --- authentication ------------------------------------------------------------

    async fn login(&self) -> Result<String, Dsf881Error> {
        let key = self.cache_key();

        if let Some(at) = FAILED_LOGINS.lock().ok().and_then(|m| m.get(&key).copied()) {
            if at.elapsed() < FAILED_LOGIN_BACKOFF {
                return Err(Dsf881Error::LoginBackoff);
            }
        }

        let salt = uuid::Uuid::new_v4().to_string();
        let body = json!({ "password": login_hash(&salt, &self.password), "Hash": salt });
        let response = self
            .http
            .post(self.url("/api/User/Login"))
            .json(&body)
            .send()
            .await
            .map_err(send_error)?;

        let content = match parse_envelope(response).await?.into_content() {
            Ok(content) => content,
            Err(Dsf881Error::Device { code, .. }) if code == ERR_LOGIN_WRONG_PASSWORD => {
                remember_failed_login(&key);
                return Err(Dsf881Error::WrongPassword);
            }
            Err(Dsf881Error::Device { code, .. }) if code == ERR_LOGIN_LOCKED => {
                remember_failed_login(&key);
                return Err(Dsf881Error::LockedOut);
            }
            Err(e) => return Err(e),
        };

        let token = content
            .get("token")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| Dsf881Error::Protocol("login answered without a token".to_string()))?
            .to_string();
        let expires_at = content
            .get("expiration")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| chrono::Utc::now().timestamp() + 600);

        if let Ok(mut failed) = FAILED_LOGINS.lock() {
            failed.remove(&key);
        }
        if let Ok(mut tokens) = TOKENS.lock() {
            tokens.insert(
                key,
                CachedToken {
                    token: token.clone(),
                    expires_at,
                },
            );
        }
        Ok(token)
    }

    async fn token(&self) -> Result<String, Dsf881Error> {
        let cached = TOKENS
            .lock()
            .ok()
            .and_then(|m| m.get(&self.cache_key()).cloned());
        // The expiry is in the terminal's clock, which may drift from ours. A token
        // the terminal rejects early is caught by the ERR_TOKEN retry in `call`.
        if let Some(t) = cached {
            if t.expires_at - TOKEN_RENEW_MARGIN_SECS > chrono::Utc::now().timestamp() {
                return Ok(t.token);
            }
        }
        self.login().await
    }

    fn forget_token(&self) {
        if let Ok(mut tokens) = TOKENS.lock() {
            tokens.remove(&self.cache_key());
        }
    }

    /// Logs in now, even when a token is cached. Used by the connection test, which
    /// must prove the password works rather than trust an old token.
    pub async fn verify_login(&self) -> Result<(), Dsf881Error> {
        self.forget_token();
        self.login().await.map(|_| ())
    }

    // --- authenticated calls -------------------------------------------------------

    async fn call(&self, path: &str, body: &Value, timeout: Duration) -> Result<Value, Dsf881Error> {
        let mut retried = false;
        loop {
            let token = self.token().await?;
            let response = self
                .http
                .post(self.url(path))
                .bearer_auth(&token)
                .timeout(timeout)
                .json(body)
                .send()
                .await
                .map_err(send_error)?;

            match parse_envelope(response).await?.into_content() {
                Err(Dsf881Error::Device { code, .. }) if code == ERR_TOKEN && !retried => {
                    // Expired, or the terminal restarted and forgot it. One fresh
                    // login, then give up rather than loop.
                    self.forget_token();
                    retried = true;
                }
                other => return other,
            }
        }
    }

    /// One page of the users stored on the terminal. Pages start at 1.
    pub async fn people_search(&self, page: i64, page_size: i64) -> Result<Page, Dsf881Error> {
        let content = self
            .call(
                "/api/People/Search",
                &json!({ "PageIndex": page.max(1), "PageSize": page_size.clamp(1, 100) }),
                REQUEST_TIMEOUT,
            )
            .await?;
        Page::from_content(content)
    }

    /// The terminal's full record for one user, including the face template
    /// (`FaceFeature`, base64), fingerprint templates and the photo's path on the device.
    pub async fn people_get_detail(&self, user_id: &str) -> Result<Value, Dsf881Error> {
        self.call(
            "/api/People/GetDetail",
            &json!({ "UserID": user_id }),
            REQUEST_TIMEOUT,
        )
        .await
    }

    /// Creates or overwrites one user.
    ///
    /// `record` is the same JSON object the web admin posts as `PeopleJson`. `photo`,
    /// when given, is a JPEG sent alongside it as the `Photo` file part; the record's
    /// `Photo`, `PhotoLen` and `PhotoMD5` must describe it.
    pub async fn people_save(
        &self,
        record: &Value,
        photo: Option<&[u8]>,
    ) -> Result<Value, Dsf881Error> {
        let user_id = record
            .get("UserID")
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(|| Dsf881Error::Invalid("a user record needs a UserID".to_string()))?;

        let people_json = serde_json::to_string(record)
            .map_err(|e| Dsf881Error::Protocol(format!("encode user: {}", e)))?;
        let boundary = format!("----gymapp{}", uuid::Uuid::new_v4().simple());
        let photo_part = photo.map(|bytes| (format!("{}.jpg", user_id), bytes));
        let body = multipart_body(&boundary, &people_json, photo_part);

        let mut retried = false;
        loop {
            let token = self.token().await?;
            let response = self
                .http
                .post(self.url("/api/People/New"))
                .bearer_auth(&token)
                .timeout(UPLOAD_TIMEOUT)
                .header(
                    reqwest::header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .body(body.clone())
                .send()
                .await
                .map_err(send_error)?;

            match parse_envelope(response).await?.into_content() {
                Err(Dsf881Error::Device { code, .. }) if code == ERR_TOKEN && !retried => {
                    self.forget_token();
                    retried = true;
                }
                other => return other,
            }
        }
    }

    /// Deletes the given users and nobody else.
    ///
    /// The terminal treats an empty list as "delete everyone", so an empty list is
    /// refused here, and the request always says `DeleteALL: 0`.
    pub async fn people_delete(&self, user_ids: &[String]) -> Result<(), Dsf881Error> {
        let body = delete_body(user_ids)?;
        self.call("/api/People/Delete", &body, REQUEST_TIMEOUT)
            .await
            .map(|_| ())
    }

    /// Asks the terminal to capture a face or fingerprint for a user it already holds.
    /// The terminal prompts the person and answers once they have presented, or timed out.
    pub async fn enroll(
        &self,
        user_id: &str,
        kind: EnrollKind,
        index: i64,
    ) -> Result<EnrollResult, Dsf881Error> {
        let content = self
            .call(
                "/api/People/EnrollUserMediaData",
                &json!({ "UserID": user_id, "EnrollType": kind.wire(), "EnrollIndex": index }),
                ENROLL_TIMEOUT,
            )
            .await?;
        Ok(EnrollResult::from_content(&content))
    }

    /// Downloads the photo stored at `path` on the terminal (the `Photo` field of a
    /// user detail, e.g. `/data/...jpg`). Read-only.
    ///
    /// Not confirmed against the web admin: this assumes the terminal serves the
    /// file at that path on its web port, behind the same bearer token as the API.
    /// Anything that is not a JPEG or PNG answer is treated as "no photo" rather than
    /// an error, so a different serving scheme shows the monogram instead of failing.
    pub async fn photo(&self, path: &str) -> Result<Option<Vec<u8>>, Dsf881Error> {
        let path = path.trim();
        if path.is_empty() || path.contains("://") || path.contains("..") {
            return Ok(None);
        }
        let mut retried = false;
        loop {
            let token = self.token().await?;
            let response = self
                .http
                .get(self.url(path))
                .bearer_auth(&token)
                .send()
                .await
                .map_err(send_error)?;
            let status = response.status();
            if status == reqwest::StatusCode::UNAUTHORIZED && !retried {
                self.forget_token();
                retried = true;
                continue;
            }
            if !status.is_success() {
                log::debug!("DS-F881 photo {}: HTTP {}", path, status);
                return Ok(None);
            }
            let bytes = response.bytes().await.map_err(send_error)?;
            if bytes.len() > MAX_PHOTO_BYTES || image_mime(&bytes).is_none() {
                log::debug!("DS-F881 photo {}: not an image ({} bytes)", path, bytes.len());
                return Ok(None);
            }
            return Ok(Some(bytes.to_vec()));
        }
    }

    pub async fn door(&self, command: DoorCommand) -> Result<(), Dsf881Error> {
        let mut body = serde_json::Map::new();
        body.insert(command.wire().to_string(), Value::Bool(true));
        self.call("/api/Device/Remote", &Value::Object(body), REQUEST_TIMEOUT)
            .await
            .map(|_| ())
    }

    /// One page of recognition records (scans), oldest first. Each carries a
    /// sequential `RecordID`, the `UserID`, and `RecordDate` in unix seconds.
    pub async fn identify_records(&self, page: i64, page_size: i64) -> Result<Page, Dsf881Error> {
        let content = self
            .call(
                "/api/Record/Identify/Search",
                &json!({ "PageIndex": page.max(1), "PageSize": page_size.clamp(1, 100) }),
                REQUEST_TIMEOUT,
            )
            .await?;
        Page::from_content(content)
    }
}

/// A request that never got an answer. A timeout is kept apart from a failed
/// connection, because during enrolment the two mean different things.
fn send_error(e: reqwest::Error) -> Dsf881Error {
    if e.is_timeout() {
        Dsf881Error::TimedOut
    } else {
        Dsf881Error::Unreachable(e.to_string())
    }
}

/// Largest photo accepted from a terminal. Its own uploads are a few hundred KB.
const MAX_PHOTO_BYTES: usize = 5 * 1024 * 1024;

/// The image type of a downloaded photo, from its first bytes.
pub fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else {
        None
    }
}

fn remember_failed_login(key: &str) {
    if let Ok(mut failed) = FAILED_LOGINS.lock() {
        failed.insert(key.to_string(), Instant::now());
    }
}

async fn parse_envelope(response: reqwest::Response) -> Result<Envelope, Dsf881Error> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(send_error)?;
    serde_json::from_str::<Envelope>(&text).map_err(|_| {
        let snippet: String = text.chars().take(120).collect();
        Dsf881Error::Protocol(format!("HTTP {} with body '{}'", status, snippet))
    })
}

fn delete_body(user_ids: &[String]) -> Result<Value, Dsf881Error> {
    let ids: Vec<&str> = user_ids
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if ids.is_empty() {
        return Err(Dsf881Error::Invalid(
            "refusing to send an empty delete: the terminal would delete every user".to_string(),
        ));
    }
    Ok(json!({ "UserIDs": ids, "DeleteALL": 0 }))
}

/// Builds the `multipart/form-data` body the web admin sends to `People/New`: a
/// `PeopleJson` text part and, optionally, a `Photo` JPEG part.
fn multipart_body(boundary: &str, people_json: &str, photo: Option<(String, &[u8])>) -> Vec<u8> {
    let mut body = Vec::new();
    if let Some((filename, bytes)) = photo {
        body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"Photo\"; filename=\"{}\"\r\n\
                 Content-Type: image/jpeg\r\n\r\n",
                filename
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"PeopleJson\"\r\n\r\n");
    body.extend_from_slice(people_json.as_bytes());
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{}--\r\n", boundary).as_bytes());
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_hash_matches_what_the_terminal_accepted() {
        // Same scheme that logged in to both commissioning terminals.
        assert_eq!(login_hash("abc", "1234"), "48AC79D7601862E322640F66245F46BE");
    }

    #[test]
    fn an_empty_delete_is_refused_because_the_terminal_would_wipe_everyone() {
        assert!(delete_body(&[]).is_err());
        assert!(delete_body(&["  ".to_string()]).is_err());
    }

    #[test]
    fn a_delete_always_names_its_users_and_never_asks_for_all() {
        let body = delete_body(&["M12".to_string(), " S3 ".to_string()]).unwrap();
        assert_eq!(body["DeleteALL"], 0);
        assert_eq!(body["UserIDs"], json!(["M12", "S3"]));
    }

    #[test]
    fn a_refusal_carries_the_terminals_code_and_reason() {
        let env: Envelope = serde_json::from_str(
            r#"{ "result": false , "errCode": 10000 , "error": "Token is invalid"   }"#,
        )
        .unwrap();
        match env.into_content() {
            Err(Dsf881Error::Device { code, message }) => {
                assert_eq!(code, ERR_TOKEN);
                assert_eq!(message, "Token is invalid");
            }
            other => panic!("expected a device refusal, got {:?}", other),
        }
    }

    #[test]
    fn a_list_page_reads_total_and_rows() {
        let env: Envelope = serde_json::from_str(
            r#"{"result":true,"content":{"DataList":[{"UserID":"1"}],"PageIndex":1,"PageSize":5,"TotalCount":44}}"#,
        )
        .unwrap();
        let page = Page::from_content(env.into_content().unwrap()).unwrap();
        assert_eq!(page.total, 44);
        assert_eq!(page.items.len(), 1);
    }

    #[test]
    fn the_serial_number_answer_is_a_bare_string() {
        let env: Envelope =
            serde_json::from_str(r#"{ "result": true , "content": "FC-8255H25071004" }"#).unwrap();
        assert_eq!(env.into_content().unwrap(), json!("FC-8255H25071004"));
    }

    #[test]
    fn multipart_body_puts_the_record_in_people_json() {
        let body = multipart_body("B", r#"{"UserID":"M1"}"#, None);
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains("name=\"PeopleJson\"\r\n\r\n{\"UserID\":\"M1\"}\r\n"));
        assert!(text.ends_with("--B--\r\n"));
        assert!(!text.contains("name=\"Photo\""));
    }

    #[test]
    fn multipart_body_attaches_the_photo_as_a_jpeg_file() {
        let body = multipart_body("B", "{}", Some(("M1.jpg".to_string(), &[0xFF, 0xD8])));
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("name=\"Photo\"; filename=\"M1.jpg\""));
        assert!(text.contains("Content-Type: image/jpeg"));
    }

    #[test]
    fn enrolment_results_are_decoded() {
        assert_eq!(EnrollResult::from_content(&json!({"Result": 1})), EnrollResult::Captured);
        assert_eq!(EnrollResult::from_content(&json!({"Result": 2})), EnrollResult::Failed);
        assert_eq!(
            EnrollResult::from_content(&json!({"Result": 3, "Repetition": "100000007"})),
            EnrollResult::Duplicate("100000007".to_string())
        );
        assert_eq!(
            EnrollResult::from_content(&json!({"Result": 3, "Repetition": 5})),
            EnrollResult::Duplicate("5".to_string())
        );
        assert_eq!(EnrollResult::from_content(&json!({})), EnrollResult::Other(-1));
    }

    #[test]
    fn only_jpeg_and_png_count_as_photos() {
        assert_eq!(image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(image_mime(b"\x89PNG\r\n"), Some("image/png"));
        assert_eq!(image_mime(br#"{"result":false}"#), None);
        assert_eq!(image_mime(b"<html>"), None);
    }

    #[test]
    fn port_80_is_left_out_of_the_address() {
        let c = Dsf881Client::new("192.168.1.152", 80, "x").unwrap();
        assert_eq!(c.url("/api/GetDeviceSN"), "http://192.168.1.152/api/GetDeviceSN");
        let c = Dsf881Client::new("192.168.1.152", 8080, "x").unwrap();
        assert_eq!(c.url("api/x"), "http://192.168.1.152:8080/api/x");
    }

    #[test]
    fn a_terminal_without_an_address_is_not_configured() {
        assert!(matches!(
            Dsf881Client::new("  ", 80, "x"),
            Err(Dsf881Error::NotConfigured)
        ));
    }
}
