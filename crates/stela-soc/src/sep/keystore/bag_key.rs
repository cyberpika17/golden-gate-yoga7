//! Keys bound to a user keybag's class, through AKS command 0x22.
//!
//! CryptoTokenKit's SEP keys and secd's access-controlled items are
//! AppleKeyStore *reference keys*: the SEP makes a key, returns a blob only
//! it can use, and the client sends the whole blob back as `rk` with each
//! operation. [`super::system_key`] serves the ones of no keybag (handle -1,
//! class 13); this module serves those of a loaded keybag, whose class says
//! in which lock states they work ([`Keybags::class_key`]).
//!
//! **Requests** (26B123 AppleKeyStore.framework, image offsets). Every
//! operation is the DER dictionary `system_key` describes, sent through
//! `_aks_operation` 0x5bb24 with transport operation 0:
//! - create (`oc`, `_aks_ref_key_create` 0x5b42c): `bc` the class, `kt` the
//!   type, `ed` external data, `acmh` an ACM context, `ag` access groups. It
//!   reads the reply's `rk` dictionary and its `ed` element, which are
//!   siblings (`_set_blob` 0x5bd7c); a public key is `rk`'s `pub`, imported
//!   with `ccec_compact_import_pub`, so the x coordinate alone
//!   (`_aks_ref_key_get_public_key` 0xbe9c);
//! - every use removes `ed` from its parameters (`_get_merged_params`
//!   0x5c384) and adds `rk`. Sign (`osgn`, 0x5c40c) sends the digest as `d`,
//!   compute key (`ock`, 0x5c8a8) the peer's point as `pub`, encrypt (`oe`,
//!   0x5b60c) the text as `d`, delete (`odel`, 0x5ba2c) nothing more;
//! - encrypt's reply is one DER element, which decrypt (`od`, 0x5b80c)
//!   sends back as `d` unopened. With `rk`'s version `kv` absent or 0 it
//!   first takes the element apart into Apple's `tag` and `pd`, so `kv` is 1;
//! - decapsulate (`okd`, 0x5c96c) sends the ciphertext as `d`. Its reply is
//!   the shared secret itself: CryptoTokenKit hands it on unopened
//!   (`-[TKLocalSEPRefKey decapsulateKey:...]` 0x35fc8), where it first takes
//!   compute key's out of its OCTET STRING (0x359d8).
//!
//! **Kyber.** CryptoTokenKit's `_initWithKeyType:...` sends type 10 for
//! `kSecAttrKeyTypeKyber` of 1024 (0x35344). That is not round-3 Kyber:
//! 26B123 libcorecrypto's `cckem_kyber1024` encapsulates and decapsulates with
//! the functions of its ML-KEM-1024, FIPS 203, and differs only in how a seed
//! becomes a key, which no peer sees. The other algorithm would give other
//! secrets and no error. The public key is `pub` as it stands
//! (`_aks_ref_key_get_public_key` imports only elliptic curve types).
//!
//! **Access control.** `ed` is a dictionary whose `acl` maps an operation, or
//! `dacl` for the others, to a constraint. Only constraints that are a
//! boolean are modeled: a key whose access list asks for a passcode, biometry
//! or a policy is refused at creation, as is any entry not known here. So no
//! ACM context is ever consulted, and one's presence proves nothing.
//!
//! **Keys.** Stela's, not Apple's format: a fresh public salt with the class
//! key gives the P-256 scalar (normalized to its compact point), the
//! AES-256-GCM key or the ML-KEM-1024 seed. The blob holds the salt, the
//! class, the type and the public key under a MAC of the bag's that also
//! covers `ed`; no secret. It works on this machine with this bag, and after a
//! passcode change. The SEP keeps no list of keys, so delete only checks its
//! blob: [`DELETED`].
//!
//! **Statuses.** secd takes the generic failure and a decode error as "Item
//! can't be decrypted on this device, ever, so drop the item"
//! (`create_cferror_from_aks`, SecKeybagSupport.c). Only a blob or text that
//! does not authenticate is answered so. A class the lock state withholds is
//! [`NOT_PERMITTED`], secd's "Access to item attempted while keychain is
//! locked"; a use this module does not model, or a bag that is not loaded, is
//! [`NOT_FOUND`], its "No key available for class", which drops nothing.
//!
//! Attestation (`oa`, `osa`) and key wrapping are not served.
use super::super::Entropy;
use super::dictionary::{dictionary, number, tagged};
use super::keybag::{Keybags, NoClassKey};
use super::system_key::parameter_number;
use super::{FAILURE, Fields, reference_key};
use aes_gcm::aead::{AeadInOut, KeyInit};
use alloc::vec::Vec;
use hmac::{Hmac, Mac};
use ml_kem::kem::{Decapsulate, KeyExport};
use p256::elliptic_curve::point::AffineCoordinates;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{ProjectivePoint, PublicKey, SecretKey};
use stela_contracts::refuse;
use stela_crypto::Sha256;
use stela_formats::der::{Cursor, Element};
use zeroize::Zeroizing;

