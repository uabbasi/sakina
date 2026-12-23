//! Exercise a real loopback redirect and signed fixture tokens. No remote
//! endpoints, provider accounts or permanent signing keys are involved.
use super::*;
use aws_lc_rs::{
    rand::SystemRandom,
    rsa::{KeyPair, KeySize, PublicKeyComponents},
    signature::{KeyPair as _, RSA_PKCS1_SHA256},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io::Write,
    net::TcpStream,
    sync::LazyLock,
};
use url::Url;

const HOST: &str = "urn:uuid:00000000-1111-4222-8333-444444444444";
const CLIENT: &str = "oaiapp_fixture";
static SIGNER: LazyLock<KeyPair> = LazyLock::new(|| KeyPair::generate(KeySize::Rsa2048).unwrap());

fn jwk() -> Value {
    let key = PublicKeyComponents::from(SIGNER.public_key());
    json!({"kid":"fixture","alg":"RS256","use":"sig","kty":"RSA","n":B64.encode(key.n),"e":B64.encode(key.e)})
}

fn keys() -> Value {
    json!({"keys":[jwk()]})
}

fn claims(nonce: &str) -> Value {
    json!({"iss":"https://auth.openai.com","sub":"account","aud":CLIENT,"nonce":nonce,
        "exp":now().unwrap()+600,"email":"fixture+tag@example.test"})
}

fn token(header: Value, body: Value) -> String {
    let signed = format!(
        "{}.{}",
        B64.encode(header.to_string()),
        B64.encode(body.to_string())
    );
    let mut signature = vec![0u8; SIGNER.public_modulus_len()];
    SIGNER
        .sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            signed.as_bytes(),
            &mut signature,
        )
        .unwrap();
    format!("{signed}.{}", B64.encode(signature))
}

fn sign(body: Value) -> String {
    token(json!({"alg":"RS256","kid":"fixture"}), body)
}

#[test]
fn verify_signature_and_bind_identity_to_the_issued_client_and_nonce() {
    let keys = keys().to_string();
    let verify = |s: &str| identity::verify(s, keys.as_bytes(), CLIENT, Some("expected"), false);
    let valid = sign(claims("expected"));
    assert_eq!(verify(&valid).unwrap().subject, "account");
    for (key, value) in [
        ("iss", json!("https://example.test")),
        ("aud", json!(DYNAMIC)),
        ("aud", json!([CLIENT, "other"])),
        ("azp", json!("other")),
        ("sub", json!("")),
        ("exp", json!(0)),
        ("nbf", json!(now().unwrap() + 1000)),
        ("nonce", json!("different")),
        ("nonce", Value::Null),
    ] {
        let mut body = claims("expected");
        body[key] = value;
        assert!(matches!(verify(&sign(body)), Err(Error::Identity)), "{key}");
    }
    let mut body = claims("expected");
    body["aud"] = json!([CLIENT, "other"]);
    body["azp"] = json!(CLIENT);
    assert!(verify(&sign(body)).is_ok());
    let (header, rest) = valid.split_once('.').unwrap();
    let (_, signature) = rest.split_once('.').unwrap();
    let mut body = claims("expected");
    body["sub"] = json!("forged");
    assert!(
        verify(&format!(
            "{header}.{}.{signature}",
            B64.encode(body.to_string())
        ))
        .is_err()
    );
    for header in [
        json!({"alg":"none","kid":"fixture"}),
        json!({"alg":"RS256","kid":"unknown"}),
        json!({"alg":"RS256","kid":"fixture","crit":["unknown"]}),
    ] {
        assert!(verify(&token(header, claims("expected"))).is_err());
    }
    for keys in [json!({"keys":[jwk(),jwk()]}), json!({"keys":[]})] {
        assert!(
            identity::verify(
                &valid,
                keys.to_string().as_bytes(),
                CLIENT,
                Some("expected"),
                false
            )
            .is_err()
        );
    }
}

