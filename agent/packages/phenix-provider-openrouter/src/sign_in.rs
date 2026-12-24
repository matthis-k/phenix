//! Sign in with OpenRouter: OAuth PKCE that issues an ordinary API key.
//! It is not the OAuth token exchange that OAuth crates implement: there is no
//! client identity, and code and key travel as JSON.
//! <https://openrouter.ai/docs/guides/overview/auth/oauth>
use phenix_credentials::{
    SecretError,
    oauth::{CallbackError, GeneratedPkce, LoopbackHost, OAuthLoopbackListener},
};
use phenix_provider::sign_in::{Begun, KeySignIn, PendingSignIn, Progress};
use phenix_provider_sse::{Request, post_json};
use serde_json::{Value, json};
use std::time::Duration;
use url::Url;
use zeroize::Zeroizing;

const EXCHANGE: &str = "https://openrouter.ai/api/v1/auth/keys";

pub(crate) struct Browser;

impl KeySignIn for Browser {
    fn begin(&self) -> Result<Begun, SecretError> {
        let (pending, url) = begin(EXCHANGE)?;
        Ok((Box::new(pending), url))
    }
}

struct Pending {
    listener: OAuthLoopbackListener,
    pkce: GeneratedPkce,
    exchange: &'static str,
}

fn begin(exchange: &'static str) -> Result<(Pending, String), SecretError> {
    // OpenRouter documents `localhost` callbacks only. Codes last 10 minutes.
    let listener = OAuthLoopbackListener::bind(LoopbackHost::Localhost, Duration::from_secs(300))
        .map_err(|_| SecretError::Unavailable)?;
    let pkce = GeneratedPkce::new();
    let url = Url::parse_with_params(
        "https://openrouter.ai/auth",
        [
            ("callback_url", listener.redirect_uri().as_str()),
            ("code_challenge", pkce.challenge()),
            ("code_challenge_method", "S256"),
            ("state", pkce.state()),
            ("key_label", "Phenix"),
        ],
    )
    .map_err(|_| SecretError::InvalidOAuthConfiguration)?;
    let pending = Pending {
        listener,
        pkce,
        exchange,
    };
    Ok((pending, url.into()))
}

impl PendingSignIn for Pending {
    fn poll(&mut self) -> Result<Progress, SecretError> {
        let callback = match self.listener.poll() {
            Ok(Some(callback)) => callback,
            Ok(None) => return Ok(Progress::Waiting),
            Err(CallbackError::Expired) => return Ok(Progress::Expired),
            Err(_) => return Err(SecretError::InvalidOAuthCallback),
        };
        let key = code(callback.uri(), self.pkce.state()).and_then(|code| self.issue(&code));
        // The page reports what the browser did. Phenix still verifies the key.
        let _ = match &key {
            Ok(_) => callback.confirm(),
            Err(_) => callback.reject(),
        };
        key.map(Progress::Key)
    }
}

impl Pending {
    fn issue(&self, code: &str) -> Result<Zeroizing<String>, SecretError> {
        let failed = SecretError::OAuthExchangeFailed;
        let body = Zeroizing::new(
            json!({
                "code": code,
                "code_verifier": self.pkce.verifier(),
                "code_challenge_method": "S256",
            })
            .to_string(),
        );
        let answer = post_json(
            Request {
                endpoint: self.exchange,
                body: body.as_bytes(),
                headers: &[],
                timeout: Some(Duration::from_secs(20)),
                response_bytes: Some(64 * 1024),
            },
            || false,
        )
        .map(Zeroizing::new)
        .map_err(|_| failed)?;
        let mut answer: Value = serde_json::from_slice(&answer).map_err(|_| failed)?;
        match answer["key"].take() {
            Value::String(key) if !key.is_empty() => Ok(Zeroizing::new(key)),
            _ => Err(failed),
        }
    }
}

/// OpenRouter returns no code, and no state, when the user denies access.
fn code(callback: &str, state: &str) -> Result<Zeroizing<String>, SecretError> {
    let invalid = SecretError::InvalidOAuthCallback;
    let url = Url::parse(callback).map_err(|_| invalid)?;
    let single = |name: &str| {
        let mut values = url.query_pairs().filter(|(key, _)| key == name);
        match (values.next(), values.next()) {
            (Some((_, value)), None) if !value.is_empty() => Ok(value.into_owned()),
            _ => Err(invalid),
        }
    };
    if single("state")? != state {
        return Err(invalid);
    }
    single("code").map(Zeroizing::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::{TcpListener, TcpStream},
        thread,
    };

    /// Answer one key exchange and return its body.
    fn exchange(status: &'static str) -> (&'static str, thread::JoinHandle<Value>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/keys", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut length = 0;
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let answer = r#"{"key":"issued-key"}"#;
            write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .unwrap();
            serde_json::from_slice(&body).unwrap()
        });
        (Box::leak(url.into_boxed_str()), server)
    }

    /// Follow the redirect that OpenRouter would send.
    fn return_to(pending: &Pending, query: &str) -> TcpStream {
        let redirect = Url::parse(&pending.listener.redirect_uri()).unwrap();
        let port = redirect.port().unwrap();
        let mut browser = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            browser,
            "GET {}?{query} HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n",
            redirect.path()
        )
        .unwrap();
        browser
    }

    fn page(mut browser: TcpStream) -> String {
        let mut page = String::new();
        browser.read_to_string(&mut page).unwrap();
        page
    }

    #[test]
    fn an_authorized_browser_yields_a_key() {
        let (endpoint, server) = exchange("200 OK");
        let (mut pending, url) = begin(endpoint).unwrap();
        assert!(url.contains("callback_url=http%3A%2F%2Flocalhost%3A"));
        assert!(!url.contains(pending.pkce.verifier()));
        assert!(matches!(pending.poll(), Ok(Progress::Waiting)));
        let query = format!("code=fixture&state={}", pending.pkce.state());
        let browser = return_to(&pending, &query);
        let Ok(Progress::Key(key)) = pending.poll() else {
            panic!("expected a key");
        };
        assert_eq!(key.as_str(), "issued-key");
        assert!(page(browser).contains("Authentication completed"));
        let sent = server.join().unwrap();
        assert_eq!(sent["code"], "fixture");
        assert_eq!(sent["code_verifier"], pending.pkce.verifier());
        assert_eq!(sent["code_challenge_method"], "S256");
    }

    #[test]
    fn denied_forged_and_refused_attempts_yield_no_key() {
        for query in ["error=access_denied", "code=fixture&state=forged"] {
            let (mut pending, _) = begin("http://127.0.0.1:1/unused").unwrap();
            let browser = return_to(&pending, query);
            assert_eq!(
                pending.poll().err(),
                Some(SecretError::InvalidOAuthCallback)
            );
            assert!(page(browser).contains("Authentication failed"));
        }
        let (endpoint, server) = exchange("403 Forbidden");
        let (mut pending, _) = begin(endpoint).unwrap();
        let query = format!("code=expired&state={}", pending.pkce.state());
        let _browser = return_to(&pending, &query);
        assert_eq!(pending.poll().err(), Some(SecretError::OAuthExchangeFailed));
        server.join().unwrap();
    }
}
