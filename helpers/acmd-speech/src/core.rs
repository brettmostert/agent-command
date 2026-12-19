//! Pure speech-service logic: voice specs & blending, text splitting,
//! JSON wire protocol, PCM/WAV encoding, and binary stream framing.

use serde::Deserialize;
use std::fmt;

pub const SAMPLE_RATE: u32 = 24_000;

/// One voice of a blend and its normalized weight (weights sum to 1.0).
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceWeight {
    pub name: String,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeechError {
    BadVoice(String),
    BadRequest(String),
    Runtime(String),
}

impl fmt::Display for SpeechError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpeechError::BadVoice(s) | SpeechError::BadRequest(s) | SpeechError::Runtime(s) => {
                f.write_str(s)
            }
        }
    }
}

impl std::error::Error for SpeechError {}

/// Parses a voice SPEC: a single voice name or a weighted blend such as
/// `"af_heart:0.6,af_bella:0.4"` (weights are normalized; an omitted weight is 1).
pub fn parse_voice(spec: &str) -> Result<Vec<VoiceWeight>, SpeechError> {
    let mut raw: Vec<(String, f32)> = Vec::new();
    for part in spec.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let (name_raw, weight_raw) = match p.split_once(':') {
            Some((n, w)) => (n.trim(), Some(w.trim())),
            None => (p, None),
        };
        if name_raw.is_empty()
            || !name_raw
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(SpeechError::BadVoice(format!(
                "bad voice name \"{name_raw}\""
            )));
        }
        let w = match weight_raw {
            Some(ws) => {
                let v: f32 = ws.parse().map_err(|_| {
                    SpeechError::BadVoice(format!("bad weight for {name_raw}: \"{ws}\""))
                })?;
                if !v.is_finite() || v < 0.0 {
                    return Err(SpeechError::BadVoice(format!(
                        "bad weight for {name_raw}: \"{ws}\""
                    )));
                }
                v
            }
            None => 1.0,
        };
        raw.push((name_raw.to_string(), w));
    }
    if raw.is_empty() {
        return Err(SpeechError::BadVoice("no voice given".to_string()));
    }
    let total: f32 = raw.iter().map(|(_, w)| *w).sum();
    if total <= 0.0 {
        return Err(SpeechError::BadVoice(
            "voice weights must add up to more than 0".to_string(),
        ));
    }
    Ok(raw
        .into_iter()
        .map(|(name, w)| VoiceWeight {
            name,
            weight: w / total,
        })
        .collect())
}

/// Only American English voices are supported by the bundled Misaki dictionaries.
pub fn check_available(voices: &[VoiceWeight]) -> Result<(), SpeechError> {
    for v in voices {
        if !v.name.starts_with("af_") && !v.name.starts_with("am_") {
            return Err(SpeechError::BadVoice(format!(
                "can't use voice {}: only American English voices (af_, am_) are available",
                v.name
            )));
        }
    }
    Ok(())
}

/// Canonical display name for a single voice or deterministic blend name.
pub fn voice_name(voices: &[VoiceWeight]) -> String {
    if voices.len() == 1 {
        return voices[0].name.clone();
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in voices {
        let s = format!("{}:{},", v.name, v.weight);
        for b in s.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    let prefix: String = voices[0].name.chars().take(3).collect();
    format!("{prefix}acmd{h:x}")
}

/// Weighted sum of equal-length voice style vectors.
pub fn blend_packs(packs: &[Vec<f32>], voices: &[VoiceWeight]) -> Result<Vec<f32>, SpeechError> {
    if packs.len() != voices.len() || packs.is_empty() {
        return Err(SpeechError::BadVoice("voice packs differ in size".into()));
    }
    let n = packs[0].len();
    if !packs.iter().all(|p| p.len() == n) {
        return Err(SpeechError::BadVoice("voice packs differ in size".into()));
    }
    let mut out = vec![0.0_f32; n];
    for (pack, v) in packs.iter().zip(voices.iter()) {
        for (dst, src) in out.iter_mut().zip(pack.iter()) {
            *dst += *src * v.weight;
        }
    }
    Ok(out)
}

/// One JSON line request on the speech socket.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Request {
    pub op: String,
    pub text: Option<String>,
    pub out: Option<String>,
    pub speed: Option<f32>,
    pub id: Option<u64>,
}

impl Request {
    pub fn parse(line: &[u8]) -> Result<Self, SpeechError> {
        serde_json::from_slice(line)
            .map_err(|e| SpeechError::BadRequest(format!("bad request: {e}")))
    }
}

/// Formats a JSON object as a single newline-terminated line.
pub fn reply_line(v: &serde_json::Value) -> Vec<u8> {
    let mut out = serde_json::to_vec(v).unwrap_or_else(|_| b"{}".to_vec());
    out.push(b'\n');
    out
}

/// Converts float samples (-1..=1) to 16-bit little-endian mono PCM.
pub fn pcm16(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        let clamped = if s.is_nan() { 0.0 } else { s.clamp(-1.0, 1.0) };
        let i = (clamped * 32767.0) as i16;
        out.extend_from_slice(&i.to_le_bytes());
    }
    out
}

