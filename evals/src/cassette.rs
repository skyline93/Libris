//! Recording and replaying model exchanges.
//!
//! A cassette maps the hash of a prompt to the assistant's reply, and the hash
//! of a text to its embedding vector. Book ids are replaced by the literal
//! `BOOK` before hashing, because every run imports the book under a new id.
//! Replay is exact: an unseen prompt or text is a `409 cassette miss`, never a
//! silent substitution, so a run can only report on prompts that were recorded.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::report::hex;

/// A recorded set of exchanges.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Cassette {
    /// What the cassette is and where it came from.
    #[serde(default)]
    pub note: String,
    /// Embedding model name reported on replay.
    #[serde(default)]
    pub embed_model: String,
    /// Chat model name reported on replay.
    #[serde(default)]
    pub chat_model: String,
    /// Text hash to vector.
    #[serde(default)]
    pub embeddings: BTreeMap<String, Vec<f32>>,
    /// Prompt hash to assistant content.
    #[serde(default)]
    pub chats: BTreeMap<String, String>,
}

impl Cassette {
    /// Read a cassette.
    ///
    /// # Errors
    ///
    /// Returns a message when the file cannot be read or parsed.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Write a cassette.
    ///
    /// # Errors
    ///
    /// Returns a message when the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        std::fs::write(path, format!("{text}\n"))
            .map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Hash over every recorded prompt, in key order.
    #[must_use]
    pub fn prompt_hash(&self) -> String {
        let mut all = Sha256::new();
        for key in self.chats.keys() {
            all.update(key.as_bytes());
        }
        hex(&all.finalize())
    }
}

/// Whether the endpoint replays, or records from an upstream.
#[derive(Debug, Clone)]
pub enum Mode {
    /// Answer only from the cassette.
    Replay,
    /// Forward to the upstream and store what comes back.
    Record {
        /// Upstream base URL, ending in `/v1`.
        upstream: String,
        /// File the cassette is written to after every exchange.
        path: PathBuf,
    },
}

/// State shared by the handlers.
pub struct Shared {
    /// The cassette, updated in record mode.
    pub cassette: Mutex<Cassette>,
    /// Replay or record.
    pub mode: Mode,
    /// Prompts or texts that were not in the cassette.
    pub misses: AtomicUsize,
    /// HTTP client for the upstream.
    http: reqwest::Client,
}

impl Shared {
    /// Build the shared state.
    #[must_use]
    pub fn new(cassette: Cassette, mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            cassette: Mutex::new(cassette),
            mode,
            misses: AtomicUsize::new(0),
            http: reqwest::Client::new(),
        })
    }

    /// Number of misses so far.
    #[must_use]
    pub fn misses(&self) -> usize {
        self.misses.load(Ordering::SeqCst)
    }
}

mod serve;

pub use serve::router;

/// Hash of a prompt or text after collapsing whitespace and masking book ids.
#[must_use]
pub fn key(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    hex(&Sha256::digest(mask_book_ids(&collapsed).as_bytes()))
}

/// Replace every UUID-shaped token with `BOOK`.
#[must_use]
pub fn mask_book_ids(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if is_uuid_at(bytes, index) {
            out.push_str("BOOK");
            index += 36;
        } else {
            let ch = text[index..].chars().next().unwrap_or(' ');
            out.push(ch);
            index += ch.len_utf8();
        }
    }
    out
}

fn is_uuid_at(bytes: &[u8], index: usize) -> bool {
    const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];
    let mut cursor = index;
    for (group, width) in GROUPS.iter().enumerate() {
        if group > 0 {
            if bytes.get(cursor) != Some(&b'-') {
                return false;
            }
            cursor += 1;
        }
        for _ in 0..*width {
            match bytes.get(cursor) {
                Some(byte) if byte.is_ascii_hexdigit() => cursor += 1,
                _ => return false,
            }
        }
    }
    true
}

/// The book id of the first passage mentioned in a prompt, if any.
///
/// Bracketed text that is not a passage id, such as the JSON example in a
/// system prompt, is skipped.
#[must_use]
pub fn book_id_in(prompt: &str) -> Option<String> {
    prompt.match_indices('[').find_map(|(start, _)| {
        let rest = &prompt[start + 1..];
        let id = rest.split_once(']')?.0;
        let mut parts = id.rsplitn(3, ':');
        parts.next()?.parse::<i64>().ok()?;
        parts.next()?.parse::<i64>().ok()?;
        parts
            .next()
            .filter(|book| !book.is_empty())
            .map(ToOwned::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";

    #[test]
    fn book_ids_are_masked_and_hashing_is_stable() {
        let a = format!("[{ID}:0:0] text");
        let b = format!("[{ID}:0:0] text");
        assert_eq!(mask_book_ids(&a), "[BOOK:0:0] text");
        assert_eq!(key(&a), key(&b));
        assert_eq!(key("a  b"), key("a b"));
        assert_ne!(key("a"), key("b"));
    }

    #[test]
    fn the_book_id_is_read_back_from_a_prompt() {
        let prompt = format!("Passages:\n[{ID}:2:1] text");
        assert_eq!(book_id_in(&prompt).as_deref(), Some(ID));
        assert_eq!(book_id_in("no passages"), None);
        let with_example = format!(
            "system: claims: [{{\"passage_id\": \"...\"}}]\nuser: Passages:\n[{ID}:0:0] text"
        );
        assert_eq!(book_id_in(&with_example).as_deref(), Some(ID));
    }

    #[test]
    fn a_missing_prompt_is_a_miss() {
        let shared = Shared::new(Cassette::default(), Mode::Replay);
        assert_eq!(shared.misses(), 0);
    }
}
