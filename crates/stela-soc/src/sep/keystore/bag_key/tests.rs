use super::super::keybag::tests::{ROOT, SECRET, SESSION_BAG, Sep, blob, handle_body};
use super::super::system_key::PERFORM_OPERATION;
use super::*;
use crate::sep::transaction::Refusal;
use alloc::{boxed::Box, vec};
use ml_kem::EncapsulationKey1024;
use p256::ecdsa::{Signature, VerifyingKey, signature::hazmat::PrehashVerifier};
use sha2::Digest;

/// Change lock state's operations (`super::keybag`).
const UNLOCK: u32 = 0;
const LOCK: u32 = 1;
const CLASS: u32 = 10;
/// The ACM context each request names; it must not reach a log or matter.
const CONTEXT: &[u8] = b"DO-NOT-LOG-acm-!";

/// A DER dictionary in the order `CFPropertyListCreateDERData` gives it.
fn access(entries: &[(&[u8], Vec<u8>)]) -> Vec<u8> {
    let mut list = Vec::new();
    for (name, value) in entries {
        let mut pair = tagged(12, name);
        pair.extend_from_slice(value);
        list.extend(tagged(0x30, &pair));
    }
    dictionary(&[(b"acl", tagged(0x31, &list))])
}

fn boolean(value: u8) -> Vec<u8> {
    tagged(1, &[value])
}

/// The two access lists the laptop's log shows by length: 60 bytes with a
/// P-256 key and 20 with a symmetric one.
fn token_access() -> Vec<u8> {
    let names: [&[u8]; 5] = [b"oa", b"ock", b"odel", b"okd", b"osgn"];
    access(&names.map(|name| (name, boolean(1))))
}

fn item_access() -> Vec<u8> {
    access(&[(b"dacl", boolean(1))])
}

fn creation(kind: u32, class: u32, external: &[u8]) -> Vec<u8> {
    let mut fields: Vec<(&[u8], Vec<u8>)> = vec![(b"acmh", tagged(4, CONTEXT))];
    if kind == P256 {
        fields.push((b"ag", tagged(0x30, &[])));
    }
    fields.extend([
        (&b"bc"[..], number(class as u8)),
        (b"ed", external.to_vec()),
        (b"kt", number(kind as u8)),
        (b"o", tagged(12, b"oc")),
    ]);
    dictionary(&fields)
}

/// A use of `key` with its `d` element or `pub` point.
fn operation(name: &[u8], key: &[u8], data: Option<Vec<u8>>, public: Option<&[u8]>) -> Vec<u8> {
    let mut fields: Vec<(&[u8], Vec<u8>)> = vec![
        (b"acmh", tagged(4, CONTEXT)),
        (b"ag", tagged(0x30, &tagged(12, b"com.example.group"))),
    ];
    if let Some(data) = data {
        fields.push((b"d", data));
    }
    fields.push((b"o", tagged(12, name)));
    if let Some(public) = public {
        fields.push((b"pub", tagged(4, public)));
    }
    fields.push((b"rk", key.to_vec()));
    dictionary(&fields)
}

fn status(result: Result<Vec<u8>, Refusal>) -> u8 {
    let answer = result.unwrap_err().answer.unwrap();
    assert!(answer.output.is_empty());
    answer.frame.parameter
}

fn value(encoded: &[u8]) -> Vec<u8> {
    let mut cursor = Cursor(encoded);
    let value = cursor.take(4).unwrap().value.to_vec();
    cursor.end().unwrap();
    value
}

impl Sep {
    /// Send command 0x22 as `_aks_operation` does; the reply's blob.
    fn operate(&mut self, handle: i32, dictionary: &[u8]) -> Result<Vec<u8>, Refusal> {
        let mut body = handle_body(handle);
        body.extend_from_slice(&TRANSPORT_OPERATION.to_le_bytes());
        blob(&mut body, dictionary);
        let fields = self.ask(2, PERFORM_OPERATION, 0, &body)?;
        let length = u32::from_le_bytes(fields[..4].try_into().unwrap()) as usize;
        assert_eq!(fields.len(), 4 + length.next_multiple_of(4));
        Ok(fields[4..4 + length].to_vec())
    }

    fn key(&mut self, kind: u32, class: u32) -> Vec<u8> {
        let external = if kind == P256 {
            token_access()
        } else {
            item_access()
        };
        self.operate(SESSION_BAG, &creation(kind, class, &external))
            .unwrap()
    }

