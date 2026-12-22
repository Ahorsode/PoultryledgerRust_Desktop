//! What the web app's `/api/desktop/*` takes and answers. The other side is
//! `src/app/api/desktop` there; `docs/desktop-sync.md` describes it.

use std::time::Duration;

use pl_store::sync::{Outcome, Outgoing, PulledPage};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    /// No answer at all: no internet, or the server is down.
    #[error("The server could not be reached. Check your internet connection.")]
    Offline,
    /// The server answered with a reason; `message` is written for people.
    #[error("{message}")]
    Refused {
        status: u16,
        code: String,
        message: String,
    },
    /// An answer that is not ours: an old website, or a page put in between by a network.
    #[error("The website did not answer as expected. It may not offer desktop sign-in yet.")]
    Unexpected,
}

impl ApiError {
    pub fn code(&self) -> &str {
        match self {
            Self::Refused { code, .. } => code,
            _ => "",
        }
    }
}

pub type Result<T> = std::result::Result<T, ApiError>;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub access_token: String,
    /// Seconds.
    pub expires_in: u64,
    pub refresh_token: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: String,
    pub firstname: Option<String>,
    pub surname: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub phone_number: Option<String>,
    #[serde(default)]
    pub must_change_password: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FarmAccess {
    pub id: String,
    pub name: String,
    pub role: String,
    pub is_owner: bool,
    pub license: String,
}

/// The answer to signing in and to refreshing.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SignedIn {
    #[serde(flatten)]
    pub tokens: Tokens,
    pub user: Person,
    pub farms: Vec<FarmAccess>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pushed {
    pub results: Vec<PushedOne>,
    pub stopped: Option<Stopped>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushedOne {
    pub mutation_id: String,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stopped {
    pub mutation_id: String,
    pub code: String,
    pub message: String,
}

/// The server, or a stand-in for tests.
pub trait Server: Send + Sync {
    fn login(
        &self,
        identifier: &str,
        password: &str,
        hardware_id: &str,
        device_name: &str,
    ) -> Result<SignedIn>;
    /// Ends a sign-in through the browser.
    fn exchange(
        &self,
        code: &str,
        verifier: &str,
        hardware_id: &str,
        device_name: &str,
    ) -> Result<SignedIn>;
    fn refresh(&self, refresh_token: &str) -> Result<SignedIn>;
    fn logout(&self, refresh_token: &str) -> Result<()>;
    fn change_password(&self, access_token: &str, new_password: &str) -> Result<Tokens>;
    fn pull(&self, access_token: &str, farm_id: &str, cursor: Option<&str>) -> Result<PulledPage>;
    fn push(&self, access_token: &str, farm_id: &str, batch: &[Outgoing]) -> Result<Pushed>;
}

/// Room for a full page of long records.
const MAX_ANSWER: u64 = 64 * 1024 * 1024;

pub struct HttpServer {
    base: String,
    agent: ureq::Agent,
}

impl HttpServer {
    /// `base` is the website's address, e.g. `https://www.poultryledger.com`.
    pub fn new(base: &str) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            // What Windows trusts, so that office networks and antivirus work.
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(90)))
            .http_status_as_error(false)
            // A redirect would carry the password or token somewhere else.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent(concat!("PoultryLedgerDesktop/", env!("CARGO_PKG_VERSION")))
            .tls_config(tls)
            .build()
            .into();
        Self {
            base: base.trim_end_matches('/').to_owned(),
            agent,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api/desktop/{path}", self.base)
    }

    fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        token: Option<&str>,
        body: &Value,
    ) -> Result<T> {
        let mut request = self.agent.post(self.url(path));
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        read(request.send_json(body))
    }
}

