//! Each attempt owns its ephemeral listener and PKCE verifier. Ignore
//! unrelated connections until the correct browser response or the deadline.
use super::{DYNAMIC, Error, RESOURCE, Registration, check, credential, valid_client};
use oauth2::{CsrfToken, PkceCodeChallenge, PkceCodeVerifier};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    time::{Duration, Instant},
};
use url::{Url, form_urlencoded};

pub(super) struct Attempt {
    listener: TcpListener,
    state: CsrfToken,
    issued: Option<String>,
    url: Url,
    pub(super) redirect: String,
    pub(super) nonce: CsrfToken,
    pub(super) verifier: PkceCodeVerifier,
}

pub(super) struct Callback {
    pub(super) client_id: String,
    pub(super) code: String,
}

impl Attempt {
    pub(super) fn new(
        host_id: &str,
        previous: Option<&Registration>,
        pending: Option<&str>,
    ) -> Result<Self, Error> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| Error::SignIn)?;
        listener.set_nonblocking(true).map_err(|_| Error::SignIn)?;
        let addr = listener.local_addr().map_err(|_| Error::SignIn)?;
        let redirect = format!("http://{addr}/auth/callback");
        let issued = previous.map(|p| p.client_id.as_str()).or(pending);
        let state = CsrfToken::new_random_len(32);
        let nonce = CsrfToken::new_random_len(32);
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let mut url = Url::parse("https://auth.openai.com/api/accounts/authorize").unwrap();
        url.query_pairs_mut().extend_pairs([
            ("client_id", issued.unwrap_or(DYNAMIC)),
            ("ext_agent_host_id", host_id),
            ("response_type", "code"),
            (
                "scope",
                "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
            ),
            ("resource", RESOURCE),
            ("redirect_uri", &redirect),
            ("state", state.secret()),
            ("nonce", nonce.secret()),
            ("code_challenge_method", "S256"),
            ("code_challenge", challenge.as_str()),
        ]);
        if let Some(old) = previous {
            if super::USE_ACCOUNT_HINTS {
                if let Some(token) = old.id_token.as_deref() {
                    url.query_pairs_mut().append_pair("id_token_hint", token);
                }
                if let Some(email) = old.email.as_deref() {
                    url.query_pairs_mut().append_pair("login_hint", email);
                }
            }
            if old.is_signed_in() && !old.can_use_plan() {
                url.query_pairs_mut().append_pair("prompt", "consent");
            }
        } else if issued.is_none() {
            url.query_pairs_mut()
                .append_pair("agent_name_hint", "Sakina");
        }
        Ok(Self {
            listener,
            state,
            issued: issued.map(str::to_owned),
            url,
            redirect,
            nonce,
            verifier,
        })
    }

    fn callback(&self, path: &str) -> Option<Result<Callback, Error>> {
        let query = path.strip_prefix("/auth/callback?")?;
        if query.contains('#') {
            return None;
        }
        let parameters = form_urlencoded::parse(query.as_bytes()).collect::<Vec<_>>();
        let values = |key: &str| {
            parameters
                .iter()
                .filter(|(k, _)| k == key)
                .map(|(_, v)| v.as_ref())
                .collect::<Vec<_>>()
        };
        if values("state") != [self.state.secret().as_str()] {
            return None;
        }
        if let Some(error) = values("error").first() {
            return Some(Err(if *error == "access_denied" {
                Error::Denied
            } else {
                Error::SignIn
            }));
        }
        let clients = values("client_id");
        let client = match clients.as_slice() {
            [value] if valid_client(value) => *value,
            [] if self.issued.is_some() => self.issued.as_deref()?,
            _ => return Some(Err(Error::SignIn)),
        };
        if self
            .issued
            .as_deref()
            .is_some_and(|expected| expected != client)
        {
            return Some(Err(Error::WrongAccount));
        }
        Some(match values("code").as_slice() {
            [code] if credential(code) => Ok(Callback {
                client_id: client.into(),
                code: (*code).into(),
            }),
            _ => Err(Error::SignIn),
        })
    }

    fn accept(&self, mut stream: TcpStream) -> Option<Result<Callback, Error>> {
        stream.set_nonblocking(false).ok()?;
        stream
            .set_write_timeout(Some(Duration::from_secs(1)))
            .ok()?;
        let deadline = Instant::now() + Duration::from_secs(1);
        let mut buf = [0u8; 16 * 1024];
        let mut used = 0;
        let result = loop {
            stream
                .set_read_timeout(Some(deadline.checked_duration_since(Instant::now())?))
                .ok()?;
            let n = stream.read(&mut buf[used..]).ok()?;
            if n == 0 {
                return None;
            }
            used += n;
            let mut headers = [httparse::EMPTY_HEADER; 64];
            let mut request = httparse::Request::new(&mut headers);
            if !request.parse(&buf[..used]).ok()?.is_complete() {
                continue;
            }
            let addr = self.listener.local_addr().ok()?.to_string();
            let mut hosts = request
                .headers
                .iter()
                .filter(|h| h.name.eq_ignore_ascii_case("Host"));
            if request.method != Some("GET")
                || hosts.next()?.value != addr.as_bytes()
                || hosts.next().is_some()
            {
                return None;
            }
            break self.callback(request.path?)?;
        };
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\n\
              Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n\
              Return to Sakina to check the sign-in result.",
        );
        Some(result)
    }

    pub(super) fn receive(
        &self,
        open: impl FnOnce(&str) -> Result<(), Error>,
        active: &impl Fn() -> bool,
    ) -> Result<Callback, Error> {
        open(self.url.as_str())?;
        let deadline = Instant::now() + Duration::from_secs(180);
        while Instant::now() < deadline {
            check(active)?;
            match self.listener.accept() {
                Ok((socket, addr)) => {
                    if addr.ip().is_loopback()
                        && let Some(result) = self.accept(socket)
                    {
                        check(active)?;
                        return result;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(60))
                }
                Err(_) => return Err(Error::SignIn),
            }
        }
        Err(Error::TimedOut)
    }
}
