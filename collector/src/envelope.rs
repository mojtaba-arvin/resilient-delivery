use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};

use crate::{Outcome, TelemetryBatch};

const ENVELOPE_DOMAIN: &[u8] = b"resilient-delivery.signed-envelope\0";
const PAYLOAD_IDENTITY_DOMAIN: &[u8] = b"resilient-delivery.telemetry-payload\0";
const ENVELOPE_SCHEMA_VERSION: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureAlgorithm {
    Ed25519,
}

impl SignatureAlgorithm {
    fn parse(value: &str) -> Result<Self, KeyringError> {
        match value {
            "Ed25519" => Ok(Self::Ed25519),
            _ => Err(KeyringError::UnsupportedAlgorithm),
        }
    }

    pub(crate) fn envelope_name(self) -> &'static str {
        match self {
            Self::Ed25519 => "Ed25519",
        }
    }

    fn canonical_code(self) -> u8 {
        match self {
            Self::Ed25519 => 1,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SigningKeyConfig {
    pub key_id: String,
    pub tenant_id: String,
    pub algorithm: String,
    /// Base64url without padding. Public keys are not secret material.
    pub public_key: String,
    #[serde(default)]
    pub revoked: bool,
}

#[derive(Debug, Clone)]
pub struct VerificationKey {
    pub key_id: String,
    pub tenant_id: String,
    pub algorithm: SignatureAlgorithm,
    pub public_key: [u8; 32],
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSignature {
    pub key_id: String,
    pub tenant_id: String,
    pub algorithm: SignatureAlgorithm,
    pub signature: Vec<u8>,
}

pub trait SigningKeyProvider: Send + Sync {
    fn sign(
        &self,
        tenant_id: &str,
        key_id: &str,
        algorithm: SignatureAlgorithm,
        message: &[u8],
    ) -> Result<ProviderSignature, EnvelopeError>;
}

pub trait VerificationKeyProvider: Send + Sync {
    /// Providers backed by an external KMS may keep public-key material inside
    /// the provider and override verify() instead of returning a local key.
    fn resolve(&self, key_id: &str) -> Option<VerificationKey>;

    fn verify(
        &self,
        tenant_id: &str,
        key_id: &str,
        algorithm: SignatureAlgorithm,
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), EnvelopeError> {
        let key = self.resolve(key_id).ok_or(EnvelopeError::UnknownKey)?;
        if key.key_id != key_id {
            return Err(EnvelopeError::UnknownKey);
        }
        if key.revoked {
            return Err(EnvelopeError::RevokedKey);
        }
        if key.tenant_id != tenant_id {
            return Err(EnvelopeError::TenantMismatch);
        }
        if key.algorithm != algorithm {
            return Err(EnvelopeError::UnsupportedAlgorithm);
        }
        UnparsedPublicKey::new(&ED25519, &key.public_key)
            .verify(message, signature)
            .map_err(|_| EnvelopeError::InvalidSignature)
    }
}

pub struct LocalSigningKeyConfig {
    pub key_id: String,
    pub tenant_id: String,
    /// Deterministic seed for tests/local development. Production keys should
    /// be supplied by an external provider, never committed to source control.
    pub seed: [u8; 32],
    pub active: bool,
    pub revoked: bool,
}

impl fmt::Debug for LocalSigningKeyConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LocalSigningKeyConfig")
            .field("key_id", &self.key_id)
            .field("tenant_id", &self.tenant_id)
            .field("seed", &"[REDACTED]")
            .field("active", &self.active)
            .field("revoked", &self.revoked)
            .finish()
    }
}

struct LocalSigningKey {
    pair: Arc<Ed25519KeyPair>,
    verification: VerificationKey,
    active: bool,
}

pub struct LocalEd25519KeyProvider {
    keys: HashMap<String, LocalSigningKey>,
}

impl fmt::Debug for LocalEd25519KeyProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LocalEd25519KeyProvider")
            .field("key_count", &self.keys.len())
            .finish()
    }
}

