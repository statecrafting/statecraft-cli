//! Domain-separated Ed25519 signing (hqgit 010 B-7's rule, fixed here).
//!
//! The preimage of a signature is `PREFIX || domain || "\n" || bytes` where
//! `PREFIX` is `statecraft-envelope/v1\n`. The domain is part of what is
//! signed, so a signature over an entry can never be presented as a signature
//! over an attestation with the same bytes. This is the one construction of
//! the crate that must never change inside a MAJOR (constitution VIII).

use ed25519_dalek::{
    Signature as DalekSignature, Signer as _, SigningKey, Verifier as _, VerifyingKey,
};

use crate::Error;
use crate::hash::KeyId;

/// The fixed preimage prefix.
pub const PREIMAGE_PREFIX: &[u8] = b"statecraft-envelope/v1\n";

/// A signing domain. Closed to the constants below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignDomain(pub &'static str);

/// The entry domain (hqgit 017 B-3).
pub const DOMAIN_ENTRY: SignDomain = SignDomain("ledger.entry");
/// The attestation domain (hqgit 027 B-2).
pub const DOMAIN_ATTESTATION: SignDomain = SignDomain("attestation");
/// An owner root's authorization of an issuer enrollment (spec 035 section 3.1).
pub const DOMAIN_ISSUER_ENROLMENT: SignDomain = SignDomain("trust.issuer-enrolment");
/// An owner root's authorization of an issuer key rotation (spec 035 section 3.1).
pub const DOMAIN_ISSUER_ROTATION: SignDomain = SignDomain("trust.issuer-rotation");
/// An owner root's authorization of an issuer key revocation (spec 035 section 3.1).
pub const DOMAIN_ISSUER_REVOCATION: SignDomain = SignDomain("trust.issuer-revocation");
/// A host key's signature over one run-record record's exact line bytes
/// (spec 127 section 3.3).
pub const DOMAIN_HOST_RUN_RECORD: SignDomain = SignDomain("host.run-record");
/// A host key's signature over a run-record segment manifest's exact bytes
/// (spec 127 section 3.3).
pub const DOMAIN_HOST_RUN_RECORD_SEGMENT: SignDomain = SignDomain("host.run-record-segment");
/// An owner root's authorization of a host key enrolment (spec 127 section 3.5).
pub const DOMAIN_HOST_ENROLMENT: SignDomain = SignDomain("trust.host-enrolment");
/// An owner root's authorization of a host key revocation (spec 127 section 3.5).
pub const DOMAIN_HOST_REVOCATION: SignDomain = SignDomain("trust.host-revocation");
/// A host key's signature over one request's signed bytes (spec 150 section
/// 3.1): the third domain a host key signs under.
pub const DOMAIN_HOST_REQUEST: SignDomain = SignDomain("host.request");
/// An owner root's authorization of a commit-signing key enrolment (spec 150
/// section 3.3).
pub const DOMAIN_COMMIT_KEY_ENROLMENT: SignDomain = SignDomain("trust.commit-key-enrolment");
/// An owner root's authorization of a commit-signing key revocation (spec 150
/// section 3.3).
pub const DOMAIN_COMMIT_KEY_REVOCATION: SignDomain = SignDomain("trust.commit-key-revocation");

/// Build the preimage.
pub fn preimage(domain: SignDomain, bytes: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(PREIMAGE_PREFIX.len() + domain.0.len() + 1 + bytes.len());
    p.extend_from_slice(PREIMAGE_PREFIX);
    p.extend_from_slice(domain.0.as_bytes());
    p.push(b'\n');
    p.extend_from_slice(bytes);
    p
}

/// A 64-byte Ed25519 signature.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Signature(pub [u8; 64]);

impl std::fmt::Debug for Signature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Signature({}..)", hex::encode(&self.0[..8]))
    }
}

impl Signature {
    /// From exactly 64 bytes.
    pub fn from_bytes(b: &[u8]) -> Result<Self, Error> {
        if b.len() != 64 {
            return Err(Error::Validation(format!(
                "signature is {} bytes, not 64",
                b.len()
            )));
        }
        let mut a = [0u8; 64];
        a.copy_from_slice(b);
        Ok(Signature(a))
    }
}

/// A 32-byte Ed25519 public key.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PublicKey(pub [u8; 32]);

impl std::fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PublicKey({}..)", hex::encode(&self.0[..8]))
    }
}

impl PublicKey {
    /// Its identifier.
    pub fn id(&self) -> KeyId {
        KeyId::of(&self.0)
    }

