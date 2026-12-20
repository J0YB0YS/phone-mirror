// Update signing. Every latest.json on the update site comes with latest.sig, an Ed25519 signature
// made with the publisher's private key (kept only on the publisher's PC). The app checks it with the
// public key below before trusting anything in latest.json, so a hacked update site can't push its own files.
#![allow(dead_code)]
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

pub const PUBLIC_KEY: &str = "aKlFzXLWVXY/+Hsx3ei7NYlfmuHizbgTfR1potMvXZU=";

pub fn verify_with(data: &[u8], sig_b64: &str, pk_b64: &str) -> bool {
    let Ok(pk) = B64.decode(pk_b64.trim()) else { return false };
    let Ok(pk): Result<[u8; 32], _> = pk.try_into() else { return false };
    let Ok(key) = VerifyingKey::from_bytes(&pk) else { return false };
    let Ok(sig) = B64.decode(sig_b64.trim()) else { return false };
    let Ok(sig): Result<[u8; 64], _> = sig.try_into() else { return false };
    key.verify_strict(data, &Signature::from_bytes(&sig)).is_ok()
}

pub fn verify(data: &[u8], sig_b64: &str) -> bool { verify_with(data, sig_b64, PUBLIC_KEY) }

pub fn sign(data: &[u8], seed: &[u8; 32]) -> String { B64.encode(SigningKey::from_bytes(seed).sign(data).to_bytes()) }

pub fn public_from_seed(seed: &[u8; 32]) -> String { B64.encode(SigningKey::from_bytes(seed).verifying_key().to_bytes()) }