fn read<T: DeserializeOwned>(
    answer: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<T> {
    let mut answer = answer.map_err(|error| {
        tracing::info!(%error, "no answer from the server");
        ApiError::Offline
    })?;
    let status = answer.status().as_u16();
    let text = answer
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_to_string()
        .map_err(|error| {
            tracing::info!(%error, "the server's answer was cut off");
            ApiError::Offline
        })?;
    understand(status, &text)
}

fn understand<T: DeserializeOwned>(status: u16, text: &str) -> Result<T> {
    #[derive(Deserialize)]
    struct Problem {
        error: Reason,
    }
    #[derive(Deserialize)]
    struct Reason {
        code: String,
        message: String,
    }
    if (200..300).contains(&status) {
        return serde_json::from_str(text).map_err(|error| {
            tracing::warn!(%error, status, "an answer could not be read");
            ApiError::Unexpected
        });
    }
    match serde_json::from_str::<Problem>(text) {
        Ok(Problem { error }) => Err(ApiError::Refused {
            status,
            code: error.code,
            message: error.message,
        }),
        // The hosting's own error page while the site restarts.
        Err(_) if matches!(status, 502..=504) => Err(ApiError::Offline),
        Err(_) => {
            tracing::warn!(status, "the server refused without a reason");
            Err(ApiError::Unexpected)
        }
    }
}

impl Server for HttpServer {
    fn login(
        &self,
        identifier: &str,
        password: &str,
        hardware_id: &str,
        device_name: &str,
    ) -> Result<SignedIn> {
        self.post(
            "auth/login",
            None,
            &json!({ "identifier": identifier, "password": password, "hardwareId": hardware_id, "deviceName": device_name }),
        )
    }

    fn exchange(
        &self,
        code: &str,
        verifier: &str,
        hardware_id: &str,
        device_name: &str,
    ) -> Result<SignedIn> {
        self.post(
            "auth/exchange",
            None,
            &json!({ "code": code, "verifier": verifier, "hardwareId": hardware_id, "deviceName": device_name }),
        )
    }

    fn refresh(&self, refresh_token: &str) -> Result<SignedIn> {
        self.post(
            "auth/refresh",
            None,
            &json!({ "refreshToken": refresh_token }),
        )
    }

    fn logout(&self, refresh_token: &str) -> Result<()> {
        self.post::<Value>(
            "auth/logout",
            None,
            &json!({ "refreshToken": refresh_token }),
        )
        .map(|_| ())
    }

    fn change_password(&self, access_token: &str, new_password: &str) -> Result<Tokens> {
        self.post(
            "auth/change-password",
            Some(access_token),
            &json!({ "newPassword": new_password }),
        )
    }

    fn pull(&self, access_token: &str, farm_id: &str, cursor: Option<&str>) -> Result<PulledPage> {
        let mut request = self
            .agent
            .get(self.url("sync/pull"))
            .query("farmId", farm_id)
            .header("Authorization", format!("Bearer {access_token}"));
        if let Some(cursor) = cursor {
            request = request.query("cursor", cursor);
        }
        read(request.call())
    }

    fn push(&self, access_token: &str, farm_id: &str, batch: &[Outgoing]) -> Result<Pushed> {
        self.post(
            "sync/push",
            Some(access_token),
            &json!({ "farmId": farm_id, "mutations": batch }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pl_store::sync::{Change, Rejection};

    #[test]
    fn reads_what_the_web_app_answers() {
        let page: PulledPage = understand(
            200,
            r#"{"changes":[{"table":"houses","op":"upsert","row":{"id":"h1"}},{"table":"houses","op":"delete","id":"h2"}],
                "nextCursor":"1.5.6.abc","hasMore":true,"reset":false}"#,
        )
        .unwrap();
        assert!(page.has_more);
        assert_eq!(
            page.changes[1],
            Change::Delete {
                table: "houses".into(),
                id: "h2".into()
            }
        );

        let pushed: Pushed = understand(
            200,
            r#"{"results":[{"mutationId":"m1","status":"applied"},
                {"mutationId":"m2","status":"rejected","error":{"code":"NOT_FOUND","message":"Gone"}}],
                "stopped":{"mutationId":"m3","code":"UNSUPPORTED","message":"Later"}}"#,
        )
        .unwrap();
        assert_eq!(pushed.results[0].outcome, Outcome::Applied);
        assert_eq!(
            pushed.results[1].outcome,
            Outcome::Rejected {
                error: Rejection {
                    code: "NOT_FOUND".into(),
                    message: "Gone".into()
                }
            }
        );
        assert_eq!(pushed.stopped.unwrap().code, "UNSUPPORTED");
    }

    #[test]
    fn tells_a_refusal_from_a_page_that_is_not_ours() {
        let refused = understand::<Value>(
            401,
            r#"{"error":{"code":"SIGNED_OUT","message":"Sign in again."}}"#,
        )
        .unwrap_err();
        assert_eq!(
            (refused.code(), refused.to_string().as_str()),
            ("SIGNED_OUT", "Sign in again.")
        );
        assert_eq!(
            understand::<Value>(404, "<html>"),
            Err(ApiError::Unexpected)
        );
        assert_eq!(
            understand::<Value>(200, "<html>Hotel Wi-Fi</html>"),
            Err(ApiError::Unexpected)
        );
        assert_eq!(understand::<Value>(308, ""), Err(ApiError::Unexpected));
        assert_eq!(
            understand::<Value>(503, "Service Unavailable"),
            Err(ApiError::Offline)
        );
    }

    #[test]
    fn no_server_means_offline() {
        // Nothing listens on this port.
        let server = HttpServer::new("http://127.0.0.1:9");
        assert_eq!(server.refresh("x").unwrap_err(), ApiError::Offline);
    }
}