type Query = HashMap<String, String>;
fn parameters(url: &str) -> Query {
    let url = Url::parse(url).unwrap();
    assert_eq!(
        url.origin().ascii_serialization(),
        "https://auth.openai.com"
    );
    assert_eq!(url.path(), "/api/accounts/authorize");
    let query: Query = url.query_pairs().into_owned().collect();
    assert_eq!(query["ext_agent_host_id"], HOST);
    assert_eq!(query["resource"], RESOURCE);
    assert_eq!(query["code_challenge_method"], "S256");
    assert_ne!(query["nonce"], query["state"]);
    assert!(query["scope"].contains(PLAN));
    query
}

fn redirect(q: &Query, tail: &str) {
    let mut url = Url::parse(&q["redirect_uri"]).unwrap();
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert_eq!(url.path(), "/auth/callback");
    let host = format!("127.0.0.1:{}", url.port().unwrap());
    url.set_query(Some(&format!("state={}&{tail}", q["state"])));
    let mut socket = TcpStream::connect(&host).unwrap();
    write!(
        socket,
        "GET {}?{} HTTP/1.1\r\nHost: {host}\r\n\r\n",
        url.path(),
        url.query().unwrap()
    )
    .unwrap();
}

fn response(status: u16, body: Value) -> Result<Response, Error> {
    Ok(Response {
        status,
        body: body.to_string().into_bytes(),
    })
}

#[derive(Default)]
struct Mock {
    query: RefCell<Query>,
    persisted: Cell<bool>,
    exchange_count: Cell<usize>,
    revocations: Cell<usize>,
}

impl Service for Mock {
    fn request(&self, endpoint: &str, form: &[(&str, &str)]) -> Result<Response, Error> {
        if endpoint == KEYS {
            assert!(form.is_empty());
            return response(200, keys());
        }
        let fields: HashMap<_, _> = form.iter().copied().collect();
        assert_eq!(fields["client_id"], CLIENT);
        assert!(!fields.contains_key("scope"));
        if endpoint == REVOKE {
            assert_eq!(fields["token_type_hint"], "refresh_token");
            assert_eq!(fields["token"], "rotated");
            self.revocations.set(self.revocations.get() + 1);
            if self.revocations.get() == 1 {
                return Err(Error::Unavailable);
            }
            return Ok(Response {
                status: 200,
                body: Vec::new(),
            });
        }
        assert_eq!(endpoint, TOKEN);
        assert_eq!(fields["resource"], RESOURCE);
        let mut reply = json!({"access_token":"access","token_type":"Bearer","expires_in":3600,"refresh_token":"rotated"});
        match fields["grant_type"] {
            "authorization_code" => {
                assert!(
                    self.persisted.get(),
                    "must retain registration before exchanging"
                );
                self.exchange_count.set(self.exchange_count.get() + 1);
                let q = self.query.borrow();
                assert_eq!(fields["redirect_uri"], q["redirect_uri"]);
                assert_eq!(
                    B64.encode(Sha256::digest(fields["code_verifier"])),
                    q["code_challenge"]
                );
                if fields["code"] == "spent" {
                    return response(400, json!({"error":"invalid_grant"}));
                }
                reply["id_token"] = json!(sign(claims(&q["nonce"])));
                reply["scope"] = if fields["code"] == "identity" {
                    json!("openid offline_access")
                } else {
                    json!(q["scope"])
                };
            }
            "refresh_token" => match fields["refresh_token"] {
                "rotated" => reply["scope"] = json!("openid"),
                "unchanged" => {}
                "malformed" => return response(200, json!({"access_token":"access"})),
                "bad-id" => reply["id_token"] = json!("invalid"),
                "upgrade" => reply["scope"] = json!(PLAN),
                "unavailable" => return response(400, json!({"error":"other"})),
                "missing-rotation" => reply["refresh_token"] = Value::Null,
                "revoked" => {
                    return response(400, json!({"error":{"code":"refresh_token_reused"}}));
                }
                "offline" => return Err(Error::Unavailable),
                "wrong-account" => {
                    let mut body = claims("expected");
                    body["sub"] = json!("other");
                    body["nonce"] = Value::Null;
                    reply["id_token"] = json!(sign(body));
                }
                _ => panic!("unexpected refresh fixture"),
            },
            _ => panic!("unexpected grant"),
        }
        response(200, reply)
    }
}