impl LocalEd25519KeyProvider {
    pub fn from_seed_configs(configs: Vec<LocalSigningKeyConfig>) -> Result<Self, KeyringError> {
        let mut keys = HashMap::with_capacity(configs.len());
        for config in configs {
            if !valid_identifier(&config.key_id) {
                return Err(KeyringError::InvalidKeyId);
            }
            if !valid_identifier(&config.tenant_id) {
                return Err(KeyringError::InvalidTenantId);
            }
            if config.active && config.revoked {
                return Err(KeyringError::InvalidVaultConfig);
            }
            let pair = Ed25519KeyPair::from_seed_unchecked(&config.seed)
                .map_err(|_| KeyringError::InvalidPrivateKey)?;
            let verification = VerificationKey {
                key_id: config.key_id.clone(),
                tenant_id: config.tenant_id,
                algorithm: SignatureAlgorithm::Ed25519,
                public_key: pair.public_key().as_ref().try_into()
                    .map_err(|_| KeyringError::InvalidPublicKey)?,
                revoked: config.revoked,
            };
            let key = LocalSigningKey {
                pair: Arc::new(pair),
                verification,
                active: config.active,
            };
            if keys.insert(config.key_id, key).is_some() {
                return Err(KeyringError::DuplicateKeyId);
            }
        }
        Ok(Self { keys })
    }

    pub fn has_active_key_for_tenant(&self, tenant_id: &str) -> bool {
        self.keys.values().any(|key| {
            key.active && !key.verification.revoked && key.verification.tenant_id == tenant_id
        })
    }
}

impl VerificationKeyProvider for LocalEd25519KeyProvider {
    fn resolve(&self, key_id: &str) -> Option<VerificationKey> {
        self.keys.get(key_id).map(|key| key.verification.clone())
    }
}

impl SigningKeyProvider for LocalEd25519KeyProvider {
    fn sign(
        &self,
        tenant_id: &str,
        key_id: &str,
        algorithm: SignatureAlgorithm,
        message: &[u8],
    ) -> Result<ProviderSignature, EnvelopeError> {
        let key = self.keys.get(key_id).ok_or(EnvelopeError::UnknownKey)?;
        if key.verification.revoked {
            return Err(EnvelopeError::RevokedKey);
        }
        if key.verification.tenant_id != tenant_id {
            return Err(EnvelopeError::TenantMismatch);
        }
        if key.verification.algorithm != algorithm {
            return Err(EnvelopeError::UnsupportedAlgorithm);
        }
        if !key.active {
            return Err(EnvelopeError::KeyProviderMisconfigured);
        }
        Ok(ProviderSignature {
            key_id: key_id.to_owned(),
            tenant_id: tenant_id.to_owned(),
            algorithm,
            signature: key.pair.sign(message).as_ref().to_vec(),
        })
    }
}

#[derive(Debug, Default)]
pub struct StaticKeyring {
    keys: HashMap<String, VerificationKey>,
}

