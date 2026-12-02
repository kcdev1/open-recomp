//! Text matching shared by search and "is anyone already on this?".
//!
//! People describe the same problem in different words ("faces are black",
//! "characters render dark", "chars go black after boot"), so matching works
//! on normalized terms: lowercase, stopwords dropped, a light stemmer, a small
//! synonym table for recomp vocabulary, typo tolerance, and IDF weighting so
//! rare words ("specular") count more than common ones ("render"). No models,
//! no network; the agent still judges the candidates it gets.

use std::collections::{HashMap, HashSet};

/// Words that carry no meaning in a problem description.
pub const STOPWORDS: &[&str] = &[
    "a",
    "an",
    "the",
    "of",
    "on",
    "in",
    "at",
    "to",
    "for",
    "with",
    "and",
    "or",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "it",
    "its",
    "this",
    "that",
    "these",
    "those",
    "my",
    "i",
    "we",
    "our",
    "you",
    "your",
    "when",
    "while",
    "some",
    "all",
    "very",
    "so",
    "but",
    "not",
    "no",
    "do",
    "does",
    "doing",
    "did",
    "get",
    "gets",
    "got",
    "getting",
    "have",
    "has",
    "had",
    "there",
    "they",
    "them",
    "oh",
    "like",
    "just",
    "go",
    "goes",
    "going",
    "went",
    "still",
    "after",
    "before",
    "then",
    "also",
    "can",
    "cant",
    "can't",
    "will",
    "would",
    "should",
    "could",
    "into",
    "from",
    "by",
    "as",
    "if",
    "any",
    "every",
    "game",
    "games",
    "issue",
    "issues",
    "problem",
    "problems",
    "bug",
    "bugs",
    "help",
    "please",
    "something",
    "thing",
    "things",
    "stuff",
    "seems",
    "seem",
    "kind",
    "sort",
    "really",
    "way",
    "wrong",
    "weird",
    "broken",
    "fix",
    "fixed",
];

/// Synonym groups; every word maps to the first entry of its group. Keys are
/// matched after stemming, so plurals and -ing/-ed forms are covered.
const SYNONYMS: &[&[&str]] = &[
    &["black", "dark", "darken", "blackout", "unlit"],
    &["crash", "segfault", "sigsegv", "abort", "panic", "exception"],
    &["freeze", "hang", "stall", "deadlock", "frozen", "stuck", "softlock", "lockup"],
    &["boot", "startup", "launch", "start", "init", "initialization", "initialisation"],
    &["texture", "tex", "texel"],
    &["shader", "glsl", "hlsl", "spirv"],
    &["render", "draw", "graphic", "visual", "display"],
    &["audio", "sound", "sfx", "music", "crackle", "crackling"],
    &["input", "controller", "gamepad", "joypad", "pad", "joystick"],
    &["flicker", "strobe", "blink", "shimmer"],
    &["slow", "lag", "stutter", "framerate", "fps", "perf", "performance", "slowdown", "hitch"],
    &["save", "savefile", "savegame", "memcard", "memorycard"],
    &["corrupt", "corruption", "garbage", "garble", "glitch", "artifact", "artefact", "noise"],
    &["cutscene", "cinematic", "fmv", "movie"],
    &["character", "char", "npc"],
    &["raytracing", "rt", "raytrace"],
    &["amd", "radeon", "radv"],
    &["nvidia", "geforce"],
    &["vulkan", "vk"],
    &["d3d12", "dx12", "directx12"],
    &["macos", "mac", "osx"],
    &["windows", "win", "win32", "win64"],
    &["missing", "invisible", "disappear", "vanish"],
    &["light", "lighting", "lightmap"],
];

fn canon(w: &str) -> &str {
    for g in SYNONYMS {
        if g.contains(&w) {
            return g[0];
        }
    }
    w
}

fn undouble(s: &str) -> &str {
    let b = s.as_bytes();
    let n = b.len();
    if n >= 3 && b[n - 1] == b[n - 2] && !b"aeiouls".contains(&b[n - 1]) {
        &s[..n - 1]
    } else {
        s
    }
}

/// Light English stemmer: plurals, -ing, -ed.
pub fn stem(w: &str) -> String {
    if !w.is_ascii() || w.len() <= 3 {
        return w.to_string();
    }
    if let Some(b) = w.strip_suffix("ies").filter(|b| b.len() >= 2) {
        return format!("{b}y");
    }
    if let Some(b) = w.strip_suffix("ing").filter(|b| b.len() >= 3) {
        return undouble(b).to_string();
    }
    if let Some(b) = w.strip_suffix("ed").filter(|b| b.len() >= 3) {
        return undouble(b).to_string();
    }
    if let Some(b) = w.strip_suffix("es") {
        if ["s", "x", "z", "ch", "sh"].iter().any(|e| b.ends_with(e)) && b.len() >= 3 {
            return b.to_string();
        }
    }
    if let Some(b) = w.strip_suffix('s') {
        if !b.ends_with('s') && !b.ends_with('u') && !b.ends_with('i') {
            return b.to_string();
        }
    }
    w.to_string()
}