/// The handle of no keybag, which `system_key` serves.
const NO_BAG: u32 = u32::MAX;
/// `_aks_operation`'s transport operation, by `system_key`.
const TRANSPORT_OPERATION: u32 = 0;
/// Status -2: 0xe00002e2, `kIOReturnNotPermitted` (26B123 mac16j kernelcache:
/// the status table's words run from status -39 at file offset 0x729688 to
/// success; -1, the generic failure, is at 0x729720).
pub(super) const NOT_PERMITTED: u8 = 0xfe;
/// Status -3: 0xe00002f0, `kIOReturnNotFound`, from the same table.
pub(super) const NOT_FOUND: u8 = 0xfd;

/// Key types: `key_type_sym`, `key_type_asym_ec_p256` and Kyber-1024, by the
/// module's notes.
const SYMMETRIC: u32 = 0;
const P256: u32 = 4;
const KYBER_1024: u32 = 10;
/// `kv`; see the module's notes on decrypt.
const VERSION: u32 = 1;
const SALT_BYTES: usize = 32;
const MAC_BYTES: usize = 32;
const PUBLIC_BYTES: usize = 32;
/// ML-KEM-1024's encapsulation key, and its ciphertext.
const KYBER_PUBLIC_BYTES: usize = 1568;
const KYBER_TEXT_BYTES: usize = 1568;
const KYBER_SEED_BYTES: usize = 64;
/// An uncompressed SEC1 point, as SecKey exports a P-256 public key.
const PEER_BYTES: usize = 65;
/// SHA-1, SHA-224, SHA-256, SHA-384 and SHA-512: ECDSA takes a digest's
/// leftmost 256 bits.
const DIGEST_BYTES: [usize; 5] = [20, 28, 32, 48, 64];
/// Stela's bounds, far above the 17 and 60 bytes CryptoTokenKit and secd send
/// and an item's key; both fit the client's 32 KiB reply buffer.
const MAX_EXTERNAL: usize = 1024;
const MAX_TEXT: usize = 16 * 1024;
const MAX_ATTEMPTS: u32 = 256;

/// The operations an access list names, and `dacl` for all it does not.
const DEFAULT_ACL: &[u8] = b"dacl";
const ACL_NAMES: [&[u8]; 10] = [
    DEFAULT_ACL,
    b"oa",
    b"ock",
    b"od",
    b"odel",
    b"oe",
    b"okd",
    b"oke",
    b"osa",
    b"osgn",
];

const DESCRIPTOR_DOMAIN: &[u8] = b"Stela SEP keybag key descriptor v1\0";
const SCALAR_DOMAIN: &[u8] = b"Stela SEP keybag key P-256 scalar v1\0";
const SYMMETRIC_DOMAIN: &[u8] = b"Stela SEP keybag key AES-256-GCM v1\0";
const KYBER_DOMAIN: &[u8] = b"Stela SEP keybag key ML-KEM-1024 seed v1\0";
const TEXT_DOMAIN: &[u8] = b"Stela SEP keybag key text v1\0";
const NONCE_BYTES: usize = 12;
const TAG_BYTES: usize = 16;

/// Said once per boot each.
pub(super) const CREATED: &str = "SEP keystore: created a key bound to a user keybag's class";
pub(super) const DELETED: &str = "SEP keystore: a deleted keybag key is not revoked: a copy of its blob would still work on this machine";

/// A refusal and the status that answers it.
#[derive(Debug)]
pub(super) struct Refused {
    pub(super) status: u8,
    pub(super) reason: stela_contracts::Refusal,
}

