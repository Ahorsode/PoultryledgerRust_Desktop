//! Signing in through the person's own browser (OAuth for installed apps, with
//! PKCE): the website sends the browser back to this computer with a one-time
//! code, which is worth nothing without the secret kept here.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};

/// How long someone may take in the browser.
pub const PATIENCE: Duration = Duration::from_secs(5 * 60);

pub struct BrowserSignIn {
    listener: TcpListener,
    state: String,
    /// Proves to the server that the code was made for this sign-in.
    pub verifier: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BrowserError {
    #[error("The browser could not be used to sign in on this computer")]
    Unavailable,
    #[error("Signing in took too long. Try again.")]
    TimedOut,
    #[error("Signing in was cancelled")]
    Cancelled,
}

fn random() -> Result<String, BrowserError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| BrowserError::Unavailable)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl BrowserSignIn {
    /// Starts listening, on this computer only and on any free port.
    pub fn start() -> Result<Self, BrowserError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| {
            tracing::error!(%error, "listening for the browser failed");
            BrowserError::Unavailable
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|_| BrowserError::Unavailable)?;
        Ok(Self {
            listener,
            state: random()?,
            verifier: random()?,
        })
    }

    /// The page to open. `website` is its address, `computer` this computer's name.
    pub fn url(&self, website: &str, computer: &str) -> Result<String, BrowserError> {
        let port = self
            .listener
            .local_addr()
            .map_err(|_| BrowserError::Unavailable)?
            .port();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.as_bytes()));
        Ok(format!(
            "{}/connect-computer?challenge={challenge}&state={}&port={port}&name={}",
            website.trim_end_matches('/'),
            self.state,
            encode(computer)
        ))
    }

    /// Waits for the browser to come back, and returns the code it brings.
    /// Requests that are not the answer (an icon, another program) are ignored.
    pub fn wait(
        &self,
        patience: Duration,
        cancelled: impl Fn() -> bool,
    ) -> Result<String, BrowserError> {
        let until = Instant::now() + patience;
        loop {
            if cancelled() {
                return Err(BrowserError::Cancelled);
            }
            if Instant::now() >= until {
                return Err(BrowserError::TimedOut);
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(code) = self.answer(stream) {
                        return Ok(code);
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    fn answer(&self, mut stream: TcpStream) -> Option<String> {
        stream.set_nonblocking(false).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        let mut line = String::new();
        BufReader::new((&stream).take(4096))
            .read_line(&mut line)
            .ok()?;
        let code = self.code_in(&line);
        let (status, text) = match code {
            Some(_) => (
                "200 OK",
                "You can close this tab and go back to Poultry Ledger.",
            ),
            None => ("404 Not Found", "Nothing here."),
        };
        let page = format!(
            "<!doctype html><meta charset=utf-8><title>Poultry Ledger</title>\
             <body style=\"font:16px system-ui;display:grid;place-items:center;min-height:90vh\"><p>{text}</p>"
        );
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
             Referrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        code
    }

    /// From `GET /?code=…&state=… HTTP/1.1`, if the state is ours.
    fn code_in(&self, line: &str) -> Option<String> {
        let query = line.strip_prefix("GET /?")?.split(' ').next()?;
        let value = |name: &str| {
            query
                .split('&')
                .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
        };
        (value("state")? == self.state)
            .then(|| value("code"))
            .flatten()
            .filter(|code| !code.is_empty())
            .map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(port: u16, path: &str) -> String {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    #[test]
    fn takes_only_the_answer_to_its_own_question() {
        let sign_in = BrowserSignIn::start().unwrap();
        let port = sign_in.listener.local_addr().unwrap().port();
        let state = sign_in.state.clone();
        let browser = std::thread::spawn(move || {
            assert!(ask(port, "/favicon.ico").starts_with("HTTP/1.1 404"));
            assert!(ask(port, "/?code=stolen&state=someone-elses").starts_with("HTTP/1.1 404"));
            assert!(ask(port, &format!("/?code=&state={state}")).starts_with("HTTP/1.1 404"));
            ask(port, &format!("/?code=abc_123-x&state={state}"))
        });
        let code = sign_in.wait(Duration::from_secs(10), || false).unwrap();
        assert_eq!(code, "abc_123-x");
        assert!(browser.join().unwrap().contains("You can close this tab"));
    }

    #[test]
    fn the_address_says_enough_and_not_the_secret() {
        let sign_in = BrowserSignIn::start().unwrap();
        let url = sign_in
            .url("https://farm.example/", "Ama's PC & co")
            .unwrap();
        assert!(url.starts_with("https://farm.example/connect-computer?challenge="));
        assert!(url.ends_with("&name=Ama%27s%20PC%20%26%20co"));
        assert!(!url.contains(&sign_in.verifier));
        assert_eq!(sign_in.verifier.len(), 43);
        let other = BrowserSignIn::start().unwrap();
        assert!(other.verifier != sign_in.verifier && other.state != sign_in.state);
    }

    #[test]
    fn gives_up_when_asked_or_when_it_takes_too_long() {
        let sign_in = BrowserSignIn::start().unwrap();
        assert_eq!(
            sign_in.wait(PATIENCE, || true),
            Err(BrowserError::Cancelled)
        );
        assert_eq!(
            sign_in.wait(Duration::from_millis(150), || false),
            Err(BrowserError::TimedOut)
        );
    }
}
