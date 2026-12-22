//! In-process simulation only. There is no transport or Bitwarden client here.
use std::time::{Duration, Instant};

use p256::ecdsa::{
    Signature, SigningKey, VerifyingKey,
    signature::{Signer, Verifier},
};
use rand_core::{OsRng, RngCore};

pub const LIFETIME: Duration = Duration::from_secs(30);
pub const ACTION: &str = "Unlock demo vault on demo-laptop";

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Challenge([u8; 32]);

impl Challenge {
    fn message(self, decision: Decision) -> Vec<u8> {
        // Fixed context and field sizes. Only one fictional account and host exist.
        let mut bytes = b"bitwarden-nearby/simulation/v1\0".to_vec();
        bytes.extend_from_slice(ACTION.as_bytes());
        bytes.extend_from_slice(&self.0);
        bytes.push(match decision {
            Decision::Approved => 1,
            Decision::Denied => 0,
        });
        bytes
    }
}

#[derive(Clone, Copy)]
pub enum Decision {
    Approved,
    Denied,
}

pub struct Reply {
    challenge: Challenge,
    decision: Decision,
    signature: Signature,
}

pub struct SimulatedPhone(SigningKey);

impl SimulatedPhone {
    pub fn new() -> Self {
        Self(SigningKey::random(&mut OsRng))
    }

    pub fn public_key(&self) -> VerifyingKey {
        *self.0.verifying_key()
    }

    // The caller simulates the user's choice. This key has no biometric protection.
    pub fn answer(&self, challenge: Challenge, decision: Decision) -> Reply {
        Reply {
            challenge,
            decision,
            signature: self.0.sign(&challenge.message(decision)),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    PhoneAbsent,
    Busy,
    NoRequest,
    Expired,
    WrongRequest,
    InvalidSignature,
    Denied,
}

enum State {
    Locked,
    Pending(Challenge, Instant),
    Unlocked,
}

pub struct DummyVault {
    trusted_phone: VerifyingKey,
    state: State,
}

impl DummyVault {
    pub fn locked(trusted_phone: VerifyingKey) -> Self {
        Self {
            trusted_phone,
            state: State::Locked,
        }
    }

    pub fn is_unlocked(&self) -> bool {
        matches!(self.state, State::Unlocked)
    }

    pub fn lock(&mut self) {
        self.state = State::Locked;
    }

    pub fn request(&mut self, phone_seen: bool, now: Instant) -> Result<Challenge, Rejection> {
        if matches!(self.state, State::Pending(_, deadline) if now >= deadline) {
            self.lock();
        }
        if !matches!(self.state, State::Locked) {
            return Err(Rejection::Busy);
        }
        if !phone_seen {
            return Err(Rejection::PhoneAbsent);
        }
        let mut nonce = [0; 32];
        OsRng.fill_bytes(&mut nonce);
        let challenge = Challenge(nonce);
        self.state = State::Pending(challenge, now + LIFETIME);
        Ok(challenge)
    }

    // Time comes from the simulated desktop, never from the phone.
    pub fn receive(&mut self, reply: &Reply, received: Instant) -> Result<(), Rejection> {
        let State::Pending(expected, deadline) = self.state else {
            return Err(Rejection::NoRequest);
        };
        if received >= deadline {
            self.lock();
            return Err(Rejection::Expired);
        }
        if reply.challenge != expected {
            return Err(Rejection::WrongRequest);
        }

        // A matching response consumes the request, including denial or bad signature.
        self.lock();
        self.trusted_phone
            .verify(&expected.message(reply.decision), &reply.signature)
            .map_err(|_| Rejection::InvalidSignature)?;
        match reply.decision {
            Decision::Denied => Err(Rejection::Denied),
            Decision::Approved => {
                self.state = State::Unlocked;
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests;