impl StaticKeyring {
    pub fn from_configs(configs: Vec<SigningKeyConfig>) -> Result<Self, KeyringError> {
        let mut keys = HashMap::with_capacity(configs.len());
        for config in configs {
            if !valid_identifier(&config.key_id) {
                return Err(KeyringError::InvalidKeyId);
            }
            if !valid_identifier(&config.tenant_id) {
                return Err(KeyringError::InvalidTenantId);
            }
            let algorithm = SignatureAlgorithm::parse(&config.algorithm)?;
            let decoded = URL_SAFE_NO_PAD
                .decode(config.public_key.as_bytes())
                .map_err(|_| KeyringError::InvalidPublicKey)?;
            let public_key: [u8; 32] = decoded
                .try_into()
                .map_err(|_| KeyringError::InvalidPublicKey)?;
            let key = VerificationKey {
                key_id: config.key_id.clone(),
                tenant_id: config.tenant_id,
                algorithm,
                public_key,
                revoked: config.revoked,
            };
            if keys.insert(config.key_id, key).is_some() {
                return Err(KeyringError::DuplicateKeyId);
            }
        }
        Ok(Self { keys })
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn has_active_key(&self) -> bool {
        self.keys.values().any(|key| !key.revoked)
    }

    pub fn has_active_key_for_tenant(&self, tenant_id: &str) -> bool {
        self.keys
            .values()
            .any(|key| !key.revoked && key.tenant_id == tenant_id)
    }
}

impl VerificationKeyProvider for StaticKeyring {
    fn resolve(&self, key_id: &str) -> Option<VerificationKey> {
        self.keys.get(key_id).cloned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyringError {
    InvalidKeyId,
    InvalidTenantId,
    UnsupportedAlgorithm,
    InvalidPublicKey,
    InvalidPrivateKey,
    InvalidVaultConfig,
    DuplicateKeyId,
}

impl fmt::Display for KeyringError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for KeyringError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvelopeError {
    InvalidSchemaVersion,
    UnsupportedAlgorithm,
    InvalidKeyId,
    UnknownKey,
    RevokedKey,
    TenantMismatch,
    InvalidSignatureEncoding,
    InvalidSignature,
    InvalidCanonicalPayload,
    KeyProviderUnavailable,
    KeyProviderMisconfigured,
    KeyProviderMismatch,
}

impl fmt::Display for EnvelopeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for EnvelopeError {}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SignedEnvelope {
    pub schema_version: u8,
    pub key_id: String,
    pub algorithm: String,
    pub payload: TelemetryBatch,
    /// Base64url without padding, containing the 64-byte Ed25519 signature.
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedEnvelope {
    pub payload: TelemetryBatch,
    pub canonical_bytes: Vec<u8>,
    /// Stable payload identity bytes exclude signing key metadata so key rotation
    /// does not change tenant-scoped idempotency for an unchanged payload.
    pub payload_identity_bytes: Vec<u8>,
}

impl SignedEnvelope {
    pub fn sign(
        tenant_id: &str,
        key_id: &str,
        payload: TelemetryBatch,
        key_provider: &dyn SigningKeyProvider,
    ) -> Result<Self, EnvelopeError> {
        if !valid_identifier(tenant_id) {
            return Err(EnvelopeError::InvalidCanonicalPayload);
        }
        payload
            .validate()
            .map_err(|_| EnvelopeError::InvalidCanonicalPayload)?;
        if !valid_identifier(key_id) {
            return Err(EnvelopeError::InvalidKeyId);
        }
        let algorithm = SignatureAlgorithm::Ed25519;
        let canonical = canonical_signing_bytes(tenant_id, key_id, algorithm, &payload)?;
        let signed = key_provider.sign(tenant_id, key_id, algorithm, &canonical)?;
        if signed.key_id != key_id
            || signed.tenant_id != tenant_id
            || signed.algorithm != algorithm
        {
            return Err(EnvelopeError::KeyProviderMismatch);
        }
        if signed.signature.len() != 64 {
            return Err(EnvelopeError::InvalidSignatureEncoding);
        }
        Ok(Self {
            schema_version: ENVELOPE_SCHEMA_VERSION,
            key_id: key_id.to_owned(),
            algorithm: algorithm.envelope_name().to_owned(),
            payload,
            signature: URL_SAFE_NO_PAD.encode(signed.signature),
        })
    }

    pub fn verify(
        &self,
        tenant_id: &str,
        key_provider: &dyn VerificationKeyProvider,
    ) -> Result<VerifiedEnvelope, EnvelopeError> {
        if self.schema_version != ENVELOPE_SCHEMA_VERSION {
            return Err(EnvelopeError::InvalidSchemaVersion);
        }
        if self.algorithm != SignatureAlgorithm::Ed25519.envelope_name() {
            return Err(EnvelopeError::UnsupportedAlgorithm);
        }
        if !valid_identifier(&self.key_id) {
            return Err(EnvelopeError::InvalidKeyId);
        }
        self.payload
            .validate()
            .map_err(|_| EnvelopeError::InvalidCanonicalPayload)?;

        let signature = URL_SAFE_NO_PAD
            .decode(self.signature.as_bytes())
            .map_err(|_| EnvelopeError::InvalidSignatureEncoding)?;
        if signature.len() != 64 {
            return Err(EnvelopeError::InvalidSignatureEncoding);
        }

        let algorithm = SignatureAlgorithm::Ed25519;
        let canonical_payload = canonical_payload_bytes(&self.payload)?;
        let canonical_bytes = canonical_signing_bytes_with_payload(
            tenant_id,
            &self.key_id,
            algorithm,
            &canonical_payload,
        )?;
        key_provider.verify(
            tenant_id,
            &self.key_id,
            algorithm,
            &canonical_bytes,
            &signature,
        )?;

        let mut payload_identity_bytes =
            Vec::with_capacity(PAYLOAD_IDENTITY_DOMAIN.len() + canonical_payload.len());
        payload_identity_bytes.extend_from_slice(PAYLOAD_IDENTITY_DOMAIN);
        payload_identity_bytes.extend_from_slice(&canonical_payload);

        Ok(VerifiedEnvelope {
            payload: self.payload.clone(),
            canonical_bytes,
            payload_identity_bytes,
        })
    }
}

/// Version 1 canonical bytes are a domain-separated binary frame, not the
/// incoming JSON bytes. All integers are unsigned big-endian. Tenant and key
/// identifiers are UTF-8 strings prefixed by a u16 byte length. Each event is
/// encoded as schema_version, route_index, outcome_code, duration_ms, then a
/// status-present byte and optional u16 status. Outcome codes are stable:
/// success=1, network_error=2, http_error=3.
pub fn canonical_signing_bytes(
    tenant_id: &str,
    key_id: &str,
    algorithm: SignatureAlgorithm,
    payload: &TelemetryBatch,
) -> Result<Vec<u8>, EnvelopeError> {
    let canonical_payload = canonical_payload_bytes(payload)?;
    canonical_signing_bytes_with_payload(tenant_id, key_id, algorithm, &canonical_payload)
}

fn canonical_signing_bytes_with_payload(
    tenant_id: &str,
    key_id: &str,
    algorithm: SignatureAlgorithm,
    canonical_payload: &[u8],
) -> Result<Vec<u8>, EnvelopeError> {
    if !valid_identifier(tenant_id) {
        return Err(EnvelopeError::InvalidCanonicalPayload);
    }
    if !valid_identifier(key_id) {
        return Err(EnvelopeError::InvalidKeyId);
    }

    let mut output = Vec::with_capacity(
        ENVELOPE_DOMAIN.len() + tenant_id.len() + key_id.len() + canonical_payload.len() + 8,
    );
    output.extend_from_slice(ENVELOPE_DOMAIN);
    output.push(ENVELOPE_SCHEMA_VERSION);
    output.push(algorithm.canonical_code());
    append_length_prefixed(&mut output, tenant_id.as_bytes())?;
    append_length_prefixed(&mut output, key_id.as_bytes())?;
    output.extend_from_slice(canonical_payload);
    Ok(output)
}

fn canonical_payload_bytes(payload: &TelemetryBatch) -> Result<Vec<u8>, EnvelopeError> {
    let event_count =
        u32::try_from(payload.events.len()).map_err(|_| EnvelopeError::InvalidCanonicalPayload)?;
    let mut output = Vec::with_capacity(5 + payload.events.len() * 9);
    output.push(payload.schema_version);
    output.extend_from_slice(&event_count.to_be_bytes());

    for event in &payload.events {
        output.push(event.schema_version);
        output.push(event.route_index);
        output.push(match event.outcome {
            Outcome::Success => 1,
            Outcome::NetworkError => 2,
            Outcome::HttpError => 3,
        });
        output.extend_from_slice(&event.duration_ms.to_be_bytes());
        match event.status {
            Some(status) => {
                output.push(1);
                output.extend_from_slice(&status.to_be_bytes());
            }
            None => output.push(0),
        }
    }

    Ok(output)
}

fn append_length_prefixed(output: &mut Vec<u8>, value: &[u8]) -> Result<(), EnvelopeError> {
    let length = u16::try_from(value.len()).map_err(|_| EnvelopeError::InvalidCanonicalPayload)?;
    output.extend_from_slice(&length.to_be_bytes());
    output.extend_from_slice(value);
    Ok(())
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{rand::{SecureRandom, SystemRandom}, signature::{Ed25519KeyPair, KeyPair}};

    fn random_seed() -> [u8; 32] {
        let mut seed = [0u8; 32];
        SystemRandom::new().fill(&mut seed).unwrap();
        seed
    }

    fn test_key_pair() -> Ed25519KeyPair {
        let seed = random_seed();
        Ed25519KeyPair::from_seed_unchecked(&seed).unwrap()
    }

    fn payload() -> TelemetryBatch {
        TelemetryBatch {
            schema_version: 1,
            events: vec![crate::Observation {
                schema_version: 1,
                route_index: 3,
                outcome: Outcome::Success,
                duration_ms: 125,
                status: Some(200),
            }],
        }
    }

    fn signed_envelope(
        tenant_id: &str,
        key_id: &str,
        key_pair: &Ed25519KeyPair,
        payload: TelemetryBatch,
    ) -> SignedEnvelope {
        let canonical =
            canonical_signing_bytes(tenant_id, key_id, SignatureAlgorithm::Ed25519, &payload)
                .unwrap();
        SignedEnvelope {
            schema_version: ENVELOPE_SCHEMA_VERSION,
            key_id: key_id.to_owned(),
            algorithm: "Ed25519".to_owned(),
            payload,
            signature: URL_SAFE_NO_PAD.encode(key_pair.sign(&canonical).as_ref()),
        }
    }

    fn key_config(
        key_id: &str,
        tenant_id: &str,
        key_pair: &Ed25519KeyPair,
        revoked: bool,
    ) -> SigningKeyConfig {
        SigningKeyConfig {
            key_id: key_id.to_owned(),
            tenant_id: tenant_id.to_owned(),
            algorithm: "Ed25519".to_owned(),
            public_key: URL_SAFE_NO_PAD.encode(key_pair.public_key().as_ref()),
            revoked,
        }
    }

    struct MislabelledKeyProvider(VerificationKey);

    impl VerificationKeyProvider for MislabelledKeyProvider {
        fn resolve(&self, _key_id: &str) -> Option<VerificationKey> {
            Some(self.0.clone())
        }
    }

    #[test]
    fn local_provider_signs_and_verifies_without_external_credentials() {
        let seed = random_seed();
        let local_config = LocalSigningKeyConfig {
            key_id: "local-dev-key".to_owned(),
            tenant_id: "tenant-a".to_owned(),
            seed,
            active: true,
            revoked: false,
        };
        assert!(format!("{local_config:?}").contains("[REDACTED]"));
        assert!(!format!("{local_config:?}").contains(&format!("{seed:?}")));
        let provider = LocalEd25519KeyProvider::from_seed_configs(vec![local_config]).unwrap();

        let envelope = SignedEnvelope::sign(
            "tenant-a",
            "local-dev-key",
            payload(),
            &provider,
        )
        .unwrap();
        let verified = envelope.verify("tenant-a", &provider).unwrap();

        assert_eq!(verified.payload, envelope.payload);
        assert!(provider.has_active_key_for_tenant("tenant-a"));
        assert!(!format!("{provider:?}").contains("42"));
    }

    #[test]
    fn local_provider_rejects_inactive_and_revoked_signing_keys() {
        let inactive = LocalEd25519KeyProvider::from_seed_configs(vec![
            LocalSigningKeyConfig {
                key_id: "inactive".to_owned(),
                tenant_id: "tenant-a".to_owned(),
                seed: random_seed(),
                active: false,
                revoked: false,
            },
        ])
        .unwrap();
        assert!(matches!(
            SignedEnvelope::sign("tenant-a", "inactive", payload(), &inactive),
            Err(EnvelopeError::KeyProviderMisconfigured)
        ));

        let revoked = LocalEd25519KeyProvider::from_seed_configs(vec![
            LocalSigningKeyConfig {
                key_id: "revoked".to_owned(),
                tenant_id: "tenant-a".to_owned(),
                seed: random_seed(),
                active: false,
                revoked: true,
            },
        ])
        .unwrap();
        assert!(matches!(
            SignedEnvelope::sign("tenant-a", "revoked", payload(), &revoked),
            Err(EnvelopeError::RevokedKey)
        ));
    }

    #[test]
    fn verifies_a_valid_signed_envelope() {
        let key_pair = test_key_pair();
        let keyring = StaticKeyring::from_configs(vec![key_config(
            "producer-2026-a",
            "tenant-a",
            &key_pair,
            false,
        )])
        .unwrap();
        let envelope = signed_envelope("tenant-a", "producer-2026-a", &key_pair, payload());

        assert!(keyring.has_active_key_for_tenant("tenant-a"));
        assert!(!keyring.has_active_key_for_tenant("tenant-b"));
        let verified = envelope.verify("tenant-a", &keyring).unwrap();
        assert_eq!(verified.payload, envelope.payload);
        assert!(!verified.canonical_bytes.is_empty());
    }

    #[test]
    fn rejects_a_provider_result_with_a_different_key_identity() {
        let key_pair = test_key_pair();
        let envelope = signed_envelope("tenant-a", "requested-key", &key_pair, payload());
        let provider = MislabelledKeyProvider(VerificationKey {
            key_id: "different-key".to_owned(),
            tenant_id: "tenant-a".to_owned(),
            algorithm: SignatureAlgorithm::Ed25519,
            public_key: key_pair.public_key().as_ref().try_into().unwrap(),
            revoked: false,
        });

        assert_eq!(
            envelope.verify("tenant-a", &provider),
            Err(EnvelopeError::UnknownKey)
        );
    }

    #[test]
    fn payload_identity_is_stable_across_signing_key_rotation() {
        let old_key = test_key_pair();
        let new_key = test_key_pair();
        let keyring = StaticKeyring::from_configs(vec![
            key_config("producer-old", "tenant-a", &old_key, false),
            key_config("producer-new", "tenant-a", &new_key, false),
        ])
        .unwrap();
        let old_envelope = signed_envelope("tenant-a", "producer-old", &old_key, payload());
        let new_envelope = signed_envelope("tenant-a", "producer-new", &new_key, payload());

        let old_verified = old_envelope.verify("tenant-a", &keyring).unwrap();
        let new_verified = new_envelope.verify("tenant-a", &keyring).unwrap();

        assert_ne!(old_verified.canonical_bytes, new_verified.canonical_bytes);
        assert_eq!(
            old_verified.payload_identity_bytes,
            new_verified.payload_identity_bytes
        );
    }

    #[test]
    fn rejects_tampered_payload_bytes() {
        let key_pair = test_key_pair();
        let keyring = StaticKeyring::from_configs(vec![key_config(
            "producer-2026-a",
            "tenant-a",
            &key_pair,
            false,
        )])
        .unwrap();
        let mut envelope = signed_envelope("tenant-a", "producer-2026-a", &key_pair, payload());
        envelope.payload.events[0].duration_ms += 1;

        assert_eq!(
            envelope.verify("tenant-a", &keyring),
            Err(EnvelopeError::InvalidSignature)
        );
    }

    #[test]
    fn rejects_unknown_and_revoked_keys() {
        let key_pair = test_key_pair();
        let envelope = signed_envelope("tenant-a", "producer-2026-b", &key_pair, payload());
        let empty_keyring = StaticKeyring::default();
        assert_eq!(
            envelope.verify("tenant-a", &empty_keyring),
            Err(EnvelopeError::UnknownKey)
        );

        let revoked_keyring = StaticKeyring::from_configs(vec![key_config(
            "producer-2026-b",
            "tenant-a",
            &key_pair,
            true,
        )])
        .unwrap();
        assert_eq!(
            envelope.verify("tenant-a", &revoked_keyring),
            Err(EnvelopeError::RevokedKey)
        );
    }

    #[test]
    fn rejects_cross_tenant_replay_and_invalid_signatures() {
        let key_pair = test_key_pair();
        let keyring = StaticKeyring::from_configs(vec![key_config(
            "producer-2026-c",
            "tenant-a",
            &key_pair,
            false,
        )])
        .unwrap();
        let mut envelope = signed_envelope("tenant-a", "producer-2026-c", &key_pair, payload());

        assert_eq!(
            envelope.verify("tenant-b", &keyring),
            Err(EnvelopeError::TenantMismatch)
        );

        envelope.signature = URL_SAFE_NO_PAD.encode([0u8; 64]);
        assert_eq!(
            envelope.verify("tenant-a", &keyring),
            Err(EnvelopeError::InvalidSignature)
        );

        envelope.signature = "not-base64!".to_owned();
        assert_eq!(
            envelope.verify("tenant-a", &keyring),
            Err(EnvelopeError::InvalidSignatureEncoding)
        );
    }

    #[test]
    fn supports_rotation_overlap_then_old_key_retirement() {
        let old_pair = test_key_pair();
        let new_pair = test_key_pair();
        let old_envelope = signed_envelope("tenant-a", "producer-old", &old_pair, payload());
        let new_envelope = signed_envelope("tenant-a", "producer-new", &new_pair, payload());

        let overlap = StaticKeyring::from_configs(vec![
            key_config("producer-old", "tenant-a", &old_pair, false),
            key_config("producer-new", "tenant-a", &new_pair, false),
        ])
        .unwrap();
        assert!(old_envelope.verify("tenant-a", &overlap).is_ok());
        assert!(new_envelope.verify("tenant-a", &overlap).is_ok());

        let after_retirement = StaticKeyring::from_configs(vec![key_config(
            "producer-new",
            "tenant-a",
            &new_pair,
            false,
        )])
        .unwrap();
        assert_eq!(
            old_envelope.verify("tenant-a", &after_retirement),
            Err(EnvelopeError::UnknownKey)
        );
        assert!(new_envelope.verify("tenant-a", &after_retirement).is_ok());
    }

    #[test]
    fn rejects_duplicate_key_ids_and_unknown_algorithms() {
        let key_pair = test_key_pair();
        let config = key_config("duplicate", "tenant-a", &key_pair, false);
        assert!(matches!(
            StaticKeyring::from_configs(vec![config.clone(), config]),
            Err(KeyringError::DuplicateKeyId)
        ));

        let mut unsupported = key_config("other", "tenant-a", &key_pair, false);
        unsupported.algorithm = "future-algorithm".to_owned();
        assert!(matches!(
            StaticKeyring::from_configs(vec![unsupported]),
            Err(KeyringError::UnsupportedAlgorithm)
        ));
    }
}