/// Lowercase alphanumeric words (underscores kept, so symbols like `sub_8201a4f0` stay whole).
pub fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

/// Normalized content terms, in order (duplicates kept).
pub fn terms(s: &str) -> Vec<String> {
    tokens(s)
        .into_iter()
        .filter(|w| !STOPWORDS.contains(&w.as_str()))
        .map(|w| {
            let st = stem(&w);
            canon(&st).to_string()
        })
        .collect()
}

/// Distinct normalized terms.
pub fn term_set(s: &str) -> HashSet<String> {
    terms(s).into_iter().collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// How well term `q` matches term `d`: 1.0 exact, 0.7 typo or prefix, 0.0 none.
pub fn closeness(q: &str, d: &str) -> f64 {
    if q == d {
        return 1.0;
    }
    let (lq, ld) = (q.chars().count(), d.chars().count());
    let numeric = |s: &str| s.chars().any(|c| c.is_ascii_digit());
    if numeric(q) || numeric(d) {
        return 0.0; // ids and addresses: exact only
    }
    if lq >= 4 && ld > lq && d.starts_with(q) {
        return 0.7;
    }
    let max = match lq.min(ld) {
        0..=4 => 0,
        5..=8 => 1,
        _ => 2,
    };
    if max > 0 && lq.abs_diff(ld) <= max && edit_distance(q, d) <= max {
        0.7
    } else {
        0.0
    }
}

/// Inverse document frequency over a set of documents.
pub struct Idf {
    df: HashMap<String, usize>,
    n: usize,
}

impl Idf {
    pub fn new<'a>(docs: impl IntoIterator<Item = &'a HashSet<String>>) -> Idf {
        let mut df = HashMap::new();
        let mut n = 0;
        for d in docs {
            n += 1;
            for t in d {
                *df.entry(t.clone()).or_insert(0) += 1;
            }
        }
        Idf { df, n }
    }

    pub fn weight(&self, term: &str) -> f64 {
        let df = self.df.get(term).copied().unwrap_or(0) as f64;
        (1.0 + (self.n as f64 + 1.0) / (df + 1.0)).ln()
    }
}

/// Share of the query's meaning found in the document (0..1), IDF-weighted.
pub fn similarity(query: &HashSet<String>, doc: &HashSet<String>, idf: &Idf) -> f64 {
    let total: f64 = query.iter().map(|t| idf.weight(t)).sum();
    if total == 0.0 {
        return 0.0;
    }
    let hit: f64 = query
        .iter()
        .map(|q| {
            let best = doc.iter().map(|d| closeness(q, d)).fold(0.0, f64::max);
            best * idf.weight(q)
        })
        .sum();
    hit / total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim(q: &str, docs: &[&str]) -> Vec<f64> {
        let sets: Vec<HashSet<String>> = docs.iter().map(|d| term_set(d)).collect();
        let idf = Idf::new(&sets);
        let qs = term_set(q);
        sets.iter().map(|d| similarity(&qs, d, &idf)).collect()
    }

    #[test]
    fn stems() {
        assert_eq!(stem("textures"), "texture");
        assert_eq!(stem("flickering"), "flicker");
        assert_eq!(stem("corrupted"), "corrupt");
        assert_eq!(stem("running"), "run");
        assert_eq!(stem("boxes"), "box");
        assert_eq!(stem("entries"), "entry");
        assert_eq!(stem("status"), "status");
        assert_eq!(stem("glitches"), "glitch");
    }

    #[test]
    fn synonyms_and_typos_match() {
        let docs = [
            "Character faces render black on AMD",
            "Game crashes with a segfault at startup",
            "Audio crackles in menus",
            "Shadows flicker during cutscenes",
        ];
        let s = sim("the screen goes dark on the characters", &docs);
        assert!(s[0] > 0.4 && s[1] < 0.1, "{s:?}");
        let s = sim("it crashes on boot", &docs);
        assert!(s[1] > 0.9, "{s:?}");
        let s = sim("flikering shadows in fmv", &docs); // typo + synonym
        assert!(s[3] > 0.8 && s[0] < 0.1, "{s:?}");
        let s = sim("sound stutters", &docs);
        assert!(s[2] > 0.4 && s[0] < 0.1, "{s:?}");
    }

    #[test]
    fn ids_match_exactly() {
        assert_eq!(closeness("sub_8201a4f0", "sub_8201a4f1"), 0.0);
        assert_eq!(closeness("4d5307e6", "4d5307e6"), 1.0);
    }

    #[test]
    fn rare_words_weigh_more() {
        let docs = ["render specular term black", "render menu", "render font", "render logo"];
        let s = sim("render specular", &docs);
        assert!(s[0] > 0.99 && s[1] < 0.4 && s[0] > 2.5 * s[1], "{s:?}");
    }
}
