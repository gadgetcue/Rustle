//! What each song is playing as (its codec and bitrate), noted where its stream is
//! picked, for the player to say.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

static NOTED: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

/// Far more than a session's songs; past it, the notes start over.
const MOST: usize = 2000;

pub fn note(id: &str, label: String) {
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    if noted.len() >= MOST {
        noted.clear();
    }
    noted.insert(id.to_owned(), label);
}

/// A lossy stream's label: "AAC 256 kbps", or just the codec when the rate isn't known.
pub fn note_stream(id: &str, opus: bool, bits_per_second: u64) {
    let codec = if opus { "Opus" } else { "AAC" };
    let kbps = (bits_per_second + 500) / 1000;
    note(id, if kbps == 0 { codec.to_owned() } else { format!("{codec} {kbps} kbps") });
}

pub fn of(id: &str) -> Option<String> {
    NOTED.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_is_named_by_its_codec_and_rate() {
        note_stream("quality-test-a", false, 255_800);
        note_stream("quality-test-b", true, 0);
        assert_eq!(of("quality-test-a").as_deref(), Some("AAC 256 kbps"));
        assert_eq!(of("quality-test-b").as_deref(), Some("Opus"));
        assert_eq!(of("quality-test-c"), None);
    }
}
