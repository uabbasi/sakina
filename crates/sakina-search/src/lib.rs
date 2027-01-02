//! Portable, on-device English sentence vectors from MinishLab potion-base-2M.
//! The model uses a WordPiece vocabulary and normalized sums of static vectors.
#![forbid(unsafe_code)]
use std::{collections::HashMap, sync::LazyLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Keep weak topical coincidences out of ordinary text results.
pub const MIN_SIMILARITY: f32 = 0.30;

#[used]
static LICENSE: &str = include_str!("../MODEL-LICENSE");
const DATA: &[u8] = include_bytes!("../potion.bin");
static VOCAB: LazyLock<HashMap<&str, usize>> = LazyLock::new(|| {
    include_str!("../vocab.txt")
        .lines()
        .enumerate()
        .map(|(i, token)| (token, i))
        .collect()
});

/// Plain words only. Keep vocabulary order as the tie-breaker for a prefix.
pub fn complete_word(prefix: &str) -> Option<&'static str> {
    static WORDS: LazyLock<Vec<(usize, &str)>> = LazyLock::new(|| {
        let mut words: Vec<_> = include_str!("../vocab.txt")
            .lines()
            .enumerate()
            .filter(|(_, w)| w.bytes().all(|c| c.is_ascii_lowercase()))
            .collect();
        words.sort_unstable_by_key(|&(_, w)| w);
        words
    });
    if prefix.len() < 3 {
        return None;
    }
    let first = WORDS.partition_point(|&(_, w)| w < prefix);
    if WORDS.get(first)?.1 == prefix {
        return None;
    }
    WORDS[first..]
        .iter()
        .take_while(|(_, w)| w.starts_with(prefix))
        .min_by_key(|(rank, _)| rank)
        .map(|&(_, word)| word)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Vector([f32; 64]);

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Vector {
    pub fn query(text: &str) -> Option<Vector> {
        if text.len() > 1024 || sakina_camel::classify(text) == sakina_camel::Privacy::Restricted {
            return None;
        }
        Self::encode(text)
    }

    pub fn note(path: &str, body: &str) -> Option<Vector> {
        if sakina_camel::agent::note_privacy(path, body) == sakina_camel::Privacy::Restricted {
            return None;
        }
        let name = path
            .rsplit('/')
            .next()?
            .rsplit_once('.')
            .map_or(path, |(name, _)| name);
        // Bound first-use latency for long documents. Text search still covers the full file.
        let excerpt = &body[..body.floor_char_boundary(4096)];
        Self::encode(&format!("{name} {excerpt}"))
    }

    fn encode(text: &str) -> Option<Vector> {
        let mut sum = [0.; 64];
        let plain: String = text
            .to_lowercase()
            .nfd()
            .filter(|&c| !is_combining_mark(c))
            .collect();
        let mut pieces = Vec::new();
        for word in plain
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && w.len() <= 100)
        {
            let mut rest = word;
            pieces.clear();
            while !rest.is_empty() {
                let key = if rest == word {
                    std::borrow::Cow::Borrowed(rest)
                } else {
                    std::borrow::Cow::Owned(format!("##{rest}"))
                };
                let prefix = key.len() - rest.len();
                let Some((len, id)) = key
                    .char_indices()
                    .map(|(i, c)| i + c.len_utf8())
                    .rev()
                    .take_while(|&end| end > prefix)
                    .find_map(|end| VOCAB.get(&key[..end]).map(|&i| (end - prefix, i)))
                else {
                    pieces.clear();
                    break;
                };
                pieces.push(id);
                rest = &rest[len..];
            }
            for &id in &pieces {
                let row = &DATA[id * 68..][..68];
                let scale = f32::from_le_bytes(row[..4].try_into().unwrap());
                for (x, &n) in sum.iter_mut().zip(&row[4..]) {
                    *x += (n as i8) as f32 * scale;
                }
            }
        }
        let norm = sum.iter().map(|x| x * x).sum::<f32>().sqrt();
        (norm > 0.).then(|| Vector(sum.map(|x| x / norm)))
    }

    pub fn similarity(&self, other: &Vector) -> f32 {
        self.0.iter().zip(&other.0).map(|(a, b)| a * b).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paraphrases_beat_unrelated_text() {
        assert_eq!(DATA.len(), VOCAB.len() * 68);
        assert!(Vector::encode("...").is_none());
        for (question, answer, other) in [
            (
                "automobile maintenance",
                "car repair and oil change",
                "tomato salad",
            ),
            (
                "when is the flight",
                "airplane departure time",
                "send the invoice",
            ),
            (
                "physician appointment",
                "visit the doctor",
                "catch the train",
            ),
        ] {
            let q = Vector::encode(question).unwrap();
            let score = |s| q.similarity(&Vector::encode(s).unwrap());
            assert!(score(question) > 0.999);
            assert!(score(answer) > score(other), "{question}");
        }
    }

    #[test]
    fn complete_word_handles_length_exact_and_missing_prefixes() {
        assert_eq!(complete_word(""), None);
        assert_eq!(complete_word("ca"), None);
        assert_eq!(complete_word("cat"), None); // exact vocabulary match
        assert_eq!(complete_word("zzzzqqq"), None);
        assert_eq!(complete_word("123"), None);
        let suggestion = complete_word("compu").unwrap();
        assert!(suggestion.starts_with("compu") && suggestion != "compu");
        assert!(suggestion.bytes().all(|b| b.is_ascii_lowercase()));
    }
}
