use std::{
    collections::{HashMap, HashSet},
    fmt,
    io::Read,
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use ureq::Agent;

use crate::envelope::{
    EnvelopeError, KeyringError, ProviderSignature, SignatureAlgorithm, SigningKeyProvider,
    VerificationKeyProvider,
};

const MAX_VAULT_RESPONSE_BYTES: usize = 64 * 1024;

pub const KEY_PROVIDER_CONTRACT_VERSION: u8 = 1;

fn metadata_version(data: &Value, field: &str) -> Result<u32, EnvelopeError> {
    match data.get(field) {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(value)) => value
            .as_u64()
            .and_then(|version| u32::try_from(version).ok())
            .ok_or(EnvelopeError::KeyProviderUnavailable),
        Some(_) => Err(EnvelopeError::KeyProviderUnavailable),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VaultTransitProviderConfig {
    pub schema_version: u8,
    pub mount: String,
    pub keys: Vec<VaultTransitKeyConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VaultTransitKeyConfig {
    pub key_id: String,
    pub tenant_id: String,
    pub key_name: String,
    pub key_version: u32,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub revoked: bool,
}

/// HashiCorp Vault Transit adapter. The token is held only in process memory,
/// never included in Debug output, configuration errors, or application logs.
pub struct VaultTransitKeyProvider {
    base_url: String,
    mount: String,
    token: String,
    agent: Agent,
    keys: HashMap<String, VaultTransitKeyConfig>,
}

impl fmt::Debug for VaultTransitKeyProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VaultTransitKeyProvider")
            .field("base_url", &self.base_url)
            .field("mount", &self.mount)
            .field("key_count", &self.keys.len())
            .field("token", &"[REDACTED]")
            .finish()
    }
}

impl VaultTransitKeyProvider {
    pub fn new(
        base_url: impl Into<String>,
        token: impl Into<String>,
        config: VaultTransitProviderConfig,
    ) -> Result<Self, KeyringError> {
        let base_url = validate_base_url(&base_url.into())?;
        let mount = config.mount;
        let token = token.into();
        if config.schema_version != KEY_PROVIDER_CONTRACT_VERSION
            || !valid_path_segment(&mount)
            || token.is_empty()
            || token.len() > 4096
            || token.trim() != token
            || !token.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
            || config.keys.is_empty()
        {
            return Err(KeyringError::InvalidVaultConfig);
        }

        let mut keys = HashMap::with_capacity(config.keys.len());
        let mut active_tenants = HashSet::new();
        let mut key_owners = HashMap::<String, String>::new();
        for config in config.keys {
            if !valid_identifier(&config.key_id)
                || !valid_identifier(&config.tenant_id)
                || !valid_path_segment(&config.key_name)
                || config.key_version == 0
                || (config.active && config.revoked)
                || (config.active && !active_tenants.insert(config.tenant_id.clone()))
            {
                return Err(KeyringError::InvalidVaultConfig);
            }
            if let Some(owner) = key_owners.get(&config.key_name) {
                if owner != &config.tenant_id {
                    return Err(KeyringError::InvalidVaultConfig);
                }
            } else {
                key_owners.insert(config.key_name.clone(), config.tenant_id.clone());
            }
            if keys.insert(config.key_id.clone(), config).is_some() {
                return Err(KeyringError::DuplicateKeyId);
            }
        }

        let agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .max_redirects(0)
            .proxy(None)
            .build()
            .into();

        Ok(Self {
            base_url,
            mount,
            token,
            agent,
            keys,
        })
    }

    /// Checks the active key against Vault before the collector accepts traffic.
    /// This makes a required remote key unavailable state a startup failure.
    pub fn has_active_key_for_tenant(&self, tenant_id: &str) -> Result<bool, EnvelopeError> {
        for key in self
            .keys
            .values()
            .filter(|key| key.tenant_id == tenant_id && key.active && !key.revoked)
        {
            self.read_key_metadata(key, true)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn key_url(&self, operation: &str, key_name: &str) -> String {
        format!(
            "{}/v1/{}/{}/{}",
            self.base_url, self.mount, operation, key_name
        )
    }

    fn read_key_metadata(
        &self,
        key: &VaultTransitKeyConfig,
        for_signing: bool,
    ) -> Result<(), EnvelopeError> {
        let url = self.key_url("keys", &key.key_name);
        let mut response = self
            .agent
            .get(&url)
            .header("X-Vault-Token", &self.token)
            .call()
            .map_err(map_vault_error)?;
        let body = read_json(response.body_mut())?;
        let data = body
            .get("data")
            .and_then(Value::as_object)
            .ok_or(EnvelopeError::KeyProviderUnavailable)?;

        if data.get("type").and_then(Value::as_str) != Some("ed25519")
            || data.get("supports_signing").and_then(Value::as_bool) != Some(true)
        {
            return Err(EnvelopeError::KeyProviderMisconfigured);
        }

        let versions = data
            .get("keys")
            .and_then(Value::as_object)
            .ok_or(EnvelopeError::KeyProviderUnavailable)?;
        if !versions.contains_key(&key.key_version.to_string()) {
            return Err(EnvelopeError::KeyProviderMisconfigured);
        }

        let minimum_verification_version = metadata_version(&data, "min_decryption_version")?;
        if minimum_verification_version > key.key_version {
            return Err(EnvelopeError::RevokedKey);
        }

        if for_signing {
            let minimum_signing_version = metadata_version(&data, "min_encryption_version")?;
            if minimum_signing_version > key.key_version {
                return Err(EnvelopeError::RevokedKey);
            }
        }

        Ok(())
    }

    fn post_json(&self, url: &str, payload: Value) -> Result<Value, EnvelopeError> {
        let body =
            serde_json::to_string(&payload).map_err(|_| EnvelopeError::KeyProviderMisconfigured)?;
        let mut response = self
            .agent
            .post(url)
            .header("X-Vault-Token", &self.token)
            .header("Content-Type", "application/json")
            .send(body)
            .map_err(map_vault_error)?;
        read_json(response.body_mut())
    }

    fn configured_key<'a>(
        &'a self,
        tenant_id: &str,
        key_id: &str,
        algorithm: SignatureAlgorithm,
    ) -> Result<&'a VaultTransitKeyConfig, EnvelopeError> {
        let key = self.keys.get(key_id).ok_or(EnvelopeError::UnknownKey)?;
        if key.tenant_id != tenant_id {
            return Err(EnvelopeError::TenantMismatch);
        }
        if key.revoked {
            return Err(EnvelopeError::RevokedKey);
        }
        if algorithm != SignatureAlgorithm::Ed25519 {
            return Err(EnvelopeError::UnsupportedAlgorithm);
        }
        Ok(key)
    }
}

impl VerificationKeyProvider for VaultTransitKeyProvider {
    /// Vault retains the private key and performs verification internally. Its
    /// standard key-read endpoint exposes version metadata, not public-key bytes.
    /// SignedEnvelope::verify therefore dispatches to this provider's override.
    fn resolve(&self, _key_id: &str) -> Option<crate::envelope::VerificationKey> {
        None
    }

    fn verify(
        &self,
        tenant_id: &str,
        key_id: &str,
        algorithm: SignatureAlgorithm,
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), EnvelopeError> {
        let key = self.configured_key(tenant_id, key_id, algorithm)?;
        self.read_key_metadata(key, false)?;

        let vault_signature = format!("vault:v{}:{}", key.key_version, STANDARD.encode(signature));
        let url = self.key_url("verify", &key.key_name);
        let response = self.post_json(
            &url,
            json!({
                "input": STANDARD.encode(message),
                "signature": vault_signature
            }),
        )?;
        match response
            .get("data")
            .and_then(|data| data.get("valid"))
            .and_then(Value::as_bool)
        {
            Some(true) => Ok(()),
            Some(false) => Err(EnvelopeError::InvalidSignature),
            None => Err(EnvelopeError::KeyProviderUnavailable),
        }
    }
}

impl SigningKeyProvider for VaultTransitKeyProvider {
    fn sign(
        &self,
        tenant_id: &str,
        key_id: &str,
        algorithm: SignatureAlgorithm,
        message: &[u8],
    ) -> Result<ProviderSignature, EnvelopeError> {
        let key = self.configured_key(tenant_id, key_id, algorithm)?;
        if !key.active {
            return Err(EnvelopeError::KeyProviderMisconfigured);
        }
        self.read_key_metadata(key, true)?;

        let url = self.key_url("sign", &key.key_name);
        let response = self.post_json(
            &url,
            json!({
                "input": STANDARD.encode(message),
                "key_version": key.key_version
            }),
        )?;
        let vault_signature = response
            .get("data")
            .and_then(|data| data.get("signature"))
            .and_then(Value::as_str)
            .ok_or(EnvelopeError::KeyProviderUnavailable)?;
        let prefix = format!("vault:v{}:", key.key_version);
        let encoded = vault_signature
            .strip_prefix(&prefix)
            .ok_or(EnvelopeError::KeyProviderMismatch)?;
        let signature = STANDARD
            .decode(encoded)
            .map_err(|_| EnvelopeError::KeyProviderMismatch)?;
        if signature.len() != 64 {
            return Err(EnvelopeError::KeyProviderMismatch);
        }

        Ok(ProviderSignature {
            key_id: key_id.to_owned(),
            tenant_id: tenant_id.to_owned(),
            algorithm,
            signature,
        })
    }
}

fn read_json(body: &mut ureq::Body) -> Result<Value, EnvelopeError> {
    let mut text = String::new();
    let mut reader = body.as_reader().take((MAX_VAULT_RESPONSE_BYTES + 1) as u64);
    reader
        .read_to_string(&mut text)
        .map_err(|_| EnvelopeError::KeyProviderUnavailable)?;
    if text.len() > MAX_VAULT_RESPONSE_BYTES {
        return Err(EnvelopeError::KeyProviderUnavailable);
    }
    serde_json::from_str(&text).map_err(|_| EnvelopeError::KeyProviderUnavailable)
}

fn map_vault_error(error: ureq::Error) -> EnvelopeError {
    match error {
        ureq::Error::StatusCode(404) => EnvelopeError::KeyProviderMisconfigured,
        ureq::Error::StatusCode(400 | 401 | 403) => EnvelopeError::KeyProviderMisconfigured,
        _ => EnvelopeError::KeyProviderUnavailable,
    }
}

fn validate_base_url(value: &str) -> Result<String, KeyringError> {
    if value.is_empty() || value.trim() != value || value.len() > 2048 {
        return Err(KeyringError::InvalidVaultConfig);
    }
    let (scheme, remainder) = value
        .split_once("://")
        .ok_or(KeyringError::InvalidVaultConfig)?;
    if !matches!(scheme, "https" | "http") || remainder.contains('?') || remainder.contains('#') {
        return Err(KeyringError::InvalidVaultConfig);
    }
    let authority = remainder.split('/').next().unwrap_or_default();
    let path = &remainder[authority.len()..];
    if authority.is_empty()
        || authority.contains('@')
        || authority.chars().any(char::is_whitespace)
        || (!path.is_empty() && path != "/")
    {
        return Err(KeyringError::InvalidVaultConfig);
    }

    let host = if authority.starts_with('[') {
        let end = authority
            .find(']')
            .ok_or(KeyringError::InvalidVaultConfig)?;
        &authority[..=end]
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    if host.is_empty() || (scheme == "http" && !matches!(host, "localhost" | "127.0.0.1" | "[::1]"))
    {
        return Err(KeyringError::InvalidVaultConfig);
    }
    Ok(format!("{scheme}://{authority}"))
}

fn valid_path_segment(value: &str) -> bool {
    value != "." && value != ".." && valid_identifier(value)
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
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use ring::{
        rand::{SecureRandom, SystemRandom},
        signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519},
    };
    use serde_json::json;
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        sync::{Arc, Mutex},
        thread::{self, JoinHandle},
    };

    fn test_key_pair() -> Ed25519KeyPair {
        let mut seed = [0u8; 32];
        SystemRandom::new().fill(&mut seed).unwrap();
        Ed25519KeyPair::from_seed_unchecked(&seed).unwrap()
    }

    struct MockVaultState {
        keys: HashMap<(String, u32), Arc<Ed25519KeyPair>>,
        min_decryption_versions: HashMap<String, u32>,
        min_encryption_versions: HashMap<String, u32>,
    }

    fn spawn_mock_vault(
        state: Arc<Mutex<MockVaultState>>,
        expected_requests: usize,
    ) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        (
            format!("http://{address}"),
            serve_mock_vault(listener, state, expected_requests),
        )
    }

    fn serve_mock_vault(
        listener: TcpListener,
        state: Arc<Mutex<MockVaultState>>,
        expected_requests: usize,
    ) -> JoinHandle<()> {
        thread::spawn(move || {
            for _ in 0..expected_requests {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let (request_line, request_body) = read_request(&mut stream);
                let mut parts = request_line.split_whitespace();
                let method = parts.next().unwrap_or_default();
                let path = parts.next().unwrap_or_default();
                let response = if method == "GET" && path.starts_with("/v1/transit/keys/") {
                    let key_name = path.rsplit('/').next().unwrap_or_default();
                    let state = state.lock().unwrap();
                    let versions = state
                        .keys
                        .keys()
                        .filter(|(name, _)| name.as_str() == key_name)
                        .map(|(_, version)| (version.to_string(), json!(1_765_000_000u64)))
                        .collect::<serde_json::Map<String, Value>>();
                    json!({
                        "data": {
                            "type": "ed25519",
                            "supports_signing": true,
                            "min_decryption_version": state.min_decryption_versions.get(key_name).copied().unwrap_or(1),
                            "min_encryption_version": state.min_encryption_versions.get(key_name).copied().unwrap_or(1),
                            "keys": versions
                        }
                    })
                } else if method == "POST" && path.starts_with("/v1/transit/sign/") {
                    let key_name = path.rsplit('/').next().unwrap_or_default();
                    let request: Value = serde_json::from_str(&request_body).unwrap();
                    let version = request["key_version"].as_u64().unwrap() as u32;
                    let input = STANDARD.decode(request["input"].as_str().unwrap()).unwrap();
                    let state = state.lock().unwrap();
                    let pair = state.keys.get(&(key_name.to_owned(), version)).unwrap();
                    let signature = pair.sign(&input);
                    json!({
                        "data": {
                            "signature": format!(
                                "vault:v{version}:{}",
                                STANDARD.encode(signature.as_ref())
                            )
                        }
                    })
                } else if method == "POST" && path.starts_with("/v1/transit/verify/") {
                    let key_name = path.rsplit('/').next().unwrap_or_default();
                    let request: Value = serde_json::from_str(&request_body).unwrap();
                    let input = STANDARD.decode(request["input"].as_str().unwrap()).unwrap();
                    let signature_text = request["signature"].as_str().unwrap();
                    let (version_text, encoded) = signature_text
                        .strip_prefix("vault:v")
                        .unwrap()
                        .split_once(':')
                        .unwrap();
                    let version: u32 = version_text.parse().unwrap();
                    let signature = STANDARD.decode(encoded).unwrap();
                    let state = state.lock().unwrap();
                    let pair = state.keys.get(&(key_name.to_owned(), version)).unwrap();
                    let valid = UnparsedPublicKey::new(&ED25519, pair.public_key().as_ref())
                        .verify(&input, &signature)
                        .is_ok();
                    json!({"data":{"valid":valid}})
                } else {
                    json!({"errors":["not found"]})
                };
                write_response(
                    &mut stream,
                    if response["errors"].is_null() {
                        200
                    } else {
                        404
                    },
                    response,
                );
            }
        })
    }

    fn read_request(stream: &mut TcpStream) -> (String, String) {
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 1024];
        let mut header_end = None;
        let mut content_length = 0usize;
        loop {
            let read = stream.read(&mut chunk).unwrap();
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
            if header_end.is_none() {
                if let Some(position) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&bytes[..position]).to_string();
                    for line in header.lines() {
                        if let Some((name, value)) = line.split_once(':') {
                            if name.eq_ignore_ascii_case("content-length") {
                                content_length = value.trim().parse().unwrap_or_default();
                            }
                        }
                    }
                    header_end = Some(position + 4);
                }
            }
            if header_end.is_some_and(|end| bytes.len() >= end + content_length) {
                break;
            }
        }
        let end = header_end.unwrap();
        let header = String::from_utf8_lossy(&bytes[..end]).to_string();
        let request_line = header.lines().next().unwrap_or_default().to_owned();
        let body = String::from_utf8_lossy(&bytes[end..]).to_string();
        (request_line, body)
    }

    fn write_response(stream: &mut TcpStream, status: u16, body: Value) {
        let body = body.to_string();
        let reason = if status == 200 { "OK" } else { "Not Found" };
        write!(
            stream,
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
        stream.flush().unwrap();
    }

    fn key_config(key_id: &str, key_version: u32, active: bool) -> VaultTransitKeyConfig {
        key_config_for(key_id, "delivery-key", key_version, active)
    }

    fn key_config_for(
        key_id: &str,
        key_name: &str,
        key_version: u32,
        active: bool,
    ) -> VaultTransitKeyConfig {
        VaultTransitKeyConfig {
            key_id: key_id.to_owned(),
            tenant_id: "tenant-a".to_owned(),
            key_name: key_name.to_owned(),
            key_version,
            active,
            revoked: false,
        }
    }

    fn payload() -> crate::TelemetryBatch {
        crate::TelemetryBatch {
            schema_version: 1,
            events: vec![crate::Observation {
                schema_version: 1,
                route_index: 0,
                outcome: crate::Outcome::Success,
                duration_ms: 10,
                status: Some(200),
            }],
        }
    }

    #[test]
    fn vault_metadata_version_fields_fail_closed_when_malformed_or_overflowed() {
        let malformed = json!({"min_decryption_version": "1"});
        assert_eq!(
            metadata_version(&malformed, "min_decryption_version"),
            Err(EnvelopeError::KeyProviderUnavailable)
        );

        let overflowed = json!({"min_encryption_version": u64::MAX});
        assert_eq!(
            metadata_version(&overflowed, "min_encryption_version"),
            Err(EnvelopeError::KeyProviderUnavailable)
        );

        assert_eq!(
            metadata_version(&json!({}), "min_decryption_version"),
            Ok(0)
        );
    }

    #[test]
    fn vault_transit_signs_and_verifies_without_external_credentials() {
        let pair = Arc::new(test_key_pair());
        let state = Arc::new(Mutex::new(MockVaultState {
            keys: HashMap::from([(("delivery-key".to_owned(), 1), pair)]),
            min_decryption_versions: HashMap::new(),
            min_encryption_versions: HashMap::new(),
        }));
        let (address, server) = spawn_mock_vault(state, 4);
        let provider = VaultTransitKeyProvider::new(
            address,
            "test-token",
            VaultTransitProviderConfig {
                schema_version: 1,
                mount: "transit".to_owned(),
                keys: vec![key_config("vault-key-v1", 1, true)],
            },
        )
        .unwrap();

        let envelope =
            crate::SignedEnvelope::sign("tenant-a", "vault-key-v1", payload(), &provider).unwrap();
        let verified = envelope.verify("tenant-a", &provider).unwrap();

        assert_eq!(verified.payload, envelope.payload);
        assert!(provider.has_active_key_for_tenant("tenant-a").unwrap());
        server.join().unwrap();
    }

    #[test]
    fn vault_transit_supports_rotation_overlap_and_configured_revocation() {
        let old_pair = Arc::new(test_key_pair());
        let new_pair = Arc::new(test_key_pair());
        let state = Arc::new(Mutex::new(MockVaultState {
            keys: HashMap::from([
                (("delivery-key-v1".to_owned(), 1), old_pair.clone()),
                (("delivery-key-v2".to_owned(), 1), new_pair),
            ]),
            min_decryption_versions: HashMap::new(),
            min_encryption_versions: HashMap::new(),
        }));
        let (address, server) = spawn_mock_vault(state, 7);
        let provider = VaultTransitKeyProvider::new(
            address.clone(),
            "test-token",
            VaultTransitProviderConfig {
                schema_version: 1,
                mount: "transit".to_owned(),
                keys: vec![
                    key_config_for("vault-key-v1", "delivery-key-v1", 1, false),
                    key_config_for("vault-key-v2", "delivery-key-v2", 1, true),
                ],
            },
        )
        .unwrap();

        let old_payload = payload();
        let old_canonical = crate::canonical_signing_bytes(
            "tenant-a",
            "vault-key-v1",
            SignatureAlgorithm::Ed25519,
            &old_payload,
        )
        .unwrap();
        let old_envelope = crate::SignedEnvelope {
            schema_version: 1,
            key_id: "vault-key-v1".to_owned(),
            algorithm: "Ed25519".to_owned(),
            payload: old_payload,
            signature: URL_SAFE_NO_PAD.encode(old_pair.sign(&old_canonical).as_ref()),
        };
        let new_envelope =
            crate::SignedEnvelope::sign("tenant-a", "vault-key-v2", payload(), &provider).unwrap();

        assert!(old_envelope.verify("tenant-a", &provider).is_ok());
        assert!(new_envelope.verify("tenant-a", &provider).is_ok());

        let revoked_provider = VaultTransitKeyProvider::new(
            address,
            "test-token",
            VaultTransitProviderConfig {
                schema_version: 1,
                mount: "transit".to_owned(),
                keys: vec![
                    VaultTransitKeyConfig {
                        revoked: true,
                        ..key_config_for("vault-key-v1", "delivery-key-v1", 1, false)
                    },
                    key_config_for("vault-key-v2", "delivery-key-v2", 1, true),
                ],
            },
        )
        .unwrap();
        assert_eq!(
            old_envelope.verify("tenant-a", &revoked_provider),
            Err(EnvelopeError::RevokedKey)
        );
        assert!(new_envelope.verify("tenant-a", &revoked_provider).is_ok());
        server.join().unwrap();
    }

    #[test]
    fn vault_transit_fails_closed_when_unavailable_and_rejects_remote_plain_http() {
        assert!(matches!(
            VaultTransitKeyProvider::new(
                "http://vault.example.com:8200",
                "test-token",
                VaultTransitProviderConfig {
                    schema_version: 1,
                    mount: "transit".to_owned(),
                    keys: vec![key_config("key-v1", 1, true)],
                },
            ),
            Err(KeyringError::InvalidVaultConfig)
        ));

        let provider = VaultTransitKeyProvider::new(
            "http://127.0.0.1:1",
            "test-token",
            VaultTransitProviderConfig {
                schema_version: 1,
                mount: "transit".to_owned(),
                keys: vec![key_config("key-v1", 1, true)],
            },
        )
        .unwrap();
        assert_eq!(
            provider.verify(
                "tenant-a",
                "key-v1",
                SignatureAlgorithm::Ed25519,
                b"message",
                &[0u8; 64],
            ),
            Err(EnvelopeError::KeyProviderUnavailable)
        );
        assert!(!format!("{provider:?}").contains("test-token"));
    }

    #[test]
    fn vault_transit_rejects_unknown_and_revoked_keys_without_network_access() {
        let provider = VaultTransitKeyProvider::new(
            "http://127.0.0.1:1",
            "test-token",
            VaultTransitProviderConfig {
                schema_version: 1,
                mount: "transit".to_owned(),
                keys: vec![VaultTransitKeyConfig {
                    revoked: true,
                    ..key_config("revoked-key", 1, false)
                }],
            },
        )
        .unwrap();

        assert_eq!(
            provider.verify(
                "tenant-a",
                "unknown-key",
                SignatureAlgorithm::Ed25519,
                b"message",
                &[0u8; 64],
            ),
            Err(EnvelopeError::UnknownKey)
        );
        assert_eq!(
            provider.verify(
                "tenant-a",
                "revoked-key",
                SignatureAlgorithm::Ed25519,
                b"message",
                &[0u8; 64],
            ),
            Err(EnvelopeError::RevokedKey)
        );
    }

    #[test]
    fn vault_transit_rejects_cross_tenant_key_reuse_and_multiple_active_keys() {
        let cross_tenant = VaultTransitProviderConfig {
            schema_version: 1,
            mount: "transit".to_owned(),
            keys: vec![
                key_config("tenant-a-key", 1, true),
                VaultTransitKeyConfig {
                    key_id: "tenant-b-key".to_owned(),
                    tenant_id: "tenant-b".to_owned(),
                    key_name: "delivery-key".to_owned(),
                    key_version: 2,
                    active: true,
                    revoked: false,
                },
            ],
        };
        assert!(matches!(
            VaultTransitKeyProvider::new("http://127.0.0.1:1", "test-token", cross_tenant,),
            Err(KeyringError::InvalidVaultConfig)
        ));

        let duplicate_active = VaultTransitProviderConfig {
            schema_version: 1,
            mount: "transit".to_owned(),
            keys: vec![
                key_config("tenant-a-v1", 1, true),
                key_config("tenant-a-v2", 2, true),
            ],
        };
        assert!(matches!(
            VaultTransitKeyProvider::new("http://127.0.0.1:1", "test-token", duplicate_active,),
            Err(KeyringError::InvalidVaultConfig)
        ));
    }

    #[test]
    fn vault_transit_rejects_unknown_configuration_versions() {
        assert!(matches!(
            VaultTransitKeyProvider::new(
                "http://127.0.0.1:1",
                "test-token",
                VaultTransitProviderConfig {
                    schema_version: 2,
                    mount: "transit".to_owned(),
                    keys: vec![key_config("key-v1", 1, true)],
                },
            ),
            Err(KeyringError::InvalidVaultConfig)
        ));
    }

    #[test]
    fn vault_transit_provider_recovers_after_a_temporary_outage() {
        let pair = Arc::new(test_key_pair());
        let state = Arc::new(Mutex::new(MockVaultState {
            keys: HashMap::from([(("delivery-key".to_owned(), 1), pair.clone())]),
            min_decryption_versions: HashMap::new(),
            min_encryption_versions: HashMap::new(),
        }));
        let reserved = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = reserved.local_addr().unwrap();
        drop(reserved);

        let provider = VaultTransitKeyProvider::new(
            format!("http://{address}"),
            "test-token",
            VaultTransitProviderConfig {
                schema_version: 1,
                mount: "transit".to_owned(),
                keys: vec![key_config("vault-key-v1", 1, true)],
            },
        )
        .unwrap();
        let payload = payload();
        let canonical = crate::canonical_signing_bytes(
            "tenant-a",
            "vault-key-v1",
            SignatureAlgorithm::Ed25519,
            &payload,
        )
        .unwrap();
        let envelope = crate::SignedEnvelope {
            schema_version: 1,
            key_id: "vault-key-v1".to_owned(),
            algorithm: "Ed25519".to_owned(),
            payload,
            signature: URL_SAFE_NO_PAD.encode(pair.sign(&canonical).as_ref()),
        };

        assert_eq!(
            envelope.verify("tenant-a", &provider),
            Err(EnvelopeError::KeyProviderUnavailable)
        );

        let listener = TcpListener::bind(address).unwrap();
        let server = serve_mock_vault(listener, state, 2);
        assert!(envelope.verify("tenant-a", &provider).is_ok());
        server.join().unwrap();
    }

    #[test]
    fn vault_transit_rejects_cross_tenant_key_use_before_network_access() {
        let provider = VaultTransitKeyProvider::new(
            "http://127.0.0.1:1",
            "transit",
            "test-token",
            vec![key_config("key-v1", 1, true)],
        )
        .unwrap();
        assert_eq!(
            provider.verify(
                "tenant-b",
                "key-v1",
                SignatureAlgorithm::Ed25519,
                b"message",
                &[0u8; 64],
            ),
            Err(EnvelopeError::TenantMismatch)
        );
    }
}
