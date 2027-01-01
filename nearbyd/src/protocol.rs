//! Wire messages and the byte strings that get signed. See docs/phone.md.
use hmac::{Hmac, Mac};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey, signature::Signer, signature::Verifier};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub const ACTION: &str = "Unlock Bitwarden";

/// Unambiguous encoding: every field is length prefixed and the first is a
/// purpose tag, so a signature made for one message never fits another.
pub fn transcript(tag: &str, fields: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for field in std::iter::once(tag.as_bytes()).chain(fields.iter().copied()) {
        out.extend_from_slice(&(field.len() as u32).to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum ToPhone {
    Hello {
        v: u32,
        server: String,
        nonce: String,
    },
    Ready {
        sig: String,
    },
    Paired {
        sig: String,
        mac: String,
    },
    Request {
        id: String,
        host: String,
        user: String,
        action: String,
        ttl_ms: u64,
        sig: String,
    },
    Closed {
        id: String,
        reason: String,
    },
    Ping,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum FromPhone {
    Auth {
        link: String,
        nonce: String,
        sig: String,
    },
    Pair {
        name: String,
        link: String,
        approve: String,
        link_sig: String,
        approve_sig: String,
        mac: String,
    },
    Seen {
        id: String,
    },
    Decision {
        id: String,
        approve: bool,
        sig: String,
    },
    Pong,
}

pub fn random32() -> [u8; 32] {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

pub fn public_bytes(key: &VerifyingKey) -> Vec<u8> {
    key.to_encoded_point(false).as_bytes().to_vec()
}

pub fn sign(key: &SigningKey, message: &[u8]) -> String {
    let signature: Signature = key.sign(message);
    hex(signature.to_der().as_bytes())
}

/// `key` is an uncompressed P-256 point, `signature` a DER ECDSA signature.
pub fn verify(key: &[u8], message: &[u8], signature: &str) -> bool {
    let Ok(key) = VerifyingKey::from_sec1_bytes(key) else {
        return false;
    };
    let Some(der) = unhex(signature) else {
        return false;
    };
    Signature::from_der(&der).is_ok_and(|s| key.verify(message, &s).is_ok())
}

pub fn mac(secret: &[u8], message: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC takes any key length");
    mac.update(message);
    mac
}

pub fn auth_message(server: &[u8], server_nonce: &[u8], phone_nonce: &[u8]) -> Vec<u8> {
    transcript("bwn/1/phone-auth", &[server, server_nonce, phone_nonce])
}

pub fn ready_message(link: &[u8], server_nonce: &[u8], phone_nonce: &[u8]) -> Vec<u8> {
    transcript("bwn/1/server-auth", &[link, server_nonce, phone_nonce])
}

pub fn pair_message(
    server: &[u8],
    nonce: &[u8],
    link: &[u8],
    approve: &[u8],
    name: &str,
) -> Vec<u8> {
    transcript(
        "bwn/1/pair",
        &[server, nonce, link, approve, name.as_bytes()],
    )
}

pub fn paired_message(server: &[u8], nonce: &[u8], link: &[u8], approve: &[u8]) -> Vec<u8> {
    transcript("bwn/1/paired", &[server, nonce, link, approve])
}

/// Bound to one connection through both nonces, so it cannot be replayed later.
pub fn request_message(session: &[u8], id: &[u8], host: &str, user: &str, ttl_ms: u64) -> Vec<u8> {
    transcript(
        "bwn/1/request",
        &[
            session,
            id,
            host.as_bytes(),
            user.as_bytes(),
            ACTION.as_bytes(),
            &ttl_ms.to_be_bytes(),
        ],
    )
}

pub fn approve_message(server: &[u8], id: &[u8], host: &str, user: &str) -> Vec<u8> {
    transcript(
        "bwn/1/approve",
        &[
            server,
            id,
            host.as_bytes(),
            user.as_bytes(),
            ACTION.as_bytes(),
        ],
    )
}

pub fn deny_message(server: &[u8], id: &[u8]) -> Vec<u8> {
    transcript("bwn/1/deny", &[server, id])
}