/// A stream frame: 4-byte big-endian length followed by payload bytes.
pub fn frame(pcm: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + pcm.len());
    out.extend_from_slice(&(pcm.len() as u32).to_be_bytes());
    out.extend_from_slice(pcm);
    out
}

/// End-of-stream marker.
pub const END_FRAME: [u8; 4] = [0, 0, 0, 0];

/// Error frame: 0xFFFFFFFF followed by a JSON error line.
pub fn error_frame(message: &str) -> Vec<u8> {
    let mut out = vec![0xff, 0xff, 0xff, 0xff];
    out.extend_from_slice(&reply_line(&serde_json::json!({
        "ok": false,
        "error": message,
    })));
    out
}

/// Encodes 16-bit little-endian mono PCM as a standard RIFF WAV file.
pub fn wav(pcm: &[u8], rate: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// Splits text into speakable pieces (lines -> sentences -> clause/space cuts <= max_chars).
pub fn pieces(text: &str, max_chars: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        for s in sentences(line) {
            out.extend(cut(&s, max_chars));
        }
    }
    out.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| s.chars().any(|c| c.is_alphanumeric()))
        .collect()
}

fn sentences(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = line.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        if matches!(c, '.' | '!' | '?') && i + 1 < chars.len() && chars[i + 1] == ' ' {
            let next = chars[i + 1..].iter().copied().find(|&ch| ch != ' ');
            if let Some(n) = next {
                if n.is_lowercase() {
                    continue;
                }
            }
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

fn cut(s: &str, max_chars: usize) -> Vec<String> {
    let mut rest = s.trim().to_string();
    let mut out = Vec::new();
    let clause_marks = [", ", "; ", ": ", " - ", " — "];
    while rest.chars().count() > max_chars {
        let head_byte_end = rest
            .char_indices()
            .nth(max_chars)
            .map(|(idx, _)| idx)
            .unwrap_or(rest.len());
        let head = &rest[..head_byte_end];
        let min_chars = max_chars / 2;

        let mut split_byte: Option<usize> = None;
        for marks in [&clause_marks[..], &[" "][..]] {
            for m in marks {
                if let Some(pos) = head.rfind(m) {
                    if head[..pos].chars().count() >= min_chars {
                        let end = if *m == " " { pos } else { pos + m.len() - 1 };
                        if split_byte.is_none_or(|cur| end > cur) {
                            split_byte = Some(end);
                        }
                    }
                }
            }
            if split_byte.is_some() {
                break;
            }
        }
        let at = split_byte.unwrap_or(head_byte_end);
        out.push(rest[..at].to_string());
        rest = rest[at..].trim().to_string();
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

/// Splits a piece in two at the space nearest its middle.
pub fn halves(s: &str) -> Vec<String> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mid = chars.len() / 2;
    let mut best: Option<(usize, usize)> = None; // (char_idx, byte_idx)
    for (ci, &(bi, ch)) in chars.iter().enumerate() {
        if ch == ' ' {
            let dist = ci.abs_diff(mid);
            if best.is_none_or(|(bci, _)| dist < bci.abs_diff(mid)) {
                best = Some((ci, bi));
            }
        }
    }
    let Some((_, byte_at)) = best else {
        return vec![s.to_string()];
    };
    let a = s[..byte_at].trim();
    let b = s[byte_at + 1..].trim();
    [a, b]
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_voice_single_and_blend() {
        let single = parse_voice("af_heart").unwrap();
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].name, "af_heart");
        assert!((single[0].weight - 1.0).abs() < 1e-6);

        let blend = parse_voice("af_heart:0.6, af_bella:0.4").unwrap();
        assert_eq!(blend.len(), 2);
        assert!((blend[0].weight - 0.6).abs() < 1e-6);
        assert!((blend[1].weight - 0.4).abs() < 1e-6);

        let unnorm = parse_voice("af_heart:3,am_adam:1").unwrap();
        assert!((unnorm[0].weight - 0.75).abs() < 1e-6);
        assert!((unnorm[1].weight - 0.25).abs() < 1e-6);
    }

    #[test]
    fn parse_voice_rejects_invalid() {
        assert!(parse_voice("").is_err());
        assert!(parse_voice("AF_HEART").is_err());
        assert!(parse_voice("af_heart:-1").is_err());
        assert!(parse_voice("af_heart:0,af_bella:0").is_err());
        assert!(parse_voice("af_heart:nan").is_err());
    }

    #[test]
    fn check_available_american_only() {
        let ok = parse_voice("af_heart:0.5,am_michael:0.5").unwrap();
        assert!(check_available(&ok).is_ok());

        let british = parse_voice("bf_emma").unwrap();
        assert!(check_available(&british).is_err());
    }

    #[test]
    fn blend_packs_weighted_sum() {
        let voices = parse_voice("af_heart:0.6,af_bella:0.4").unwrap();
        let out = blend_packs(&[vec![1.0, 2.0], vec![3.0, 4.0]], &voices).unwrap();
        assert!((out[0] - 1.8).abs() < 1e-5);
        assert!((out[1] - 2.8).abs() < 1e-5);

        assert!(blend_packs(&[vec![1.0], vec![1.0, 2.0]], &voices).is_err());
    }

    #[test]
    fn pieces_splits_sentences_and_clauses() {
        let p = pieces("Hello world. Next one!\ne.g. keeps going. Done.", 160);
        assert_eq!(
            p,
            vec!["Hello world.", "Next one!", "e.g. keeps going.", "Done."]
        );

        // Punctuation-only lines are filtered out
        assert!(pieces("... --- !!!", 160).is_empty());

        // Long sentence splits at clause mark in the second half
        let long = "This is the beginning of a sentence, and here is a second clause that pushes it past the limit.";
        let split = pieces(long, 50);
        assert!(split.len() >= 2);
        assert!(split.iter().all(|s| s.chars().count() <= 50));
    }

    #[test]
    fn halves_splits_near_middle() {
        assert_eq!(halves("one two three four"), vec!["one two", "three four"]);
        assert_eq!(halves("singleword"), vec!["singleword"]);
    }

    #[test]
    fn pcm16_wav_and_frames() {
        let pcm = pcm16(&[-2.0, 0.0, f32::NAN, 1.0]);
        assert_eq!(pcm.len(), 8);
        assert_eq!(i16::from_le_bytes([pcm[0], pcm[1]]), -32767);
        assert_eq!(i16::from_le_bytes([pcm[2], pcm[3]]), 0);
        assert_eq!(i16::from_le_bytes([pcm[4], pcm[5]]), 0);
        assert_eq!(i16::from_le_bytes([pcm[6], pcm[7]]), 32767);

        let w = wav(&pcm, SAMPLE_RATE);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        assert_eq!(w.len(), 44 + pcm.len());

        let f = frame(&pcm);
        assert_eq!(&f[0..4], &8u32.to_be_bytes());
        assert_eq!(&f[4..], &pcm[..]);

        let ef = error_frame("boom");
        assert_eq!(&ef[0..4], &[0xff, 0xff, 0xff, 0xff]);
        assert!(String::from_utf8_lossy(&ef[4..]).contains("boom"));
    }

    #[test]
    fn request_roundtrip() {
        let r = Request::parse(br#"{"op":"speak","text":"hi","speed":1.2}"#).unwrap();
        assert_eq!(r.op, "speak");
        assert_eq!(r.text.as_deref(), Some("hi"));
        assert_eq!(r.speed, Some(1.2));
        assert!(Request::parse(b"not json").is_err());
    }
}