type Result<T, E = Refused> = core::result::Result<T, E>;

/// A request or key that is wrong, for good.
fn invalid(reason: impl Into<stela_contracts::Refusal>) -> Refused {
    Refused {
        status: FAILURE,
        reason: reason.into(),
    }
}

/// Something this module does not serve: no verdict on the key.
fn unavailable(reason: impl Into<stela_contracts::Refusal>) -> Refused {
    Refused {
        status: NOT_FOUND,
        reason: reason.into(),
    }
}

fn withheld(reason: impl Into<stela_contracts::Refusal>) -> Refused {
    Refused {
        status: NOT_PERMITTED,
        reason: reason.into(),
    }
}

impl From<NoClassKey> for Refused {
    fn from(reason: NoClassKey) -> Self {
        match reason {
            NoClassKey::NotLoaded => unavailable(refuse!("SEP keybag key names no loaded keybag")),
            NoClassKey::Locked => withheld(refuse!(
                "SEP keybag key's class is not available while the keybag is locked"
            )),
            NoClassKey::UnknownClass => {
                unavailable(refuse!("SEP keybag key's class is not a keybag's"))
            }
        }
    }
}

/// An operation's result, and a statement to report with the first one.
#[derive(Debug)]
pub(super) struct Done {
    pub(super) bytes: Zeroizing<Vec<u8>>,
    pub(super) note: Option<&'static str>,
}

impl Done {
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes: Zeroizing::new(bytes),
            note: None,
        }
    }
}

/// A perform-operation request on a keybag's handle.
pub(super) struct Request<'a> {
    handle: i32,
    dictionary: &'a [u8],
}

impl<'a> Request<'a> {
    /// The request in `fields` if a keybag's handle and the userspace
    /// transport address this module; `system_key` answers every other.
    pub(super) fn of(variant: u32, fields: &mut Fields<'a>) -> Option<Self> {
        if variant != 0 {
            return None;
        }
        let _session = fields.lword().ok()?;
        let handle = fields.word().ok()?;
        let transport = fields.word().ok()?;
        let dictionary = fields.blob().ok()?;
        fields.end().ok()?;
        (handle != NO_BAG && transport == TRANSPORT_OPERATION).then_some(Self {
            handle: handle as i32,
            dictionary,
        })
    }

    pub(super) fn perform(&self, bags: &Keybags, entropy: &mut dyn Entropy) -> Result<Done> {
        let parameters = Parameters::parse(self.dictionary)?;
        if parameters.operation == Some(&b"oc"[..]) {
            return create(bags, self.handle, &parameters, entropy);
        }
        let key = parameters.key()?;
        // Authenticated first: nothing in the blob is believed before.
        let key = Descriptor::open(&*bags.descriptor_key(self.handle)?, key)?;
        let class_key = || {
            bags.class_key(self.handle, key.class)
                .map_err(Refused::from)
        };
        let operation = parameters.operation.unwrap_or_default();
        match (operation, key.kind, parameters.data, parameters.public) {
            (b"osgn", P256, Some(digest), None) => {
                let class_key = class_key()?;
                key.permits(operation)?;
                sign(&key.scalar(&class_key)?, octets(digest)?)
            }
            (b"ock", P256, None, Some(peer)) => {
                let class_key = class_key()?;
                key.permits(operation)?;
                agree(&key.scalar(&class_key)?, peer)
            }
            (b"okd", KYBER_1024, Some(text), None) => {
                let class_key = class_key()?;
                key.permits(operation)?;
                decapsulate(&kyber(&class_key, key.salt), octets(text)?)
            }
            (b"oe", SYMMETRIC, Some(text), None) => {
                let class_key = class_key()?;
                key.permits(operation)?;
                encrypt(&key.symmetric(&class_key), octets(text)?, entropy)
            }
            (b"od", SYMMETRIC, Some(sealed), None) => {
                let class_key = class_key()?;
                key.permits(operation)?;
                decrypt(&key.symmetric(&class_key), octets(sealed)?)
            }
            // No class key is used, so a locked keybag's key deletes too.
            (b"odel", _, None, None) => {
                key.permits(operation)?;
                Ok(Done {
                    note: Some(DELETED),
                    ..Done::new(dictionary(&[]))
                })
            }
            _ => Err(unavailable(refuse!(
                "SEP keybag key operation is not implemented"
            ))),
        }
    }
}

