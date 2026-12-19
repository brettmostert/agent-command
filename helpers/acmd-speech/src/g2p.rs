//! Pure-Rust American English grapheme-to-phoneme (G2P) converter for Kokoro-82M.
//!
//! Uses the MIT-licensed Misaki American English lexicons (`us_gold.json` and
//! `us_silver.json`), with pure-Rust text normalization (numbers, decimals,
//! currency, ordinals, versions, camelCase/snake_case), inflectional morphology,
//! acronym spelling, and an English letter-to-sound fallback — zero GPL dependencies.

use crate::core::SpeechError;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const MAX_TOKENS: usize = 510;

/// Misaki-backed American English G2P lexicon.
pub struct G2p {
    gold: HashMap<String, String>,
    silver: HashMap<String, String>,
}

impl G2p {
    /// Loads `us_gold.json` and `us_silver.json` from `dir`.
    pub fn load(dir: &Path) -> Result<Self, SpeechError> {
        let gold = load_lexicon(&dir.join("us_gold.json"))?;
        let silver = load_lexicon(&dir.join("us_silver.json"))?;
        Ok(Self { gold, silver })
    }

    #[cfg(test)]
    pub fn from_maps(gold: HashMap<String, String>, silver: HashMap<String, String>) -> Self {
        Self { gold, silver }
    }

    /// Converts English text to a Kokoro-82M IPA phoneme string.
    pub fn phonemize(&self, text: &str) -> String {
        let tokens = tokenize_text(text);
        let mut out = String::new();
        for tok in tokens {
            match tok {
                Token::Word(w) => {
                    let ph = self.word_phonemes(&w);
                    if !ph.is_empty() {
                        if !out.is_empty() && !out.ends_with([' ', '(', '“', '"']) {
                            out.push(' ');
                        }
                        out.push_str(&ph);
                    }
                }
                Token::Punct(p) => {
                    out.push(p);
                }
            }
        }
        out.trim().to_string()
    }

    /// Converts English text directly into Kokoro-82M token IDs bracketed with `[0, ..., 0]`.
    pub fn tokenize(&self, text: &str) -> Vec<i64> {
        let phonemes = self.phonemize(text);
        encode_phonemes(&phonemes)
    }

    fn lookup_exact(&self, word: &str) -> Option<&str> {
        if let Some(v) = self.gold.get(word) {
            return Some(v.as_str());
        }
        let lower = word.to_ascii_lowercase();
        if let Some(v) = self.gold.get(&lower) {
            return Some(v.as_str());
        }
        if let Some(v) = self.silver.get(word) {
            return Some(v.as_str());
        }
        if let Some(v) = self.silver.get(&lower) {
            return Some(v.as_str());
        }
        None
    }

    fn word_phonemes(&self, word: &str) -> String {
        if word.is_empty() {
            return String::new();
        }
        // Normalize curly apostrophe to ASCII.
        let clean = word.replace('\u{2019}', "'");

        // Direct dictionary hit (handles exact case + lowercase + contractions).
        if let Some(ph) = self.lookup_exact(&clean) {
            return ph.to_string();
        }

        // Numbers, ordinals, currency, percentages, versions.
        if let Some(spoken) = expand_number_word(&clean) {
            return self.phonemize(&spoken);
        }

        // Hyphenated words: look up parts individually.
        if clean.contains('-') {
            let parts: Vec<String> = clean
                .split('-')
                .filter(|p| !p.is_empty())
                .map(|p| self.word_phonemes(p))
                .filter(|p| !p.is_empty())
                .collect();
            if !parts.is_empty() {
                return parts.join(" ");
            }
        }

        // Possessive / contraction "'s"
        if let Some(stem) = clean
            .strip_suffix("'s")
            .or_else(|| clean.strip_suffix("'S"))
        {
            if !stem.is_empty() {
                let base = self.word_phonemes(stem);
                return append_s_phoneme(&base);
            }
        }

        // Split camelCase / PascalCase / snake_case / alpha+digits (e.g., "ConPTY", "acmd2", "v1").
        let subwords = split_identifier(&clean);
        if subwords.len() > 1 {
            let parts: Vec<String> = subwords
                .into_iter()
                .map(|p| self.word_phonemes(&p))
                .filter(|p| !p.is_empty())
                .collect();
            if !parts.is_empty() {
                return parts.join(" ");
            }
        }

        // Inflectional & derivational morphology fallback on lowercase stem.
        let lower = clean.to_ascii_lowercase();
        if let Some(ph) = self.morphology_lookup(&lower) {
            return ph;
        }

        // Short ALL-CAPS initialisms (e.g. "API", "CLI", "PR", "CI", "PTY", "URL", "HTTP", "SSH").
        if is_acronym(&clean) {
            return self.spell_letters(&clean);
        }

        // Final fallback: pure-Rust English letter-to-sound rules.
        lts_english(&lower)
    }

