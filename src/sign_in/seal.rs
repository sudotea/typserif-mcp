use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN};
use ring::digest::{digest, SHA256};
use ring::hkdf::{Salt, HKDF_SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

const SALT: &[u8] = b"typserif-mcp sign-in";
const KEY_USE: &[u8] = b"sealed tokens 1";
const RANDOM_BYTES: usize = 32;

#[derive(Clone, Copy)]
pub enum Purpose {
    Client,
    Request,
    Access,
    Refresh,
}

impl Purpose {
    fn label(self) -> &'static [u8] {
        match self {
            Self::Client => b"client",
            Self::Request => b"request",
            Self::Access => b"access",
            Self::Refresh => b"refresh",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Dated<Content> {
    until: u64,
    content: Content,
}

pub struct Sealer {
    key: LessSafeKey,
    random: SystemRandom,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

pub fn fingerprint(text: &str) -> String {
    BASE64.encode(digest(&SHA256, text.as_bytes()))
}

impl Sealer {
    pub fn new(secret: &str) -> anyhow::Result<Self> {
        let failed = |_| anyhow::anyhow!("The sign-in key could not be prepared");
        let extracted = Salt::new(HKDF_SHA256, SALT).extract(secret.as_bytes());
        let key: UnboundKey = extracted.expand(&[KEY_USE], &CHACHA20_POLY1305).map_err(failed)?.into();
        Ok(Self { key: LessSafeKey::new(key), random: SystemRandom::new() })
    }

    pub fn random_text(&self) -> Option<String> {
        let mut bytes = [0; RANDOM_BYTES];
        self.random.fill(&mut bytes).ok()?;
        Some(BASE64.encode(bytes))
    }

    pub fn seal<Content: Serialize>(&self, purpose: Purpose, content: Content, lifetime: Duration) -> Option<String> {
        let mut data = serde_json::to_vec(&Dated { until: now().saturating_add(lifetime.as_secs()), content }).ok()?;
        let mut nonce = [0; NONCE_LEN];
        self.random.fill(&mut nonce).ok()?;
        self.key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(purpose.label()), &mut data).ok()?;
        Some(BASE64.encode([&nonce[..], &data].concat()))
    }

    pub fn open<Content: DeserializeOwned>(&self, purpose: Purpose, sealed: &str) -> Option<Content> {
        let mut data = BASE64.decode(sealed).ok()?;
        let (nonce, encrypted) = data.split_at_mut_checked(NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let opened = self.key.open_in_place(nonce, Aad::from(purpose.label()), encrypted).ok()?;
        let Dated { until, content } = serde_json::from_slice(opened).ok()?;
        (until > now()).then_some(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Duration = Duration::from_secs(86_400);

    #[test]
    fn only_the_same_secret_and_purpose_open_a_seal() {
        let sealer = Sealer::new("one secret that is long enough to use").unwrap();
        let sealed = sealer.seal(Purpose::Access, "td_key", DAY).unwrap();
        assert!(!sealed.contains("td_key"));
        assert_eq!(sealer.open::<String>(Purpose::Access, &sealed).as_deref(), Some("td_key"));
        assert!(sealer.open::<String>(Purpose::Refresh, &sealed).is_none());
        assert!(Sealer::new("another secret that is long enough").unwrap().open::<String>(Purpose::Access, &sealed).is_none());
        assert_ne!(sealed, sealer.seal(Purpose::Access, "td_key", DAY).unwrap());
    }

    #[test]
    fn changed_and_old_seals_do_not_open() {
        let sealer = Sealer::new("one secret that is long enough to use").unwrap();
        let sealed = sealer.seal(Purpose::Access, "td_key", DAY).unwrap();
        let changed = format!("{}{}", &sealed[..sealed.len() - 2], if sealed.ends_with("AA") { "BB" } else { "AA" });
        assert!(sealer.open::<String>(Purpose::Access, &changed).is_none());
        assert!(sealer.open::<String>(Purpose::Access, "short").is_none());
        let old = sealer.seal(Purpose::Access, "td_key", Duration::ZERO).unwrap();
        assert!(sealer.open::<String>(Purpose::Access, &old).is_none());
    }
}