/// A request's dictionary. An ACM context (`acmh`) and access groups (`ag`)
/// are checked for their type and dropped: only a constraint could need them,
/// and no key with such a constraint exists.
#[derive(Default)]
struct Parameters<'a> {
    operation: Option<&'a [u8]>,
    class: Option<u32>,
    kind: Option<u32>,
    external: Option<&'a [u8]>,
    key: Option<&'a [u8]>,
    data: Option<Element<'a>>,
    public: Option<&'a [u8]>,
}

impl<'a> Parameters<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self> {
        let malformed = || unavailable(refuse!("SEP keybag key dictionary is malformed"));
        let mut parameters = Self::default();
        for pair in pairs(bytes).ok_or_else(malformed)? {
            let (key, value) = pair.ok_or_else(malformed)?;
            let typed = |tag| of_tag(value, tag).ok_or_else(malformed);
            let word = || parameter_number(&mut Cursor(value.encoded)).map_err(|_| malformed());
            match key {
                b"acmh" => {
                    typed(4)?;
                }
                b"ag" => {
                    typed(16)?;
                }
                b"bc" => parameters.class = Some(word()?),
                b"d" => parameters.data = Some(value),
                b"ed" => parameters.external = Some(typed(17)?.encoded),
                b"kt" => parameters.kind = Some(word()?),
                b"o" => parameters.operation = Some(typed(12)?.value),
                b"pub" => parameters.public = Some(typed(4)?.value),
                b"rk" => parameters.key = Some(typed(17)?.encoded),
                _ => {
                    return Err(unavailable(refuse!(
                        "SEP keybag key parameter is not implemented"
                    )));
                }
            }
        }
        Ok(parameters)
    }

    /// The key blob of a use, which carries none of create's parameters.
    fn key(&self) -> Result<&'a [u8]> {
        match self {
            Self {
                class: None,
                kind: None,
                external: None,
                key: Some(key),
                ..
            } => Ok(key),
            _ => Err(unavailable(refuse!(
                "SEP keybag key operation has no key or mixes in a creation's parameters"
            ))),
        }
    }
}

/// A DER dictionary's entries, a UTF8 name and one element each, whose
/// names must ascend. `None` where the bytes are not one.
fn pairs(bytes: &[u8]) -> Option<impl Iterator<Item = Option<(&[u8], Element<'_>)>>> {
    let mut outer = Cursor(bytes);
    let set = outer.take(17).ok()?;
    outer.end().ok()?;
    let mut rest = Cursor(set.value);
    let mut previous: Option<&[u8]> = None;
    Some(core::iter::from_fn(move || {
        if rest.0.is_empty() {
            return None;
        }
        let mut entry = || {
            let mut entry = Cursor(rest.take(16).ok()?.value);
            let name = entry.take(12).ok()?.value;
            let value = entry.next_element().ok()?;
            entry.end().ok()?;
            let ascends = previous.is_none_or(|previous| previous < name);
            previous = Some(name);
            ascends.then_some((name, value))
        };
        Some(entry())
    }))
}