fn connected() -> Registration {
    Registration {
        host_id: HOST.into(),
        client_id: CLIENT.into(),
        subject: "account".into(),
        email: Some("fixture+tag@example.test".into()),
        access_token: "previous-access".into(),
        refresh_token: Some("unchanged".into()),
        id_token: Some("retained-hint".into()),
        nonce: Some("expected".into()),
        expires: 0,
        scopes: vec![PLAN.into()],
    }
}

#[test]
fn spent_code_reuses_persisted_registration_with_fresh_browser_state() {
    let mock = Mock::default();
    let mut states = vec![];
    let reg = mock
        .connect(
            HOST,
            None,
            None,
            |client| {
                assert_eq!(client, CLIENT);
                assert!(!mock.persisted.replace(true));
                Ok(())
            },
            |url| {
                let mut q = parameters(url);
                states.push(q["state"].clone());
                if states.len() == 1 {
                    assert_eq!(q["client_id"], DYNAMIC);
                    assert_eq!(q["agent_name_hint"], "Sakina");
                    redirect(&q, "code=spent&client_id=oaiapp_fixture");
                } else {
                    assert_eq!(q["client_id"], CLIENT);
                    assert!(!q.contains_key("agent_name_hint"));
                    let state = q.insert("state".into(), "unrelated".into()).unwrap();
                    redirect(&q, "code=unrelated");
                    q.insert("state".into(), state);
                    redirect(&q, "code=fresh");
                }
                mock.query.replace(q);
                Ok(())
            },
            || true,
        )
        .unwrap();
    assert_eq!(states.len(), 2);
    assert_ne!(states[0], states[1]);
    assert_eq!(reg.subject, "account");
    assert_eq!(reg.id_token.is_some(), cfg!(target_os = "macos"));
    assert!(reg.can_use_plan());
    assert!(reg.expires > now().unwrap());
    assert_eq!(mock.exchange_count.get(), 2);
    let updated = mock.refresh(&reg).unwrap();
    assert!(!updated.can_use_plan());
    assert_eq!(updated.id_token, reg.id_token);
    mock.revoke(&updated, Duration::ZERO).unwrap();
    assert_eq!(mock.revocations.get(), 2);
    let signed_out = updated.signed_out();
    assert_eq!(signed_out.client_id, CLIENT);
    assert!(!signed_out.is_signed_in());
    assert!(
        signed_out.refresh_token.is_none()
            && signed_out.nonce.is_none()
            && signed_out.id_token.is_none()
    );
}

#[test]
fn only_signed_identity_and_granted_scopes_control_reconnect() {
    let mock = Mock::default();
    mock.persisted.set(true);
    let current = connected();
    let reg = mock
        .connect(
            HOST,
            Some(&current),
            None,
            |_| unreachable!(),
            |url| {
                let q = parameters(url);
                if cfg!(target_os = "macos") {
                    assert_eq!(q["id_token_hint"], "retained-hint");
                    assert_eq!(q["login_hint"], "fixture+tag@example.test");
                } else {
                    assert!(!q.contains_key("id_token_hint"));
                    assert!(!q.contains_key("login_hint"));
                }
                assert!(!q.contains_key("prompt"));
                redirect(&q, "code=identity&scope=chatgpt.tokens.use.direct");
                mock.query.replace(q);
                Ok(())
            },
            || true,
        )
        .unwrap();
    assert!(reg.is_signed_in());
    assert!(!reg.can_use_plan());
    let error = mock
        .connect(
            HOST,
            Some(&reg),
            None,
            |_| unreachable!(),
            |url| {
                let q = parameters(url);
                assert_eq!(q["prompt"], "consent");
                redirect(&q, "error=access_denied&code=unused");
                Ok(())
            },
            || true,
        )
        .err();
    assert_eq!(error, Some(Error::Denied));
    assert_eq!(mock.exchange_count.get(), 1);
}