    /// A signature of `digest` that verifies under `key`'s public point.
    fn signs(&mut self, key: &[u8], digest: &[u8]) {
        let reply = self
            .operate(
                SESSION_BAG,
                &operation(b"osgn", key, Some(tagged(4, digest)), None),
            )
            .unwrap();
        VerifyingKey::from(public(key))
            .verify_prehash(digest, &Signature::from_der(&value(&reply)).unwrap())
            .unwrap();
    }

    /// Bind a bag with [`SECRET`] to the session and unlock it; its blob.
    fn login(&mut self) -> Vec<u8> {
        let handle = self.create(2, SECRET);
        let saved = self.save(2, handle);
        self.bind(handle).unwrap();
        self.lock_state(UNLOCK, SECRET).unwrap();
        saved
    }
}

/// The public key in a blob as AppleKeyStore.framework imports it: the point
/// with this x whose y is the smaller.
fn public(key: &[u8]) -> PublicKey {
    use p256::elliptic_curve::point::DecompactPoint;
    let (descriptor, _) = Descriptor::parse(key).unwrap();
    let x = p256::FieldBytes::clone_from_slice(descriptor.public);
    let point = p256::AffinePoint::decompact(&x).unwrap();
    PublicKey::from_affine(point).unwrap()
}

#[test]
fn the_logged_creations_return_keys_that_keep_the_clients_external_data() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    sep.notes();
    // The lengths in the laptop's log: ed:17/60 and ed:17/20.
    for (kind, external, length) in [(P256, token_access(), 60), (SYMMETRIC, item_access(), 20)] {
        assert_eq!(external.len(), 2 + length);
        let key = sep
            .operate(SESSION_BAG, &creation(kind, CLASS, &external))
            .unwrap();
        let entries: Vec<_> = pairs(&key).unwrap().map(Option::unwrap).collect();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, b"ed");
        assert_eq!(entries[0].1.encoded, external);
        assert_eq!(entries[1].0, b"rk");
        let names: Vec<_> = pairs(entries[1].1.encoded)
            .unwrap()
            .map(|field| field.unwrap().0.to_vec())
            .collect();
        assert_eq!(names.contains(&b"pub".to_vec()), kind == P256);
        assert!(names.contains(&b"kv".to_vec()));
        // A second key is another key.
        assert_ne!(key, sep.key(kind, CLASS));
    }
    assert_eq!(sep.notes(), [CREATED]);
}

/// The SHA-256 of what the first build with each key type wrote, on fixed
/// roots and entropy. Stored keys and texts depend on every byte: never change
/// these values.
#[test]
fn stored_keys_and_texts_keep_their_first_builds_bytes() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let digest = |bytes: &[u8]| hex::encode(sha2::Sha256::digest(bytes));
    let key = sep.key(P256, CLASS);
    assert_eq!(
        digest(&key),
        "00177c129c49d009fa984c9afbad86d2814f6c6e4c4d19efc6246f1c4afd56b5"
    );
    let key = sep.key(SYMMETRIC, CLASS);
    assert_eq!(
        digest(&key),
        "0ae2bc3136da0cf0d9a78de34607fe24469155000c3abf391421138ff78385a7"
    );
    let request = operation(b"oe", &key, Some(tagged(4, b"item key")), None);
    let sealed = sep.operate(SESSION_BAG, &request).unwrap();
    assert_eq!(
        digest(&sealed),
        "2f9105e5d708da0cb4e250723261d184d452a5e7e63659c33a71facc6eb41c91"
    );
    let key = sep.key(KYBER_1024, 8);
    assert_eq!(
        digest(&key),
        "dc5d0fc84793328e1baa706b9969f4eb2a6146ac89c7f75419e7dd46848248f9"
    );
}

#[test]
fn a_signature_verifies_for_every_digest_length_and_no_other_length_signs() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let key = sep.key(P256, CLASS);
    for length in 0..=65 {
        let digest = vec![0xa5; length];
        if DIGEST_BYTES.contains(&length) {
            sep.signs(&key, &digest);
        } else {
            let request = operation(b"osgn", &key, Some(tagged(4, &digest)), None);
            assert_eq!(status(sep.operate(SESSION_BAG, &request)), NOT_FOUND);
        }
    }
}

