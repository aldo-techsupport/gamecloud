use aes_gcm::{
    aead::{Aead, KeyInit, OsRng},
    Aes256Gcm, Nonce, Key,
};
use x25519_dalek::{EphemeralSecret, PublicKey, SharedSecret};
use rand::RngCore;
use std::sync::Arc;
use parking_lot::Mutex;

pub struct CryptoState {
    cipher: Option<Aes256Gcm>,
    shared_secret: Option<[u8; 32]>,
    local_secret: Option<EphemeralSecret>,
    local_public: Option<PublicKey>,
    nonce_counter: u64,
}

impl CryptoState {
    pub fn new() -> Self {
        Self {
            cipher: None,
            shared_secret: None,
            local_secret: None,
            local_public: None,
            nonce_counter: 0,
        }
    }

    pub fn generate_keypair(&mut self) -> [u8; 32] {
        let secret = EphemeralSecret::random_from_rng(OsRng);
        let public = PublicKey::from(&secret);
        let pub_bytes = public.to_bytes();
        self.local_secret = Some(secret);
        self.local_public = Some(public);
        pub_bytes
    }

    pub fn compute_shared_secret(&mut self, remote_public: &[u8; 32]) {
        let secret = match self.local_secret.take() {
            Some(s) => s,
            None => {
                if self.cipher.is_some() { return; }
                return;
            }
        };
        let remote = PublicKey::from(*remote_public);
        let shared = secret.diffie_hellman(&remote);
        let shared_bytes = shared.to_bytes();
        self.shared_secret = Some(shared_bytes);

        let key = Key::<Aes256Gcm>::from_slice(&shared_bytes);
        self.cipher = Some(Aes256Gcm::new(key));
    }

    pub fn is_ready(&self) -> bool {
        self.cipher.is_some()
    }

    pub fn encrypt(&mut self, plaintext: &[u8]) -> Option<Vec<u8>> {
        let cipher = self.cipher.as_ref()?;
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[..8].copy_from_slice(&self.nonce_counter.to_le_bytes());
        self.nonce_counter += 1;
        let nonce = Nonce::from_slice(&nonce_bytes);

        let mut ciphertext = nonce_bytes.to_vec();
        match cipher.encrypt(nonce, plaintext) {
            Ok(ct) => {
                ciphertext.extend_from_slice(&ct);
                Some(ciphertext)
            }
            Err(_) => None,
        }
    }

    pub fn decrypt(&self, data: &[u8]) -> Option<Vec<u8>> {
        if data.len() < 12 { return None; }
        let cipher = self.cipher.as_ref()?;
        let nonce = Nonce::from_slice(&data[..12]);
        cipher.decrypt(nonce, &data[12..]).ok()
    }
}

pub struct CryptoManager {
    state: Arc<Mutex<CryptoState>>,
}

impl CryptoManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(CryptoState::new())),
        }
    }

    pub fn generate_keypair(&self) -> [u8; 32] {
        self.state.lock().generate_keypair()
    }

    pub fn compute_shared_secret(&self, remote_pub: &[u8; 32]) {
        self.state.lock().compute_shared_secret(remote_pub);
    }

    pub fn is_ready(&self) -> bool {
        self.state.lock().is_ready()
    }

    pub fn encrypt(&self, data: &[u8]) -> Option<Vec<u8>> {
        self.state.lock().encrypt(data)
    }

    pub fn decrypt(&self, data: &[u8]) -> Option<Vec<u8>> {
        self.state.lock().decrypt(data)
    }
}

impl Clone for CryptoManager {
    fn clone(&self) -> Self {
        Self { state: self.state.clone() }
    }
}
