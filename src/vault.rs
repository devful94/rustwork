//! Authenticated encrypted password vault using AES-256-GCM + PBKDF2-HMAC-SHA256.
//! Zero plaintext secrets are ever written to disk.

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

const PBKDF2_ROUNDS: u32 = 120_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultEntry {
    pub id: String,
    pub title: String,
    pub username: String,
    pub secret: String,
    pub url: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultBlob {
    pub salt_b64: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub rounds: u32,
}

fn derive_key(password: &str, salt: &[u8], rounds: u32) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, rounds.max(10_000), &mut key);
    key
}

pub fn encrypt_entries(password: &str, entries: &[VaultEntry]) -> Result<VaultBlob, String> {
    let plaintext = serde_json::to_vec(entries).map_err(|e| e.to_string())?;
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

    let key = derive_key(password, &salt, PBKDF2_ROUNDS);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_ref())
        .map_err(|_| "خطا در رمزنگاری گاوصندوق".to_string())?;

    Ok(VaultBlob {
        salt_b64: B64.encode(salt),
        nonce_b64: B64.encode(nonce_bytes),
        ciphertext_b64: B64.encode(ciphertext),
        rounds: PBKDF2_ROUNDS,
    })
}

pub fn decrypt_entries(password: &str, blob: &VaultBlob) -> Result<Vec<VaultEntry>, String> {
    let salt = B64
        .decode(&blob.salt_b64)
        .map_err(|_| "داده salt نامعتبر است".to_string())?;
    let nonce_bytes = B64
        .decode(&blob.nonce_b64)
        .map_err(|_| "داده nonce نامعتبر است".to_string())?;
    let ciphertext = B64
        .decode(&blob.ciphertext_b64)
        .map_err(|_| "داده رمزنگاری‌شده نامعتبر است".to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("طول nonce نامعتبر است".to_string());
    }

    let key = derive_key(password, &salt, blob.rounds);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let plaintext = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| "رمز عبور اصلی نادرست است".to_string())?;

    serde_json::from_slice(&plaintext).map_err(|_| "ساختار گاوصندوق خراب است".to_string())
}