#[test]
fn key_agreement_gives_the_secret_the_peer_computes() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let key = sep.key(P256, CLASS);
    let peer = SecretKey::from_slice(&[0x17; 32]).unwrap();
    let point = peer.public_key().to_encoded_point(false);
    let agree = |sep: &mut Sep, point: &[u8]| {
        sep.operate(SESSION_BAG, &operation(b"ock", &key, None, Some(point)))
    };
    let ours = value(&agree(&mut sep, point.as_bytes()).unwrap());
    let theirs = (ProjectivePoint::from(*public(&key).as_affine()) * *peer.to_nonzero_scalar())
        .to_affine()
        .x();
    assert_eq!(ours[..], theirs[..]);
    // Off the curve, infinity, compact and compressed forms.
    let mut off = point.as_bytes().to_vec();
    off[64] ^= 1;
    let compressed = peer.public_key().to_encoded_point(true);
    for bad in [
        &off[..],
        &[0],
        &[0; 65],
        &point.as_bytes()[1..33],
        compressed.as_bytes(),
        &[],
    ] {
        assert_eq!(status(agree(&mut sep, bad)), NOT_FOUND);
    }
}

/// Apple's own Kyber-1024 encapsulated to this public key: 26B123
/// libcorecrypto's `ccmlkem_kem_encapsulate` with `cckyber1024_params`, run in
/// an emulator with the message as its random bytes. Round-3 Kyber fails this.
#[test]
fn a_kyber_1024_key_opens_what_apples_corecrypto_encapsulated() {
    let digest = |bytes: &[u8]| hex::encode(sha2::Sha256::digest(bytes));
    let secret = ml_kem::DecapsulationKey1024::from_seed([0x33; KYBER_SEED_BYTES].into());
    let public = secret.encapsulation_key();
    assert_eq!(
        digest(&public.to_bytes()),
        "1243015c5fe87c54699b81bd6ed3f40c5081fbb86a7e6ac87f9b7259e8694e37"
    );
    let message: [u8; 32] = core::array::from_fn(|at| 0x40 + at as u8);
    let (text, _) = public.encapsulate_deterministic(&message.into());
    assert_eq!(
        digest(&text),
        "fe4dd0f2b104b7e2e18763fcfac8c99a7d34cb56af7b511190aa25d729d422ee"
    );
    assert_eq!(
        hex::encode(&*decapsulate(&secret, &text).unwrap().bytes),
        "8fa04330c3a41a899eb0c32599a834135333d1c607873f62a8cc2055455d7c3a"
    );
}

/// The creation identityservices' key asks for, by the laptop's log: type 10,
/// class 8 and an `ed` of 20 bytes.
#[test]
fn a_kyber_1024_key_decapsulates_to_the_bare_secret_its_peer_has() {
    let mut sep = Sep::new(ROOT);
    let saved = sep.login();
    let key = sep.key(KYBER_1024, 8);
    assert_ne!(key, sep.key(KYBER_1024, 8));
    let public = Descriptor::parse(&key).unwrap().0.public.to_vec();
    let peer = EncapsulationKey1024::new(public.as_slice().try_into().unwrap()).unwrap();
    let (text, shared) = peer.encapsulate_deterministic(&[7; 32].into());
    let open = |sep: &mut Sep, key: &[u8], text: &[u8]| {
        let request = operation(b"okd", key, Some(tagged(4, text)), None);
        sep.operate(SESSION_BAG, &request)
    };
    // No OCTET STRING around it: the client opens none.
    assert_eq!(open(&mut sep, &key, &text).unwrap(), shared.to_vec());
    // Another text of the right length is another secret and no error.
    let mut altered = text.to_vec();
    altered[0] ^= 1;
    let other = open(&mut sep, &key, &altered).unwrap();
    assert_eq!(other.len(), 32);
    assert_ne!(other, shared.to_vec());
    let longer = [&text[..], &[0]].concat();
    for bad in [&[][..], &text[..1088], &text[..1567], &longer] {
        assert_eq!(status(open(&mut sep, &key, bad)), NOT_FOUND);
    }
    // A blob whose public key or type (its `kt` element) was altered.
    let end = key.windows(8).position(|at| at == &public[..8]).unwrap();
    let kind = key.windows(4).position(|at| at == b"kt\x02\x01").unwrap() + 4;
    assert_eq!(key[kind], KYBER_1024 as u8);
    for (at, to) in [(end, key[end] ^ 1), (kind, P256 as u8), (kind, 0)] {
        let mut foreign = key.clone();
        foreign[at] = to;
        assert_eq!(status(open(&mut sep, &foreign, &text)), FAILURE);
    }
    // The next boot, before and after the login, and a new passcode.
    let guarded = sep.key(KYBER_1024, 9);
    let mut sep = Sep::new(ROOT);
    let handle = sep.load(&saved).unwrap();
    sep.bind(handle).unwrap();
    assert_eq!(open(&mut sep, &key, &text).unwrap(), shared.to_vec());
    assert_eq!(status(open(&mut sep, &guarded, &text)), NOT_PERMITTED);
    sep.lock_state(UNLOCK, SECRET).unwrap();
    open(&mut sep, &guarded, &text).unwrap();
    sep.change(SESSION_BAG, SECRET, b"battery staple").unwrap();
    assert_eq!(open(&mut sep, &key, &text).unwrap(), shared.to_vec());
}