/// `element` if it has the universal `tag`.
fn of_tag(element: Element<'_>, tag: u32) -> Option<Element<'_>> {
    Cursor(element.encoded).take(tag).ok()
}

fn octets(element: Element<'_>) -> Result<&[u8]> {
    of_tag(element, 4)
        .map(|element| element.value)
        .ok_or_else(|| unavailable(refuse!("SEP keybag key data is not an octet string")))
}

/// What the access list in `external` says of `operation`, or `None` when
/// `external` holds anything but an `acl` of known names and booleans.
/// DER's sets order entries by their encoding, not by name, so here the
/// names need only differ.
fn permitted(external: &[u8], operation: &[u8]) -> Option<bool> {
    let entries = |bytes| -> Option<Vec<(&[u8], Element<'_>)>> {
        let mut outer = Cursor(bytes);
        let mut rest = Cursor(outer.take(17).ok()?.value);
        outer.end().ok()?;
        let mut entries: Vec<(&[u8], Element<'_>)> = Vec::new();
        while !rest.0.is_empty() {
            let mut entry = Cursor(rest.take(16).ok()?.value);
            let name = entry.take(12).ok()?.value;
            let value = entry.next_element().ok()?;
            entry.end().ok()?;
            if entries.iter().any(|&(other, _)| other == name) {
                return None;
            }
            entries.push((name, value));
        }
        Some(entries)
    };
    let outer = entries(external)?;
    let [(b"acl", list)] = outer[..] else {
        return None;
    };
    let (mut named, mut default) = (None, None);
    for (name, constraint) in entries(list.encoded)? {
        let [allowed] = *of_tag(constraint, 1)?.value else {
            return None;
        };
        if !ACL_NAMES.contains(&name) {
            return None;
        }
        if name == operation {
            named = Some(allowed != 0);
        }
        if name == DEFAULT_ACL {
            default = Some(allowed != 0);
        }
    }
    // An operation the list says nothing of is not allowed.
    Some(named.or(default).unwrap_or(false))
}

fn mac(key: &[u8; 32], parts: &[&[u8]]) -> Zeroizing<[u8; 32]> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC accepts 256-bit keys");
    for part in parts {
        mac.update(part);
    }
    Zeroizing::new(mac.finalize().into_bytes().into())
}

/// What a key blob says, once its MAC has been checked.
struct Descriptor<'a> {
    class: u32,
    kind: u32,
    /// The compact or encapsulation key; empty for a symmetric key.
    public: &'a [u8],
    salt: &'a [u8],
    /// The whole `ed` element.
    external: &'a [u8],
}

impl<'a> Descriptor<'a> {
    fn mac(&self, key: &[u8; 32]) -> Hmac<Sha256> {
        let mut mac =
            <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC accepts 256-bit keys");
        mac.update(DESCRIPTOR_DOMAIN);
        for part in [
            &VERSION.to_be_bytes()[..],
            &self.class.to_be_bytes(),
            &self.kind.to_be_bytes(),
            self.public,
            self.salt,
            self.external,
        ] {
            mac.update(&(part.len() as u32).to_be_bytes());
            mac.update(part);
        }
        mac
    }

    /// The blob: `ed` as it was sent, then `rk`, each with its names in
    /// ascending order.
    fn encode(&self, key: &[u8; 32]) -> Vec<u8> {
        let tag = self.mac(key).finalize().into_bytes();
        let mut fields: Vec<(&[u8], Vec<u8>)> = alloc::vec![
            (b"bc", number(self.class as u8)),
            (b"kt", number(self.kind as u8)),
            (b"kv", number(VERSION as u8)),
            (b"mac", tagged(4, &tag)),
        ];
        if !self.public.is_empty() {
            fields.push((b"pub", tagged(4, self.public)));
        }
        fields.push((b"salt", tagged(4, self.salt)));
        dictionary(&[
            (b"ed", self.external.to_vec()),
            (b"rk", dictionary(&fields)),
        ])
    }

    /// Read a blob of the bag whose descriptor key is `key`.
    fn open(key: &[u8; 32], blob: &'a [u8]) -> Result<Self> {
        let foreign = || {
            invalid(refuse!(
                "SEP keybag key blob does not authenticate under this keybag"
            ))
        };
        let (descriptor, tag) = Self::parse(blob).ok_or_else(foreign)?;
        descriptor
            .mac(key)
            .verify_slice(tag)
            .map_err(|_| foreign())?;
        Ok(descriptor)
    }

    fn parse(blob: &'a [u8]) -> Option<(Self, &'a [u8])> {
        let mut outer = pairs(blob)?;
        let mut next = |name: &[u8], tag| {
            let (found, value) = outer.next()??;
            (found == name).then(|| of_tag(value, tag)).flatten()
        };
        let external = next(b"ed", 17)?.encoded;
        let fields = next(b"rk", 17)?.encoded;
        if outer.next().is_some() {
            return None;
        }
        let (mut class, mut kind, mut version) = (None, None, None);
        let (mut tag, mut public, mut salt) = (None, None, None);
        for field in pairs(fields)? {
            let (name, value) = field?;
            let word = || parameter_number(&mut Cursor(value.encoded)).ok();
            match name {
                b"bc" => class = Some(word()?),
                b"kt" => kind = Some(word()?),
                b"kv" => version = Some(word()?),
                b"mac" => tag = Some(of_tag(value, 4)?.value),
                b"pub" => public = Some(of_tag(value, 4)?.value),
                b"salt" => salt = Some(of_tag(value, 4)?.value),
                _ => return None,
            }
        }
        let (kind, tag, salt) = (kind?, tag?, salt?);
        let public = match (kind, public) {
            (P256, Some(public)) if public.len() == PUBLIC_BYTES => public,
            (KYBER_1024, Some(public)) if public.len() == KYBER_PUBLIC_BYTES => public,
            (SYMMETRIC, None) => &[],
            _ => return None,
        };
        if version != Some(VERSION) || tag.len() != MAC_BYTES || salt.len() != SALT_BYTES {
            return None;
        }
        let descriptor = Self {
            class: class?,
            kind,
            public,
            salt,
            external,
        };
        Some((descriptor, tag))
    }

