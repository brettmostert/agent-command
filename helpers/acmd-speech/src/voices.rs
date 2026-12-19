//! Loads Kokoro-82M voice embeddings from `voices-v1.0.bin` (a NumPy `.npz`
//! ZIP archive of `<voice>.npy` float32 arrays of shape `(510, 1, 256)`).

use crate::core::{blend_packs, SpeechError, VoiceWeight};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

pub const STYLE_DIM: usize = 256;

/// Style table for one voice or weighted blend: `rows * 256` floats,
/// indexed by phoneme token length `0..rows`.
#[derive(Debug, Clone)]
pub struct VoicePack {
    pub data: Vec<f32>,
    pub rows: usize,
}

impl VoicePack {
    /// Returns the 256-dim style vector for a sequence of `token_count` inner phonemes.
    pub fn style_for(&self, token_count: usize) -> &[f32] {
        let idx = token_count.min(self.rows.saturating_sub(1));
        let start = idx * STYLE_DIM;
        &self.data[start..start + STYLE_DIM]
    }
}

/// Loads one or more voices from `voices_path` (`.npz` / `voices-v1.0.bin`) and blends them.
pub fn load_voice_pack(
    voices_path: &Path,
    voices: &[VoiceWeight],
) -> Result<VoicePack, SpeechError> {
    let f = File::open(voices_path).map_err(|e| {
        SpeechError::Runtime(format!(
            "can't open voice pack {}: {e}",
            voices_path.display()
        ))
    })?;
    let mut zip = ZipArchive::new(f)
        .map_err(|e| SpeechError::Runtime(format!("invalid voice archive: {e}")))?;

    let mut packs = Vec::with_capacity(voices.len());
    for v in voices {
        let entry_name = format!("{}.npy", v.name);
        let mut entry = zip.by_name(&entry_name).map_err(|_| {
            SpeechError::BadVoice(format!("voice \"{}\" not found in voice pack", v.name))
        })?;
        let mut raw = Vec::new();
        entry
            .read_to_end(&mut raw)
            .map_err(|e| SpeechError::Runtime(format!("reading voice {}: {e}", v.name)))?;
        let floats = parse_npy_f32(&raw)?;
        if floats.is_empty() || floats.len() % STYLE_DIM != 0 {
            return Err(SpeechError::BadVoice(format!(
                "voice {} has unexpected size {}",
                v.name,
                floats.len()
            )));
        }
        packs.push(floats);
    }

    let data = if packs.len() == 1 {
        packs.pop().unwrap()
    } else {
        blend_packs(&packs, voices)?
    };
    let rows = data.len() / STYLE_DIM;
    Ok(VoicePack { data, rows })
}

/// Parses a NumPy `.npy` (v1/v2/v3) little-endian float32 array into `Vec<f32>`.
pub fn parse_npy_f32(raw: &[u8]) -> Result<Vec<f32>, SpeechError> {
    if raw.len() < 10 || &raw[0..6] != b"\x93NUMPY" {
        return Err(SpeechError::Runtime("not a valid .npy file".into()));
    }
    let major = raw[6];
    let (header_len, header_start) = match major {
        1 => (u16::from_le_bytes([raw[8], raw[9]]) as usize, 10),
        2 | 3 => {
            if raw.len() < 12 {
                return Err(SpeechError::Runtime("truncated .npy header".into()));
            }
            (
                u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize,
                12,
            )
        }
        _ => {
            return Err(SpeechError::Runtime(format!(
                "unsupported .npy version {major}"
            )))
        }
    };
    let data_start = header_start + header_len;
    if data_start > raw.len() {
        return Err(SpeechError::Runtime("truncated .npy header".into()));
    }
    let header = std::str::from_utf8(&raw[header_start..data_start])
        .map_err(|_| SpeechError::Runtime("non-UTF8 .npy header".into()))?;
    if !header.contains("'<f4'") && !header.contains("\"<f4\"") {
        return Err(SpeechError::Runtime(format!(
            "unsupported .npy dtype in header: {header}"
        )));
    }
    let payload = &raw[data_start..];
    if !payload.len().is_multiple_of(4) {
        return Err(SpeechError::Runtime(
            "misaligned float32 .npy payload".into(),
        ));
    }
    let mut out = Vec::with_capacity(payload.len() / 4);
    for &chunk in payload.as_chunks::<4>().0 {
        out.push(f32::from_le_bytes(chunk));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_npy(values: &[f32]) -> Vec<u8> {
        let mut header = format!(
            "{{'descr': '<f4', 'fortran_order': False, 'shape': ({}, 1, {}), }}",
            values.len() / STYLE_DIM,
            STYLE_DIM
        );
        while (10 + header.len() + 1) % 64 != 0 {
            header.push(' ');
        }
        header.push('\n');
        let mut out = Vec::new();
        out.extend_from_slice(b"\x93NUMPY\x01\x00");
        out.extend_from_slice(&(header.len() as u16).to_le_bytes());
        out.extend_from_slice(header.as_bytes());
        for &v in values {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }

    #[test]
    fn load_and_blend_npz_voices() {
        let dir = std::env::temp_dir().join(format!("acmd-voice-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("voices.bin");

        let v1 = vec![1.0_f32; STYLE_DIM * 2];
        let v2 = vec![3.0_f32; STYLE_DIM * 2];
        {
            let f = File::create(&path).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("af_heart.npy", opts).unwrap();
            z.write_all(&make_npy(&v1)).unwrap();
            z.start_file("af_bella.npy", opts).unwrap();
            z.write_all(&make_npy(&v2)).unwrap();
            z.finish().unwrap();
        }

        let weights = crate::core::parse_voice("af_heart:0.5,af_bella:0.5").unwrap();
        let pack = load_voice_pack(&path, &weights).unwrap();
        assert_eq!(pack.rows, 2);
        assert!((pack.style_for(0)[0] - 2.0).abs() < 1e-6);
        assert!((pack.style_for(999)[0] - 2.0).abs() < 1e-6);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