#[test]
fn a_symmetric_key_returns_exactly_what_it_encrypted() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let (key, other) = (sep.key(SYMMETRIC, CLASS), sep.key(SYMMETRIC, CLASS));
    let encrypt = |sep: &mut Sep, text: &[u8]| {
        sep.operate(
            SESSION_BAG,
            &operation(b"oe", &key, Some(tagged(4, text)), None),
        )
    };
    let decrypt = |sep: &mut Sep, key: &[u8], sealed: &[u8]| {
        // Decrypt sends encrypt's reply back verbatim as `d`.
        sep.operate(
            SESSION_BAG,
            &operation(b"od", key, Some(sealed.to_vec()), None),
        )
    };
    for length in [0, 1, 32, 200, 5000, MAX_TEXT] {
        let text = vec![0x5c; length];
        let sealed = encrypt(&mut sep, &text).unwrap();
        assert_ne!(sealed, encrypt(&mut sep, &text).unwrap(), "a fresh nonce");
        assert_eq!(value(&decrypt(&mut sep, &key, &sealed).unwrap()), text);
        // Text of another key is no text of this one, for good.
        assert_eq!(status(decrypt(&mut sep, &other, &sealed)), FAILURE);
    }
    assert_eq!(status(encrypt(&mut sep, &vec![0; MAX_TEXT + 1])), NOT_FOUND);
    let sealed = value(&encrypt(&mut sep, b"item key").unwrap());
    for at in 0..sealed.len() {
        let mut altered = sealed.clone();
        altered[at] ^= 1;
        for bad in [&altered, &sealed[..at]] {
            assert_eq!(status(decrypt(&mut sep, &key, &tagged(4, bad))), FAILURE);
        }
    }
}

#[test]
fn each_class_works_in_its_lock_states_and_a_withheld_one_says_locked() {
    let digest = [3; 32];
    let sign = |sep: &mut Sep, key: &[u8]| {
        sep.operate(
            SESSION_BAG,
            &operation(b"osgn", key, Some(tagged(4, &digest)), None),
        )
        .map_or_else(|refusal| refusal.answer.unwrap().frame.parameter, |_| 0)
    };
    let make = |sep: &mut Sep, class| {
        sep.operate(SESSION_BAG, &creation(P256, class, &token_access()))
            .map_or_else(|refusal| refusal.answer.unwrap().frame.parameter, |_| 0)
    };
    let mut first = Sep::new(ROOT);
    let saved = first.login();
    let keys: Vec<_> = (6..=12)
        .map(|class| (class, first.key(P256, class)))
        .collect();
    // The next boot: loaded and bound, but the passcode not yet entered.
    let mut sep = Sep::new(ROOT);
    let handle = sep.load(&saved).unwrap();
    sep.bind(handle).unwrap();
    let check = |sep: &mut Sep, available: &[u32]| {
        for (class, key) in &keys {
            // Locked is status -2, never the generic -1, for which secd
            // drops the item.
            let expected = if available.contains(class) {
                0
            } else {
                NOT_PERMITTED
            };
            assert_eq!(sign(sep, key), expected, "class {class}");
            assert_eq!(make(sep, *class), expected, "class {class}");
        }
    };
    check(&mut sep, &[8, 11]);
    // A wrong passcode opens nothing.
    assert!(sep.lock_state(UNLOCK, b"wrong horse").is_err());
    check(&mut sep, &[8, 11]);
    sep.lock_state(UNLOCK, SECRET).unwrap();
    check(&mut sep, &[6, 7, 8, 9, 10, 11, 12]);
    sep.lock_state(LOCK, &[]).unwrap();
    check(&mut sep, &[7, 8, 10, 11]);
    sep.lock_state(UNLOCK, SECRET).unwrap();
    // The keys are the bag's, not its passcode's.
    sep.change(SESSION_BAG, SECRET, b"battery staple").unwrap();
    check(&mut sep, &[6, 7, 8, 9, 10, 11, 12]);
    // Without a passcode nothing locks, and class 12 has no key.
    sep.change(SESSION_BAG, b"battery staple", b"").unwrap();
    check(&mut sep, &[6, 7, 8, 9, 10, 11]);
    for class in [0, 1, 5, 13, 14, 31, 42] {
        assert_eq!(make(&mut sep, class), NOT_FOUND, "class {class}");
    }
}