    fn permits(&self, operation: &[u8]) -> Result<()> {
        match permitted(self.external, operation) {
            Some(true) => Ok(()),
            _ => Err(withheld(refuse!(
                "SEP keybag key's access list does not allow the operation"
            ))),
        }
    }

    fn scalar(&self, class_key: &[u8; 32]) -> Result<SecretKey> {
        scalar(class_key, self.salt)
    }

    fn symmetric(&self, class_key: &[u8; 32]) -> Zeroizing<[u8; 32]> {
        mac(class_key, &[SYMMETRIC_DOMAIN, self.salt])
    }
}

/// The P-256 key of `salt` under a class key, by rejection sampling as
/// `system_key` derives its own, with a compact public point.
fn scalar(class_key: &[u8; 32], salt: &[u8]) -> Result<SecretKey> {
    for counter in 0..MAX_ATTEMPTS {
        let candidate = mac(class_key, &[SCALAR_DOMAIN, salt, &counter.to_be_bytes()]);
        if let Ok(secret) = SecretKey::from_slice(&*candidate) {
            return reference_key::compact(&secret).map_err(unavailable);
        }
    }
    Err(unavailable(refuse!(
        "SEP keybag key scalar derivation exhausted"
    )))
}

/// The ML-KEM-1024 key of `salt` under a class key: FIPS 203's `d` and `z`
/// are a MAC each.
fn kyber(class_key: &[u8; 32], salt: &[u8]) -> ml_kem::DecapsulationKey1024 {
    let mut seed = Zeroizing::new([0; KYBER_SEED_BYTES]);
    for (half, name) in seed.as_chunks_mut().0.iter_mut().zip([b"d", b"z"]) {
        *half = *mac(class_key, &[KYBER_DOMAIN, salt, name]);
    }
    ml_kem::DecapsulationKey1024::from_seed((*seed).into())
}

fn create(
    bags: &Keybags,
    handle: i32,
    parameters: &Parameters<'_>,
    entropy: &mut dyn Entropy,
) -> Result<Done> {
    let &Parameters {
        class: Some(class),
        kind: Some(kind),
        external: Some(external),
        key: None,
        data: None,
        public: None,
        ..
    } = parameters
    else {
        return Err(invalid(refuse!(
            "SEP keybag key creation is incomplete or mixed"
        )));
    };
    if !matches!(kind, SYMMETRIC | P256 | KYBER_1024) {
        return Err(invalid(refuse!("SEP keybag key type is not implemented")));
    }
    if external.len() > MAX_EXTERNAL || permitted(external, DEFAULT_ACL).is_none() {
        return Err(invalid(refuse!(
            "SEP keybag key's access list has more than boolean constraints"
        )));
    }
    let descriptor_key = bags.descriptor_key(handle)?;
    let class_key = bags.class_key(handle, class)?;
    let mut salt = [0; SALT_BYTES];
    entropy.fill(&mut salt).map_err(unavailable)?;
    let public = match kind {
        P256 => scalar(&class_key, &salt)?
            .public_key()
            .to_encoded_point(false)
            .x()
            .expect("an uncompressed point has its x")
            .to_vec(),
        KYBER_1024 => kyber(&class_key, &salt)
            .encapsulation_key()
            .to_bytes()
            .to_vec(),
        _ => Vec::new(),
    };
    let blob = Descriptor {
        class,
        kind,
        public: &public,
        salt: &salt,
        external,
    }
    .encode(&descriptor_key);
    Ok(Done {
        note: Some(CREATED),
        ..Done::new(blob)
    })
}

