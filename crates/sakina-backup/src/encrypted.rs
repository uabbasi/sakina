//! Local file v1: magic, 16-byte salt, 12-byte nonce, ciphertext and GCM tag.
//! The fixed header is authenticated. No work factor comes from an input file.
use ring::{
    aead, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};

const MAGIC: &[u8] = b"SAKINA\x01";
const HEADER: usize = MAGIC.len() + 16 + 12;
const LIMIT: usize = 64 * 1024 * 1024;
const INVALID: &str = "Couldn’t unlock this backup. Check the password or try another copy.";

fn key(password: &str, header: &[u8]) -> Result<(aead::LessSafeKey, aead::Nonce), String> {
    let mut material = [0; 32];
    let (salt, nonce) = header[MAGIC.len()..].split_at(16);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        600_000.try_into().unwrap(),
        salt,
        password.as_bytes(),
        &mut material,
    );
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &material).map_err(|_| INVALID)?;
    Ok((
        aead::LessSafeKey::new(key),
        aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| INVALID)?,
    ))
}

pub fn seal(password: &str, mut bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if password.trim().chars().count() < 12 {
        return Err("Use at least 12 characters for your backup password.".into());
    }
    if bytes.len() > LIMIT - HEADER - aead::AES_256_GCM.tag_len() {
        return Err("Too large for a 64 MiB backup. No file was created.".into());
    }
    let mut header = [0; HEADER];
    header[..MAGIC.len()].copy_from_slice(MAGIC);
    SystemRandom::new()
        .fill(&mut header[MAGIC.len()..])
        .map_err(|_| "Couldn’t create a secure backup.")?;
    let (key, nonce) = key(password, &header)?;
    key.seal_in_place_append_tag(nonce, aead::Aad::from(header), &mut bytes)
        .map_err(|_| "Couldn’t encrypt the backup.")?;
    bytes.splice(..0, header);
    Ok(bytes)
}

pub fn open(password: &str, mut bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if bytes.len() > LIMIT || bytes.len() < HEADER + 16 || !bytes.starts_with(MAGIC) {
        return Err("Choose an encrypted Sakina backup.".into());
    }
    let (header, body) = bytes.split_at_mut(HEADER);
    let (key, nonce) = key(password, header)?;
    let plain = key
        .open_in_place(nonce, aead::Aad::from(&*header), body)
        .map_err(|_| INVALID)?;
    Ok(plain.to_vec())
}

#[test]
fn private_files_authenticate_before_preview() {
    let pw = "a different secret each time";
    let plain = b"Private note text";
    let mut bytes = seal(pw, plain.to_vec()).unwrap();
    assert_ne!(bytes, seal(pw, plain.to_vec()).unwrap());
    assert!(!bytes.windows(plain.len()).any(|w| w == plain));
    assert_eq!(open(pw, bytes.clone()).unwrap(), plain);
    assert!(open("wrong", bytes.clone()).is_err());
    bytes[HEADER] ^= 1;
    assert!(open(pw, bytes).is_err());
    assert!(open(pw, vec![]).is_err());
}