#[test]
fn invalid_callbacks_cancellation_and_storage_errors_stop_before_exchange() {
    let mock = Mock::default();
    for (tail, error) in [
        ("code=ok", Error::SignIn),
        ("code=ok&client_id=dynamic_agent_client", Error::SignIn),
        ("code=ok&client_id=id&client_id=id", Error::SignIn),
        ("code=a&code=b&client_id=id", Error::SignIn),
        ("code=ok&client_id=id", Error::Storage),
    ] {
        let result = mock.connect(
            HOST,
            None,
            None,
            |_| Err(Error::Storage),
            |url| {
                redirect(&parameters(url), tail);
                Ok(())
            },
            || true,
        );
        assert_eq!(result.err(), Some(error));
    }
    let result = mock.connect(
        HOST,
        None,
        Some(CLIENT),
        |_| unreachable!(),
        |url| {
            let q = parameters(url);
            assert_eq!(q["client_id"], CLIENT);
            redirect(&q, "code=ok&client_id=different");
            Ok(())
        },
        || true,
    );
    assert_eq!(result.err(), Some(Error::WrongAccount));
    let cancelled = mock.connect(
        HOST,
        None,
        None,
        |_| unreachable!(),
        |_| unreachable!(),
        || false,
    );
    assert_eq!(cancelled.err(), Some(Error::Cancelled));
    let failed = mock.connect(
        HOST,
        None,
        None,
        |_| unreachable!(),
        |_| Err(Error::Browser),
        || true,
    );
    assert_eq!(failed.err(), Some(Error::Browser));
    assert_eq!(mock.exchange_count.get(), 0);
}

#[test]
fn refresh_preserves_previous_grant_only_when_scope_omitted() {
    let mock = Mock::default();
    let mut account = connected();
    let updated = mock.refresh(&account).unwrap();
    assert!(updated.can_use_plan());
    assert_ne!(account.access_token, updated.access_token);
    assert_ne!(account.refresh_token, updated.refresh_token);
    for (value, error) in [
        ("offline", Error::Unavailable),
        ("revoked", Error::Reconnect),
        ("wrong-account", Error::Reconnect),
        ("malformed", Error::Reconnect),
        ("bad-id", Error::Reconnect),
        ("missing-rotation", Error::Reconnect),
        ("unavailable", Error::SignIn),
    ] {
        account.refresh_token = Some(value.into());
        assert_eq!(mock.refresh(&account).err(), Some(error));
    }
}

#[test]
fn refresh_cannot_grant_previously_declined_plan_access() {
    let mock = Mock::default();
    let mut previous = connected();
    previous.scopes = vec!["openid".into()];
    previous.refresh_token = Some("upgrade".into());
    assert_eq!(mock.refresh(&previous).err(), Some(Error::Reconnect));
}

#[test]
fn reconnect_checks_the_signed_subject_even_with_a_matching_issued_client() {
    let mock = Mock::default();
    mock.persisted.set(true);
    let mut previous = connected();
    previous.subject = "different-account".into();
    let result = mock.connect(
        HOST,
        Some(&previous),
        None,
        |_| unreachable!(),
        |url| {
            let q = parameters(url);
            redirect(&q, "code=ok");
            mock.query.replace(q);
            Ok(())
        },
        || true,
    );
    assert_eq!(result.err(), Some(Error::WrongAccount));
}

#[test]
fn malformed_credentials_and_provider_messages_never_reach_the_caller() {
    for (key, value) in [
        ("access_token", json!("sk-unique-marker")),
        ("access_token", json!("unique-marker\r\n")),
        ("token_type", json!("Basic")),
        ("expires_in", json!(-1)),
        ("refresh_token", Value::Null),
    ] {
        let mut body = json!({"access_token":"unique-marker","token_type":"Bearer",
            "expires_in":3600,"scope":"openid offline_access","refresh_token":"refresh-marker"});
        body[key] = value;
        let error = response(200, body).unwrap().tokens().err().unwrap();
        assert_eq!(error, Error::SignIn);
        assert!(!format!("{error} {error:?}").contains("marker"));
    }
    let error = response(400, json!({"error":"unique-marker"}))
        .unwrap()
        .tokens()
        .err()
        .unwrap();
    assert!(!format!("{error} {error:?}").contains("marker"));
}