    fn morphology_lookup(&self, lower: &str) -> Option<String> {
        // Plural / 3rd-person -s / -es / -ies
        if let Some(stem) = lower.strip_suffix("ies") {
            if stem.len() >= 2 {
                let cand = format!("{stem}y");
                if let Some(ph) = self.lookup_exact(&cand) {
                    return Some(format!("{ph}z"));
                }
            }
        }
        if let Some(stem) = lower.strip_suffix("es") {
            if stem.len() >= 2 {
                if let Some(ph) = self.lookup_exact(stem) {
                    return Some(append_s_phoneme(ph));
                }
            }
        }
        if let Some(stem) = lower.strip_suffix('s') {
            if stem.len() >= 2 && !lower.ends_with("ss") {
                if let Some(ph) = self.lookup_exact(stem) {
                    return Some(append_s_phoneme(ph));
                }
            }
        }

        // Past tense -ed / -ied / -d
        if let Some(stem) = lower.strip_suffix("ied") {
            if stem.len() >= 2 {
                if let Some(ph) = self.lookup_exact(&format!("{stem}y")) {
                    return Some(format!("{ph}d"));
                }
            }
        }
        if let Some(stem) = lower.strip_suffix("ed") {
            if stem.len() >= 2 {
                for cand in [stem.to_string(), format!("{stem}e"), undouble(stem)] {
                    if let Some(ph) = self.lookup_exact(&cand) {
                        return Some(append_ed_phoneme(ph));
                    }
                }
            }
        }

        // Progressive -ing
        if let Some(stem) = lower.strip_suffix("ing") {
            if stem.len() >= 2 {
                for cand in [stem.to_string(), format!("{stem}e"), undouble(stem)] {
                    if let Some(ph) = self.lookup_exact(&cand) {
                        return Some(format!("{ph}ɪŋ"));
                    }
                }
            }
        }

        // Common productive suffixes
        for (suf, suf_ph) in [
            ("ly", "li"),
            ("ness", "nəs"),
            ("ment", "mənt"),
            ("less", "ləs"),
            ("ful", "fʊl"),
            ("able", "əbᵊl"),
            ("ible", "əbᵊl"),
            ("er", "əɹ"),
            ("est", "əst"),
        ] {
            if let Some(stem) = lower.strip_suffix(suf) {
                if stem.len() >= 3 {
                    for cand in [stem.to_string(), format!("{stem}e")] {
                        if let Some(ph) = self.lookup_exact(&cand) {
                            return Some(format!("{ph}{suf_ph}"));
                        }
                    }
                }
            }
        }

        // Common productive prefixes
        for (pre, pre_ph) in [
            ("un", "ˌʌn"),
            ("re", "ɹˌi"),
            ("pre", "pɹˌi"),
            ("non", "nˌɑn"),
            ("sub", "sˌʌb"),
            ("auto", "ˌɔɾO"),
            ("multi", "mˌʌlti"),
            ("mis", "mˌɪs"),
            ("over", "ˌOvəɹ"),
        ] {
            if let Some(rest) = lower.strip_prefix(pre) {
                if rest.len() >= 3 {
                    if let Some(ph) = self.lookup_exact(rest) {
                        return Some(format!("{pre_ph}{ph}"));
                    }
                }
            }
        }

        None
    }