/// The reply is an OCTET STRING holding the DER ECDSA signature.
fn sign(secret: &SecretKey, digest: &[u8]) -> Result<Done> {
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    if !DIGEST_BYTES.contains(&digest.len()) {
        return Err(unavailable(refuse!(
            "SEP keybag key signs no digest of this length"
        )));
    }
    let signature: p256::ecdsa::Signature = p256::ecdsa::SigningKey::from(secret)
        .sign_prehash(digest)
        .map_err(|_| unavailable(refuse!("SEP keybag key signing failed")))?;
    Ok(Done::new(tagged(4, signature.to_der().as_bytes())))
}

/// ECDH: the reply is an OCTET STRING of the shared point's x.
fn agree(secret: &SecretKey, peer: &[u8]) -> Result<Done> {
    // `from_sec1_bytes` admits only points of the curve, and not infinity.
    let peer = (peer.len() == PEER_BYTES)
        .then(|| PublicKey::from_sec1_bytes(peer).ok())
        .flatten()
        .ok_or_else(|| {
            unavailable(refuse!(
                "SEP keybag key's peer is not an uncompressed P-256 point"
            ))
        })?;
    let scalar = Zeroizing::new(secret.to_nonzero_scalar());
    let shared = (ProjectivePoint::from(*peer.as_affine()) * **scalar).to_affine();
    let x = Zeroizing::new(<[u8; 32]>::from(shared.x()));
    Ok(Done::new(tagged(4, &*x)))
}

/// The reply is the 32 bytes of the shared secret, in no DER element. An
/// altered ciphertext gives another secret and no error, as FIPS 203 has it.
fn decapsulate(secret: &ml_kem::DecapsulationKey1024, text: &[u8]) -> Result<Done> {
    let text = <&[u8; KYBER_TEXT_BYTES]>::try_from(text).map_err(|_| {
        unavailable(refuse!(
            "SEP keybag key's encapsulated text is not ML-KEM-1024's length"
        ))
    })?;
    let shared = Zeroizing::new(secret.decapsulate(text.into()));
    Ok(Done::new(shared.to_vec()))
}

/// The reply is an OCTET STRING of a nonce, the encrypted text and its tag.
fn encrypt(key: &[u8; 32], text: &[u8], entropy: &mut dyn Entropy) -> Result<Done> {
    if text.len() > MAX_TEXT {
        return Err(unavailable(refuse!(
            "SEP keybag key's text to encrypt is too long"
        )));
    }
    let mut nonce = [0; NONCE_BYTES];
    entropy.fill(&mut nonce).map_err(unavailable)?;
    let mut sealed = Zeroizing::new(Vec::with_capacity(NONCE_BYTES + text.len() + TAG_BYTES));
    sealed.extend_from_slice(&nonce);
    sealed.extend_from_slice(text);
    let tag = aes_gcm::Aes256Gcm::new(key.into())
        .encrypt_inout_detached(
            (&nonce).into(),
            TEXT_DOMAIN,
            (&mut sealed[NONCE_BYTES..]).into(),
        )
        .expect("GCM seals any short text");
    sealed.extend_from_slice(&tag);
    Ok(Done::new(tagged(4, &sealed)))
}

/// The inverse of [`encrypt`]; the reply is an OCTET STRING of the text.
fn decrypt(key: &[u8; 32], sealed: &[u8]) -> Result<Done> {
    let altered = || {
        invalid(refuse!(
            "SEP keybag key's text does not authenticate under this key"
        ))
    };
    let (nonce, rest) = sealed
        .split_first_chunk::<NONCE_BYTES>()
        .ok_or_else(altered)?;
    let (text, tag) = rest.split_last_chunk::<TAG_BYTES>().ok_or_else(altered)?;
    let mut plain = Zeroizing::new(text.to_vec());
    aes_gcm::Aes256Gcm::new(key.into())
        .decrypt_inout_detached(
            nonce.into(),
            TEXT_DOMAIN,
            plain.as_mut_slice().into(),
            tag.into(),
        )
        .map_err(|_| altered())?;
    Ok(Done::new(tagged(4, &plain)))
}

#[cfg(test)]
mod tests;
