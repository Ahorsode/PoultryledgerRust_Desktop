//! A signed-in session: a short-lived access token in memory, renewed with a
//! refresh token that changes at every use.

use std::time::{Duration, Instant};

use crate::api::{ApiError, Result, Server, SignedIn, Tokens};

/// Where the refresh token is kept between starts.
pub type Keep = Box<dyn Fn(&str) -> std::result::Result<(), String> + Send>;

pub struct Session {
    access: Option<(String, Instant)>,
    refresh_token: String,
    keep: Keep,
    /// The account as the last refresh described it, until someone takes it.
    news: Option<SignedIn>,
}

/// Renew a little early, so a token does not run out on its way.
const EARLY: Duration = Duration::from_secs(60);

impl Session {
    pub fn resume(refresh_token: String, keep: Keep) -> Self {
        Self {
            access: None,
            refresh_token,
            keep,
            news: None,
        }
    }

    pub fn start(tokens: &Tokens, keep: Keep) -> std::result::Result<Self, String> {
        let mut session = Self::resume(String::new(), keep);
        session.take(tokens)?;
        Ok(session)
    }

    /// Stores the new refresh token before the new access token is used: the
    /// server accepts the previous one only once more.
    pub fn take(&mut self, tokens: &Tokens) -> std::result::Result<(), String> {
        self.refresh_token = tokens.refresh_token.clone();
        let life = Duration::from_secs(tokens.expires_in).saturating_sub(EARLY);
        self.access = Some((tokens.access_token.clone(), Instant::now() + life));
        (self.keep)(&tokens.refresh_token)
    }

    pub fn refresh_token(&self) -> &str {
        &self.refresh_token
    }

    pub fn news(&mut self) -> Option<SignedIn> {
        self.news.take()
    }

    fn renew(&mut self, server: &dyn Server) -> Result<String> {
        let answer = server.refresh(&self.refresh_token)?;
        if let Err(error) = self.take(&answer.tokens) {
            tracing::error!(%error, "the new sign-in could not be stored; it lasts until the app closes");
        }
        let token = answer.tokens.access_token.clone();
        self.news = Some(answer);
        Ok(token)
    }

    /// Makes a request with a valid token; if the server finds it expired, once more with a new one.
    pub fn call<T>(
        &mut self,
        server: &dyn Server,
        request: impl Fn(&str) -> Result<T>,
    ) -> Result<T> {
        let token = match &self.access {
            Some((token, until)) if Instant::now() < *until => token.clone(),
            _ => self.renew(server)?,
        };
        match request(&token) {
            Err(ApiError::Refused { code, .. }) if code == "TOKEN_EXPIRED" => {
                self.access = None;
                let token = self.renew(server)?;
                request(&token)
            }
            other => other,
        }
    }
}