    fn spell_letters(&self, word: &str) -> String {
        word.chars()
            .filter_map(|c| {
                let u = c.to_ascii_uppercase();
                match u {
                    'A' => Some("ˈA"),
                    'B' => Some("bˈi"),
                    'C' => Some("sˈi"),
                    'D' => Some("dˈi"),
                    'E' => Some("ˈi"),
                    'F' => Some("ˈɛf"),
                    'G' => Some("ʤˈi"),
                    'H' => Some("ˈAʧ"),
                    'I' => Some("ˈI"),
                    'J' => Some("ʤˈA"),
                    'K' => Some("kˈA"),
                    'L' => Some("ˈɛl"),
                    'M' => Some("ˈɛm"),
                    'N' => Some("ˈɛn"),
                    'O' => Some("ˈO"),
                    'P' => Some("pˈi"),
                    'Q' => Some("kjˈu"),
                    'R' => Some("ˈɑɹ"),
                    'S' => Some("ˈɛs"),
                    'T' => Some("tˈi"),
                    'U' => Some("jˈu"),
                    'V' => Some("vˈi"),
                    'W' => Some("dˈʌbᵊlju"),
                    'X' => Some("ˈɛks"),
                    'Y' => Some("wˈI"),
                    'Z' => Some("zˈi"),
                    '0'..='9' => self.lookup_exact(digit_word(u)),
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn load_lexicon(path: &Path) -> Result<HashMap<String, String>, SpeechError> {
    let raw = fs::read_to_string(path).map_err(|e| {
        SpeechError::Runtime(format!("can't read G2P lexicon {}: {e}", path.display()))
    })?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| {
        SpeechError::Runtime(format!("invalid G2P lexicon {}: {e}", path.display()))
    })?;
    let obj = val
        .as_object()
        .ok_or_else(|| SpeechError::Runtime(format!("{} is not a JSON object", path.display())))?;
    let mut map = HashMap::with_capacity(obj.len());
    for (k, v) in obj {
        let ph = match v {
            Value::String(s) => Some(s.as_str()),
            Value::Object(m) => m
                .get("DEFAULT")
                .and_then(Value::as_str)
                .or_else(|| m.values().find_map(Value::as_str)),
            _ => None,
        };
        if let Some(s) = ph {
            if !s.is_empty() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }
    Ok(map)
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Punct(char),
}

fn tokenize_text(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let prev_alnum = !cur.is_empty();
        let next_alnum = chars.get(i + 1).is_some_and(|n| n.is_alphanumeric());

        if c.is_alphanumeric()
            || c == '_'
            || (matches!(c, '\'' | '\u{2019}') && (prev_alnum || next_alnum))
            || (c == '-' && prev_alnum && next_alnum)
            || (c == '.'
                && cur.chars().all(|ch| {
                    ch.is_ascii_digit() || ch == '.' || ch == 'v' || ch == 'V' || ch == '$'
                })
                && prev_alnum
                && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()))
            || (c == '$' && next_alnum)
            || (c == '%' && prev_alnum && cur.chars().all(|ch| ch.is_ascii_digit() || ch == '.'))
        {
            cur.push(c);
        } else {
            if !cur.is_empty() {
                out.push(Token::Word(std::mem::take(&mut cur)));
            }
            match c {
                ';' | ':' | ',' | '.' | '!' | '?' | '—' | '…' | '(' | ')' | '“' | '”' | '"' =>
                {
                    out.push(Token::Punct(c));
                }
                '&' => out.push(Token::Word("and".to_string())),
                '+' => out.push(Token::Word("plus".to_string())),
                '@' => out.push(Token::Word("at".to_string())),
                '/' if out.last().is_some_and(|t| matches!(t, Token::Word(_))) && next_alnum => {
                    // Treat slash between words as a gentle break.
                    out.push(Token::Word("slash".to_string()));
                }
                _ => {}
            }
        }
        i += 1;
    }
    if !cur.is_empty() {
        out.push(Token::Word(cur));
    }
    out
}

fn undouble(s: &str) -> String {
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[bytes.len() - 1] == bytes[bytes.len() - 2] {
        s[..bytes.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn append_s_phoneme(base: &str) -> String {
    let last = base.chars().last().unwrap_or(' ');
    match last {
        's' | 'z' | 'ʃ' | 'ʒ' | 'ʧ' | 'ʤ' => format!("{base}ɪz"),
        'p' | 't' | 'k' | 'f' | 'θ' => format!("{base}s"),
        _ => format!("{base}z"),
    }
}

fn append_ed_phoneme(base: &str) -> String {
    let last = base.chars().last().unwrap_or(' ');
    match last {
        't' | 'd' | 'ɾ' => format!("{base}ɪd"),
        'p' | 'k' | 'f' | 's' | 'ʃ' | 'ʧ' | 'θ' => format!("{base}t"),
        _ => format!("{base}d"),
    }
}

fn is_acronym(w: &str) -> bool {
    let len = w.len();
    (2..=5).contains(&len) && w.bytes().all(|b| b.is_ascii_uppercase())
}

fn split_identifier(w: &str) -> Vec<String> {
    if w.contains('_') {
        return w
            .split('_')
            .filter(|p| !p.is_empty())
            .flat_map(split_identifier)
            .collect();
    }
    let chars: Vec<char> = w.chars().collect();
    if chars.len() <= 1 {
        return vec![w.to_string()];
    }
    let mut parts = Vec::new();
    let mut cur = String::new();
    for i in 0..chars.len() {
        let c = chars[i];
        let prev = if i > 0 { Some(chars[i - 1]) } else { None };
        let next = chars.get(i + 1).copied();
        let boundary = match prev {
            Some(p) => {
                (p.is_ascii_lowercase() && c.is_ascii_uppercase())
                    || (p.is_ascii_uppercase()
                        && c.is_ascii_uppercase()
                        && next.is_some_and(|n| n.is_ascii_lowercase()))
                    || (p.is_ascii_alphabetic() && c.is_ascii_digit())
                    || (p.is_ascii_digit() && c.is_ascii_alphabetic())
            }
            None => false,
        };
        if boundary && !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

fn digit_word(c: char) -> &'static str {
    match c {
        '0' => "zero",
        '1' => "one",
        '2' => "two",
        '3' => "three",
        '4' => "four",
        '5' => "five",
        '6' => "six",
        '7' => "seven",
        '8' => "eight",
        '9' => "nine",
        _ => "",
    }
}

fn expand_number_word(w: &str) -> Option<String> {
    // Version string like v0.134.0
    if let Some(rest) = w.strip_prefix('v').or_else(|| w.strip_prefix('V')) {
        if rest.contains('.') && rest.chars().all(|c| c.is_ascii_digit() || c == '.') {
            let parts: Vec<String> = rest
                .split('.')
                .map(|p| number_to_words(p.parse::<u64>().unwrap_or(0)))
                .collect();
            return Some(format!("version {}", parts.join(" point ")));
        }
    }
    // Currency like $42 or $3.50
    if let Some(rest) = w.strip_prefix('$') {
        if let Some(n) = expand_plain_number(rest) {
            return Some(format!("{n} dollars"));
        }
    }
    // Percentage like 85% or 85.8%
    if let Some(rest) = w.strip_suffix('%') {
        if let Some(n) = expand_plain_number(rest) {
            return Some(format!("{n} percent"));
        }
    }
    // Ordinals like 1st, 2nd, 3rd, 4th
    for suf in ["st", "nd", "rd", "th"] {
        if let Some(rest) = w.strip_suffix(suf) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = rest.parse::<u64>() {
                    return Some(ordinal_to_words(n));
                }
            }
        }
    }
    expand_plain_number(w)
}

fn expand_plain_number(s: &str) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    if s.contains('.') {
        let parts: Vec<&str> = s.split('.').collect();
        if parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            if parts.len() == 2 {
                let int_part = number_to_words(parts[0].parse::<u64>().ok()?);
                let frac_part: Vec<&str> = parts[1].chars().map(digit_word).collect();
                return Some(format!("{int_part} point {}", frac_part.join(" ")));
            }
            let spoken: Vec<String> = parts
                .iter()
                .map(|p| number_to_words(p.parse::<u64>().unwrap_or(0)))
                .collect();
            return Some(spoken.join(" point "));
        }
        return None;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        let n = s.parse::<u64>().ok()?;
        return Some(number_to_words(n));
    }
    None
}

fn number_to_words(n: u64) -> String {
    const ONES: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = [
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    if n < 20 {
        return ONES[n as usize].to_string();
    }
    if n < 100 {
        let t = TENS[(n / 10) as usize];
        let o = n % 10;
        return if o == 0 {
            t.to_string()
        } else {
            format!("{t} {}", ONES[o as usize])
        };
    }
    if n < 1000 {
        let h = ONES[(n / 100) as usize];
        let r = n % 100;
        return if r == 0 {
            format!("{h} hundred")
        } else {
            format!("{h} hundred {}", number_to_words(r))
        };
    }
    if n < 1_000_000 {
        let th = number_to_words(n / 1000);
        let r = n % 1000;
        return if r == 0 {
            format!("{th} thousand")
        } else {
            format!("{th} thousand {}", number_to_words(r))
        };
    }
    if n < 1_000_000_000 {
        let m = number_to_words(n / 1_000_000);
        let r = n % 1_000_000;
        return if r == 0 {
            format!("{m} million")
        } else {
            format!("{m} million {}", number_to_words(r))
        };
    }
    n.to_string()
        .chars()
        .map(digit_word)
        .collect::<Vec<_>>()
        .join(" ")
}

fn ordinal_to_words(n: u64) -> String {
    match n {
        1 => "first".into(),
        2 => "second".into(),
        3 => "third".into(),
        5 => "fifth".into(),
        8 => "eighth".into(),
        9 => "ninth".into(),
        12 => "twelfth".into(),
        _ => {
            let base = number_to_words(n);
            if let Some(stem) = base.strip_suffix('y') {
                format!("{stem}ieth")
            } else if let Some(stem) = base.strip_suffix('e') {
                format!("{stem}th")
            } else {
                format!("{base}th")
            }
        }
    }
}

fn push_vowel(out: &mut String, stressed: &mut bool, ph: &str) {
    if !*stressed {
        out.push('ˈ');
        *stressed = true;
    }
    out.push_str(ph);
}

/// Simple, clean English letter-to-sound rules for rare out-of-vocabulary words
/// (technical terms, usernames, newly coined names).
fn lts_english(word: &str) -> String {
    let b = word.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut stressed = false;
    while i < b.len() {
        let rest = &b[i..];

        if rest.starts_with(b"tion") {
            out.push_str("ʃən");
            i += 4;
        } else if rest.starts_with(b"sion") {
            out.push_str("ʒən");
            i += 4;
        } else if rest.starts_with(b"igh") {
            push_vowel(&mut out, &mut stressed, "I");
            i += 3;
        } else if rest.starts_with(b"ch") {
            out.push('ʧ');
            i += 2;
        } else if rest.starts_with(b"sh") {
            out.push('ʃ');
            i += 2;
        } else if rest.starts_with(b"th") {
            out.push('θ');
            i += 2;
        } else if rest.starts_with(b"ph") {
            out.push('f');
            i += 2;
        } else if rest.starts_with(b"wh") {
            out.push('w');
            i += 2;
        } else if rest.starts_with(b"ng") {
            out.push('ŋ');
            i += 2;
        } else if rest.starts_with(b"ck") {
            out.push('k');
            i += 2;
        } else if rest.starts_with(b"qu") {
            out.push_str("kw");
            i += 2;
        } else if rest.starts_with(b"ee") || rest.starts_with(b"ea") {
            push_vowel(&mut out, &mut stressed, "i");
            i += 2;
        } else if rest.starts_with(b"oo") {
            push_vowel(&mut out, &mut stressed, "u");
            i += 2;
        } else if rest.starts_with(b"ou") || rest.starts_with(b"ow") {
            push_vowel(&mut out, &mut stressed, "W");
            i += 2;
        } else if rest.starts_with(b"ai") || rest.starts_with(b"ay") {
            push_vowel(&mut out, &mut stressed, "A");
            i += 2;
        } else if rest.starts_with(b"oi") || rest.starts_with(b"oy") {
            push_vowel(&mut out, &mut stressed, "Y");
            i += 2;
        } else if rest.starts_with(b"oa") {
            push_vowel(&mut out, &mut stressed, "O");
            i += 2;
        } else if rest.starts_with(b"au") || rest.starts_with(b"aw") {
            push_vowel(&mut out, &mut stressed, "ɔ");
            i += 2;
        } else if rest.starts_with(b"er") || rest.starts_with(b"ir") || rest.starts_with(b"ur") {
            push_vowel(&mut out, &mut stressed, "ɜɹ");
            i += 2;
        } else if rest.starts_with(b"ar") {
            push_vowel(&mut out, &mut stressed, "ɑɹ");
            i += 2;
        } else if rest.starts_with(b"or") {
            push_vowel(&mut out, &mut stressed, "ɔɹ");
            i += 2;
        } else {
            let c = b[i];
            let next = b.get(i + 1).copied();
            match c {
                b'a' => push_vowel(&mut out, &mut stressed, "æ"),
                b'e' => {
                    // Silent trailing e when word has another vowel
                    if i + 1 == b.len() && stressed {
                        // skip silent final e
                    } else {
                        push_vowel(&mut out, &mut stressed, "ɛ");
                    }
                }
                b'i' => push_vowel(&mut out, &mut stressed, "ɪ"),
                b'o' => push_vowel(&mut out, &mut stressed, "ɑ"),
                b'u' => push_vowel(&mut out, &mut stressed, "ʌ"),
                b'y' => {
                    if i == 0 {
                        out.push('j');
                    } else {
                        push_vowel(&mut out, &mut stressed, "i");
                    }
                }
                b'b' => out.push('b'),
                b'c' => {
                    if matches!(next, Some(b'e' | b'i' | b'y')) {
                        out.push('s');
                    } else {
                        out.push('k');
                    }
                }
                b'd' => out.push('d'),
                b'f' => out.push('f'),
                b'g' => out.push('ɡ'),
                b'h' => out.push('h'),
                b'j' => out.push('ʤ'),
                b'k' => out.push('k'),
                b'l' => out.push('l'),
                b'm' => out.push('m'),
                b'n' => out.push('n'),
                b'p' => out.push('p'),
                b'q' => out.push('k'),
                b'r' => out.push('ɹ'),
                b's' => out.push('s'),
                b't' => out.push('t'),
                b'v' => out.push('v'),
                b'w' => out.push('w'),
                b'x' => out.push_str("ks"),
                b'z' => out.push('z'),
                _ => {}
            }
            i += 1;
        }
    }
    out
}

/// Maps a Kokoro-82M IPA phoneme string into `[0, ...ids..., 0]` using the
/// exact Kokoro-82M v1.0 vocabulary (capped at `MAX_TOKENS` inner tokens).
pub fn encode_phonemes(phonemes: &str) -> Vec<i64> {
    let mut ids = Vec::with_capacity(phonemes.chars().count().min(MAX_TOKENS) + 2);
    ids.push(0);
    for ch in phonemes.chars() {
        if ids.len() > MAX_TOKENS {
            break;
        }
        if let Some(id) = vocab_id(ch) {
            ids.push(id);
        }
    }
    ids.push(0);
    ids
}

/// Exact Kokoro-82M v1.0 phoneme vocabulary from `tokenizer.json`.
pub fn vocab_id(ch: char) -> Option<i64> {
    Some(match ch {
        '$' => 0,
        ';' => 1,
        ':' => 2,
        ',' => 3,
        '.' => 4,
        '!' => 5,
        '?' => 6,
        '—' => 9,
        '…' => 10,
        '"' => 11,
        '(' => 12,
        ')' => 13,
        '“' => 14,
        '”' => 15,
        ' ' => 16,
        '\u{0303}' => 17,
        'ʣ' => 18,
        'ʥ' => 19,
        'ʦ' => 20,
        'ʨ' => 21,
        'ᵝ' => 22,
        'ꭧ' => 23,
        'A' => 24,
        'I' => 25,
        'O' => 31,
        'Q' => 33,
        'S' => 35,
        'T' => 36,
        'W' => 39,
        'Y' => 41,
        'ᵊ' => 42,
        'a' => 43,
        'b' => 44,
        'c' => 45,
        'd' => 46,
        'e' => 47,
        'f' => 48,
        'h' => 50,
        'i' => 51,
        'j' => 52,
        'k' => 53,
        'l' => 54,
        'm' => 55,
        'n' => 56,
        'o' => 57,
        'p' => 58,
        'q' => 59,
        'r' => 60,
        's' => 61,
        't' => 62,
        'u' => 63,
        'v' => 64,
        'w' => 65,
        'x' => 66,
        'y' => 67,
        'z' => 68,
        'ɑ' => 69,
        'ɐ' => 70,
        'ɒ' => 71,
        'æ' => 72,
        'β' => 75,
        'ɔ' => 76,
        'ɕ' => 77,
        'ç' => 78,
        'ɖ' => 80,
        'ð' => 81,
        'ʤ' => 82,
        'ə' => 83,
        'ɚ' => 85,
        'ɛ' => 86,
        'ɜ' => 87,
        'ɟ' => 90,
        'ɡ' => 92,
        'ɥ' => 99,
        'ɨ' => 101,
        'ɪ' => 102,
        'ʝ' => 103,
        'ɯ' => 110,
        'ɰ' => 111,
        'ŋ' => 112,
        'ɳ' => 113,
        'ɲ' => 114,
        'ɴ' => 115,
        'ø' => 116,
        'ɸ' => 118,
        'θ' => 119,
        'œ' => 120,
        'ɹ' => 123,
        'ɾ' => 125,
        'ɻ' => 126,
        'ʁ' => 128,
        'ɽ' => 129,
        'ʂ' => 130,
        'ʃ' => 131,
        'ʈ' => 132,
        'ʧ' => 133,
        'ʊ' => 135,
        'ʋ' => 136,
        'ʌ' => 138,
        'ɣ' => 139,
        'ɤ' => 140,
        'χ' => 142,
        'ʎ' => 143,
        'ʒ' => 147,
        'ʔ' => 148,
        'ˈ' => 156,
        'ˌ' => 157,
        'ː' => 158,
        'ʰ' => 162,
        'ʲ' => 164,
        '↓' => 169,
        '→' => 171,
        '↗' => 172,
        '↘' => 173,
        'ᵻ' => 177,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_g2p() -> G2p {
        let mut gold = HashMap::new();
        gold.insert("hello".into(), "həlˈO".into());
        gold.insert("world".into(), "wˈɜɹld".into());
        gold.insert("build".into(), "bˈɪld".into());
        gold.insert("version".into(), "vˈɜɹʒən".into());
        gold.insert("point".into(), "pˈYnt".into());
        gold.insert("zero".into(), "zˈɪɹO".into());
        gold.insert("one".into(), "wˈʌn".into());
        gold.insert("two".into(), "tˈu".into());
        gold.insert("percent".into(), "pəɹsˈɛnt".into());
        gold.insert("eighty".into(), "ˈAɾi".into());
        gold.insert("five".into(), "fˈIv".into());
        G2p::from_maps(gold, HashMap::new())
    }

    #[test]
    fn lexicon_and_morphology() {
        let g = test_g2p();
        assert_eq!(g.phonemize("Hello, world!"), "həlˈO, wˈɜɹld!");
        assert_eq!(g.phonemize("builds"), "bˈɪldz");
        assert_eq!(g.phonemize("building"), "bˈɪldɪŋ");
    }

    #[test]
    fn numbers_versions_and_acronyms() {
        let g = test_g2p();
        let ver = g.phonemize("v0.1.2");
        assert!(ver.contains("vˈɜɹʒən"));
        assert!(ver.contains("pˈYnt"));

        let pct = g.phonemize("85%");
        assert!(pct.contains("pəɹsˈɛnt"));

        let acr = g.phonemize("API");
        assert_eq!(acr, "ˈA pˈi ˈI");
    }

    #[test]
    fn camel_and_snake_case() {
        let g = test_g2p();
        let ph = g.phonemize("hello_world");
        assert_eq!(ph, "həlˈO wˈɜɹld");

        let camel = g.phonemize("helloWorld");
        assert_eq!(camel, "həlˈO wˈɜɹld");
    }

    #[test]
    fn encode_phonemes_brackets_and_caps() {
        let ids = encode_phonemes("həlˈO!");
        assert_eq!(ids.first(), Some(&0));
        assert_eq!(ids.last(), Some(&0));
        assert_eq!(ids.len(), 8);

        let long = "a".repeat(600);
        let capped = encode_phonemes(&long);
        assert_eq!(capped.len(), MAX_TOKENS + 2);
    }
}
