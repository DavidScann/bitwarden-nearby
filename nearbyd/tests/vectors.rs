//! The same values are asserted in android's ProtocolTest.kt.
use nearbyd::protocol as p;
use sha2::{Digest, Sha256};

#[test]
fn messages_match_the_phone() {
    let (a, b, c, d) = ([1u8; 65], [2u8; 32], [3u8; 65], [4u8; 65]);
    let all = [
        p::auth_message(&a, &b, &[3; 32]),
        p::ready_message(&a, &b, &[3; 32]),
        p::pair_message(&a, &b, &c, &d, "Phone é"),
        p::paired_message(&a, &b, &c, &d),
        p::request_message(&[1; 64], &b, "pc", "me", 30_000),
        p::approve_message(&a, &b, "pc", "me"),
        p::deny_message(&a, &b),
    ]
    .concat();
    assert_eq!(
        p::hex(&Sha256::digest(&all)),
        "5120e40d4dffba449ee6bb2d8af91d0ce4ca7455eeb19e852a1a1da8212121d6"
    );
}
