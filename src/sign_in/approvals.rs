use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::seal::fingerprint;

const LIFETIME: Duration = Duration::from_secs(120);
const MOST_WAITING: usize = 10_000;

pub struct Approval {
    pub key: String,
    pub scopes: Vec<String>,
    pub client: String,
    pub address: String,
    pub challenge: String,
}

#[derive(Default)]
pub struct Approvals {
    waiting: Mutex<HashMap<String, (Instant, Approval)>>,
}

impl Approvals {
    pub fn add(&self, code: &str, approval: Approval) -> bool {
        let mut waiting = self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        waiting.retain(|_, (added, _)| added.elapsed() < LIFETIME);
        if waiting.len() >= MOST_WAITING {
            return false;
        }
        waiting.insert(fingerprint(code), (Instant::now(), approval));
        true
    }

    pub fn take(&self, code: &str) -> Option<Approval> {
        let mut waiting = self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (added, approval) = waiting.remove(&fingerprint(code))?;
        (added.elapsed() < LIFETIME).then_some(approval)
    }
}