#[test]
fn a_key_opens_only_unaltered_with_its_bag_on_its_machine() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let request = |key: &[u8]| operation(b"osgn", key, Some(tagged(4, &[3; 32])), None);
    let key = sep.key(P256, CLASS);
    for at in 0..key.len() {
        let mut altered = key.clone();
        altered[at] ^= 1;
        assert!(
            sep.operate(SESSION_BAG, &request(&altered)).is_err(),
            "byte {at}"
        );
        assert!(sep.operate(SESSION_BAG, &request(&key[..at])).is_err());
    }
    sep.operate(SESSION_BAG, &request(&key)).unwrap();
    // Another bag of this machine, and the same seeds under other roots.
    let other = sep.create(2, SECRET);
    assert_eq!(status(sep.operate(other, &request(&key))), FAILURE);
    let mut elsewhere = Sep::new([2; 32]);
    elsewhere.login();
    assert_eq!(
        status(elsewhere.operate(SESSION_BAG, &request(&key))),
        FAILURE
    );
    // No bag at the handle: no verdict on the key.
    for handle in [-248, 0, 4000] {
        assert_eq!(status(sep.operate(handle, &request(&key))), NOT_FOUND);
        let creation = creation(P256, CLASS, &token_access());
        assert_eq!(status(sep.operate(handle, &creation)), NOT_FOUND);
    }
}

#[test]
fn the_access_list_decides_each_operation_and_unknown_constraints_make_no_key() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let digest = || Some(tagged(4, &[3; 32]));
    for (list, allowed) in [
        (access(&[(b"osgn", boolean(1))]), true),
        (access(&[(b"osgn", boolean(0xff))]), true),
        (access(&[(b"dacl", boolean(1))]), true),
        (
            access(&[(b"osgn", boolean(1)), (b"dacl", boolean(0))]),
            true,
        ),
        (
            access(&[(b"osgn", boolean(0)), (b"dacl", boolean(1))]),
            false,
        ),
        (access(&[(b"dacl", boolean(0))]), false),
        (access(&[(b"ock", boolean(1))]), false),
        (access(&[]), false),
    ] {
        let key = sep
            .operate(SESSION_BAG, &creation(P256, CLASS, &list))
            .unwrap();
        let result = sep.operate(SESSION_BAG, &operation(b"osgn", &key, digest(), None));
        if allowed {
            result.unwrap();
        } else {
            assert_eq!(status(result), NOT_PERMITTED);
        }
    }
    // A refused creation draws no entropy.
    sep.entropy = Box::new(|_| panic!("entropy drawn for a refused creation"));
    let policy = dictionary(&[(b"cpo", tagged(12, b"DeviceOwnerAuthentication"))]);
    for list in [
        access(&[(b"osgn", policy.clone())]),
        access(&[(b"osgn", boolean(1)), (b"od", policy)]),
        access(&[(b"osgn", number(1))]),
        access(&[(b"osgn", tagged(1, &[1, 1]))]),
        access(&[(b"prp", boolean(1))]),
        access(&[(b"osgn", boolean(1)), (b"osgn", boolean(0))]),
        dictionary(&[(b"acl", boolean(1))]),
        dictionary(&[(b"acl", dictionary(&[])), (b"other", boolean(1))]),
        dictionary(&[]),
        tagged(0x31, &[0; 2000]),
    ] {
        assert!(
            sep.operate(SESSION_BAG, &creation(P256, CLASS, &list))
                .is_err()
        );
    }
    for kind in [1, 2, 3, 5, 6, 7, 8, 9, 11, 12, 13, 14, 15, 16] {
        let request = creation(kind, CLASS, &token_access());
        assert_eq!(status(sep.operate(SESSION_BAG, &request)), FAILURE);
    }
}

