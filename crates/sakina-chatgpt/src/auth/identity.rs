//! Verify the OpenID token against OpenAI's own JWKS and the issued client
//! registration. No token field may select a key server or signature scheme.

use super::{Error, now};
use aws_lc_rs::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;

const ISSUER: &str = "https://auth.openai.com";

#[derive(Deserialize)]
struct Header {
    alg: String,
    kid: String,
    crit: Option<Vec<String>>,
    b64: Option<bool>,
}

#[derive(Deserialize)]
struct Keys {
    keys: Vec<Key>,
}

#[derive(Deserialize)]
struct Key {
    kid: Option<String>,
    kty: String,
    alg: Option<String>,
    #[serde(rename = "use")]
    usage: Option<String>,
    key_ops: Option<Vec<String>>,
    n: Option<String>,
    e: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    sub: String,
    aud: Audience,
    azp: Option<String>,
    exp: i64,
    nbf: Option<i64>,
    nonce: Option<String>,
    email: Option<String>,
}

pub(super) struct Identity {
    pub subject: String,
    pub email: Option<String>,
}

fn decode(segment: &str) -> Result<Vec<u8>, Error> {
    URL_SAFE_NO_PAD.decode(segment).map_err(|_| Error::Identity)
}

pub(super) fn verify(
    token: &str,
    keys: &[u8],
    client_id: &str,
    nonce: Option<&str>,
    refreshing: bool,
) -> Result<Identity, Error> {
    if token.len() > 64 * 1024 {
        return Err(Error::Identity);
    }
    let (signed, signature) = token.rsplit_once('.').ok_or(Error::Identity)?;
    let (header, body) = signed.split_once('.').ok_or(Error::Identity)?;
    let header: Header = serde_json::from_slice(&decode(header)?).map_err(|_| Error::Identity)?;
    if header.alg != "RS256"
        || header.kid.is_empty()
        || header.crit.is_some()
        || header.b64 == Some(false)
    {
        return Err(Error::Identity);
    }
    let set: Keys = serde_json::from_slice(keys).map_err(|_| Error::Identity)?;
    let mut matching = set
        .keys
        .into_iter()
        .filter(|k| k.kid.as_ref() == Some(&header.kid));
    let key = matching.next().ok_or(Error::Identity)?;
    if matching.next().is_some()
        || key.kty != "RSA"
        || key.usage.as_deref().is_some_and(|s| s != "sig")
        || key.alg.as_deref().is_some_and(|s| s != "RS256")
        || key
            .key_ops
            .is_some_and(|ops| !ops.iter().any(|op| op == "verify"))
    {
        return Err(Error::Identity);
    }
    let n = decode(key.n.as_deref().ok_or(Error::Identity)?)?;
    let e = decode(key.e.as_deref().ok_or(Error::Identity)?)?;
    if !(256..=1024).contains(&n.len()) || !(1..=8).contains(&e.len()) {
        return Err(Error::Identity);
    }
    RsaPublicKeyComponents { n, e }
        .verify(
            &RSA_PKCS1_2048_8192_SHA256,
            signed.as_bytes(),
            &decode(signature)?,
        )
        .map_err(|_| Error::Identity)?;

    let claims: Claims = serde_json::from_slice(&decode(body)?).map_err(|_| Error::Identity)?;
    let audience = match &claims.aud {
        Audience::One(id) => std::slice::from_ref(id),
        Audience::Many(ids) => ids,
    };
    let time = now()?;
    if claims.iss != ISSUER
        || claims.sub.trim().is_empty()
        || claims.sub.len() > 512
        || claims.sub.chars().any(char::is_control)
        || !audience.iter().any(|s| s == client_id)
        || claims
            .azp
            .as_deref()
            .map_or(audience.len() != 1, |s| s != client_id)
        || claims.exp <= time
        || claims.nbf.is_some_and(|nbf| nbf > time)
        || match claims.nonce.as_deref() {
            Some(n) => Some(n) != nonce,
            None => !refreshing,
        }
    {
        return Err(Error::Identity);
    }
    let email = claims
        .email
        .filter(|s| !s.trim().is_empty() && s.len() <= 320 && !s.chars().any(char::is_control));
    Ok(Identity {
        subject: claims.sub,
        email,
    })
}
