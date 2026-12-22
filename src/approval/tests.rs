use super::{
    Decision::{Approved, Denied as Deny},
    Rejection::*,
    *,
};

fn setup() -> (SimulatedPhone, DummyVault, Instant) {
    let phone = SimulatedPhone::new();
    let vault = DummyVault::locked(phone.public_key());
    (phone, vault, Instant::now())
}

#[test]
fn discovery_alone_cannot_unlock_or_replace_a_pending_request() {
    let (_, mut vault, now) = setup();
    assert!(matches!(vault.request(false, now), Err(PhoneAbsent)));
    vault.request(true, now).unwrap();
    assert!(matches!(vault.request(true, now), Err(Busy)));
    assert!(!vault.is_unlocked());
}

#[test]
fn approval_works_once_and_cannot_reopen_a_relocked_vault() {
    let (phone, mut vault, now) = setup();
    let request = vault.request(true, now).unwrap();
    let reply = phone.answer(request, Approved);
    let just_in_time = now + LIFETIME - Duration::from_millis(1);
    assert_eq!(vault.receive(&reply, just_in_time), Ok(()));
    assert!(vault.is_unlocked());
    assert_eq!(vault.receive(&reply, just_in_time), Err(NoRequest));
    vault.lock();
    assert_eq!(vault.receive(&reply, just_in_time), Err(NoRequest));
    assert!(!vault.is_unlocked());
}

#[test]
fn denial_is_final_even_if_approval_follows() {
    let (phone, mut vault, now) = setup();
    let request = vault.request(true, now).unwrap();
    assert_eq!(
        vault.receive(&phone.answer(request, Deny), now),
        Err(Denied)
    );
    assert_eq!(
        vault.receive(&phone.answer(request, Approved), now),
        Err(NoRequest)
    );
    assert!(!vault.is_unlocked());
}

#[test]
fn expiry_is_inclusive_and_consumes_the_request() {
    for delay in [LIFETIME, LIFETIME + Duration::from_secs(1)] {
        let (phone, mut vault, now) = setup();
        let reply = phone.answer(vault.request(true, now).unwrap(), Approved);
        assert_eq!(vault.receive(&reply, now + delay), Err(Expired));
        assert_eq!(vault.receive(&reply, now + delay), Err(NoRequest));
        assert!(!vault.is_unlocked());
    }
}

#[test]
fn cancelled_reply_cannot_satisfy_or_disrupt_a_new_request() {
    let (phone, mut vault, now) = setup();
    let stale = phone.answer(vault.request(true, now).unwrap(), Approved);
    vault.lock();
    let current = phone.answer(vault.request(true, now).unwrap(), Approved);
    assert_eq!(vault.receive(&stale, now), Err(WrongRequest));
    assert!(!vault.is_unlocked());
    assert_eq!(vault.receive(&current, now), Ok(()));
}

#[test]
fn unanswered_request_can_be_replaced_after_expiry() {
    let (phone, mut vault, now) = setup();
    vault.request(true, now).unwrap();
    let next = vault.request(true, now + LIFETIME).unwrap();
    assert_eq!(
        vault.receive(&phone.answer(next, Approved), now + LIFETIME),
        Ok(())
    );
}

#[test]
fn another_phone_cannot_approve() {
    let (_, mut vault, now) = setup();
    let request = vault.request(true, now).unwrap();
    let forged = SimulatedPhone::new().answer(request, Approved);
    assert_eq!(vault.receive(&forged, now), Err(InvalidSignature));
    assert!(!vault.is_unlocked());
}

#[test]
fn changing_denial_to_approval_invalidates_signature() {
    let (phone, mut vault, now) = setup();
    let request = vault.request(true, now).unwrap();
    let mut reply = phone.answer(request, Deny);
    reply.decision = Approved;
    assert_eq!(vault.receive(&reply, now), Err(InvalidSignature));
    assert!(!vault.is_unlocked());
}

#[test]
fn copying_a_fresh_nonce_onto_an_old_signature_fails() {
    let (phone, mut vault, now) = setup();
    let mut old = phone.answer(vault.request(true, now).unwrap(), Approved);
    vault.lock();
    old.challenge = vault.request(true, now).unwrap();
    assert_eq!(vault.receive(&old, now), Err(InvalidSignature));
    assert!(!vault.is_unlocked());
}