#[test]
fn attestation_and_operations_of_the_other_key_type_are_not_served() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let (p256, symmetric) = (sep.key(P256, CLASS), sep.key(SYMMETRIC, CLASS));
    let kyber = sep.key(KYBER_1024, CLASS);
    let data = || Some(tagged(4, &[3; 32]));
    let peer = SecretKey::from_slice(&[0x17; 32]).unwrap().public_key();
    let peer = peer.to_encoded_point(false);
    for (key, name, data, public) in [
        (&p256, &b"oa"[..], None, None),
        (&p256, b"osa", None, None),
        (&p256, b"okd", data(), None),
        (&p256, b"oe", data(), None),
        (&p256, b"od", data(), None),
        (&p256, b"osgn", None, None),
        (&p256, b"osgn", data(), Some(peer.as_bytes())),
        (&symmetric, b"osgn", data(), None),
        (&symmetric, b"ock", None, Some(peer.as_bytes())),
        (&symmetric, b"okd", data(), None),
        (&symmetric, b"zz", None, None),
        (&kyber, b"oa", None, None),
        (&kyber, b"okd", None, None),
        (&kyber, b"oke", None, None),
        (&kyber, b"osgn", data(), None),
        (&kyber, b"ock", None, Some(peer.as_bytes())),
        (&kyber, b"od", data(), None),
    ] {
        let request = operation(name, key, data, public);
        assert_eq!(status(sep.operate(SESSION_BAG, &request)), NOT_FOUND);
    }
    // Creation parameters in a use, and a parameter not known here.
    let mixed = dictionary(&[
        (b"bc", number(CLASS as u8)),
        (b"d", tagged(4, &[3; 32])),
        (b"o", tagged(12, b"osgn")),
        (b"rk", p256.clone()),
    ]);
    let unknown = dictionary(&[
        (b"d", tagged(4, &[3; 32])),
        (b"o", tagged(12, b"osgn")),
        (b"rk", p256.clone()),
        (b"zzq", number(1)),
    ]);
    for request in [mixed, unknown, dictionary(&[]), vec![], vec![0x31, 5]] {
        assert_eq!(status(sep.operate(SESSION_BAG, &request)), NOT_FOUND);
    }
}

#[test]
fn a_delete_checks_its_key_and_says_once_that_nothing_is_revoked() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let key = sep.key(P256, CLASS);
    sep.notes();
    let request = operation(b"odel", &key, None, None);
    for _ in 0..2 {
        sep.operate(SESSION_BAG, &request).unwrap();
    }
    assert_eq!(sep.notes(), [DELETED]);
    let mut altered = key.clone();
    *altered.last_mut().unwrap() ^= 1;
    let request = operation(b"odel", &altered, None, None);
    assert_eq!(status(sep.operate(SESSION_BAG, &request)), FAILURE);
    let kept = access(&[(b"dacl", boolean(1)), (b"odel", boolean(0))]);
    let kept = sep
        .operate(SESSION_BAG, &creation(SYMMETRIC, CLASS, &kept))
        .unwrap();
    let request = operation(b"odel", &kept, None, None);
    assert_eq!(status(sep.operate(SESSION_BAG, &request)), NOT_PERMITTED);
}

#[test]
fn diagnostics_name_the_refusal_and_no_byte_of_a_request_or_key() {
    let mut sep = Sep::new(ROOT);
    sep.login();
    let key = sep.key(SYMMETRIC, 9);
    sep.lock_state(LOCK, &[]).unwrap();
    sep.notes();
    let text = Some(tagged(4, b"DO-NOT-LOG-text"));
    let request = operation(b"oe", &key, text, None);
    assert_eq!(status(sep.operate(SESSION_BAG, &request)), NOT_PERMITTED);
    let request = operation(b"DO-NOT-LOG-op", &key, None, None);
    assert_eq!(status(sep.operate(SESSION_BAG, &request)), NOT_FOUND);
    let notes = sep.notes();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].contains("parameter_operation=oe "));
    assert!(
        notes[0]
            .ends_with("reason=SEP keybag key's class is not available while the keybag is locked")
    );
    assert!(notes[1].contains("parameter_operation=unknown "));
    assert!(!notes.iter().any(|note| note.contains("DO-NOT-LOG")));
    // Opt-in traffic observation withholds the whole request.
    assert!(super::super::carries_secret(PERFORM_OPERATION));
}