    /// From lowercase hex.
    pub fn from_hex(s: &str) -> Result<Self, Error> {
        let v = hex::decode(s).map_err(|e| Error::Validation(format!("public key hex: {e}")))?;
        if v.len() != 32 {
            return Err(Error::Validation("public key is not 32 bytes".into()));
        }
        let mut a = [0u8; 32];
        a.copy_from_slice(&v);
        Ok(PublicKey(a))
    }

    /// Verify a domain-separated signature over bytes.
    pub fn verify(&self, domain: SignDomain, bytes: &[u8], sig: &Signature) -> Result<(), Error> {
        let vk = VerifyingKey::from_bytes(&self.0)
            .map_err(|e| Error::Crypto(format!("public key: {e}")))?;
        let s = DalekSignature::from_bytes(&sig.0);
        vk.verify(&preimage(domain, bytes), &s)
            .map_err(|_| Error::Crypto("signature does not verify".into()))
    }
}

impl PublicKey {
    /// Verify a domain-separated signature strictly (spec 035 section 3.1):
    /// a weak or small-order key, a small-order `R` and a noncanonical `S` are
    /// all refused, where [`PublicKey::verify`] keeps its historical rule.
    pub fn verify_strict(
        &self,
        domain: SignDomain,
        bytes: &[u8],
        sig: &Signature,
    ) -> Result<(), Error> {
        let vk = VerifyingKey::from_bytes(&self.0)
            .map_err(|_| Error::Crypto("public key is not a valid Ed25519 point".into()))?;
        if vk.is_weak() {
            return Err(Error::Crypto("public key is weak (small order)".into()));
        }
        let s = DalekSignature::from_bytes(&sig.0);
        vk.verify_strict(&preimage(domain, bytes), &s)
            .map_err(|_| Error::Crypto("signature does not verify strictly".into()))
    }
}

/// A signer holding an Ed25519 seed. Never serialized, never `Debug`-printed
/// beyond its key id.
pub struct Signer {
    key: SigningKey,
}

impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Signer({:?})", self.public().id())
    }
}

impl Signer {
    /// From a 32-byte seed. Deterministic: the same seed is the same key,
    /// which is what golden vectors need.
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Signer {
            key: SigningKey::from_bytes(seed),
        }
    }

    /// The public key.
    pub fn public(&self) -> PublicKey {
        PublicKey(self.key.verifying_key().to_bytes())
    }

    /// Sign bytes under a domain.
    pub fn sign(&self, domain: SignDomain, bytes: &[u8]) -> Signature {
        Signature(self.key.sign(&preimage(domain, bytes)).to_bytes())
    }
}

impl PublicKey {
    /// Verify a raw Ed25519 signature strictly, with no family preimage. Only
    /// the commit signature's SSHSIG construction uses it (spec 150 section
    /// 3.3), whose own signed data carries its namespace.
    pub(crate) fn verify_raw_strict(&self, message: &[u8], sig: &Signature) -> Result<(), Error> {
        let vk = VerifyingKey::from_bytes(&self.0)
            .map_err(|_| Error::Crypto("public key is not a valid Ed25519 point".into()))?;
        if vk.is_weak() {
            return Err(Error::Crypto("public key is weak (small order)".into()));
        }
        let s = DalekSignature::from_bytes(&sig.0);
        vk.verify_strict(message, &s)
            .map_err(|_| Error::Crypto("signature does not verify strictly".into()))
    }
}

/// The commit-signing key (spec 150 section 3.3): a separate Ed25519 key that
/// signs agent-branch commits and nothing else. It has no method that signs
/// under a [`SignDomain`], so it can never sign under a host domain or
/// `host.request`; the one thing it signs is the SSHSIG data of a commit,
/// through [`crate::host::sign_commit`]. Never serialized, never
/// `Debug`-printed beyond its key id.
pub struct CommitSigner {
    key: SigningKey,
}

impl std::fmt::Debug for CommitSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CommitSigner({:?})", self.public().id())
    }
}

impl CommitSigner {
    /// From a 32-byte seed, deterministically.
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        CommitSigner {
            key: SigningKey::from_bytes(seed),
        }
    }

    /// The public key.
    pub fn public(&self) -> PublicKey {
        PublicKey(self.key.verifying_key().to_bytes())
    }

    /// Sign SSHSIG signed data. Crate-private: the only caller builds that
    /// data under the `git` namespace.
    pub(crate) fn sign_sshsig_data(&self, data: &[u8]) -> Signature {
        Signature(self.key.sign(data).to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_is_bound_to_its_domain() {
        let s = Signer::from_seed(&[7u8; 32]);
        let sig = s.sign(DOMAIN_ENTRY, b"x");
        assert!(s.public().verify(DOMAIN_ENTRY, b"x", &sig).is_ok());
        assert!(s.public().verify(DOMAIN_ATTESTATION, b"x", &sig).is_err());
    }
}
