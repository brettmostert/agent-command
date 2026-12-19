//! Kokoro-82M ONNX Runtime inference engine (CoreML EP on macOS, CPU fallback
//! on macOS/Linux/Windows).

use crate::core::{check_available, halves, parse_voice, voice_name, SpeechError};
use crate::g2p::{G2p, MAX_TOKENS};
use crate::voices::{load_voice_pack, VoicePack, STYLE_DIM};
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use std::path::Path;
use std::sync::Mutex;

#[cfg(target_os = "macos")]
use ort::ep::CoreML;

pub struct Engine {
    _env: Environment,
    session: Mutex<Session>,
    tokens_input: String,
    style_input: String,
    speed_input: String,
    g2p: G2p,
    voice_pack: VoicePack,
    pub voice: String,
}

impl Engine {
    /// Loads Kokoro-82M ONNX, voice pack, and Misaki G2P dictionaries from `dir/onnx`.
    pub fn load(dir: &Path, voice_spec: &str) -> Result<Self, SpeechError> {
        let voices = parse_voice(voice_spec)?;
        check_available(&voices)?;

        let onnx_dir = dir.join("onnx");
        let model_path = find_model_file(&onnx_dir)?;
        let voices_path = onnx_dir.join("voices-v1.0.bin");
        if !voices_path.is_file() {
            return Err(SpeechError::BadRequest(
                "the model isn't installed: run `acmd speech install`".into(),
            ));
        }

        let g2p = G2p::load(&onnx_dir)?;
        let voice_pack = load_voice_pack(&voices_path, &voices)?;
        let voice = voice_name(&voices);

        let (env, session) = build_session(&model_path)?;
        let (tokens_input, style_input, speed_input) = resolve_input_names(&session)?;

        Ok(Self {
            _env: env,
            session: Mutex::new(session),
            tokens_input,
            style_input,
            speed_input,
            g2p,
            voice_pack,
            voice,
        })
    }

    /// Synthesizes one piece of text into 24 kHz mono `f32` audio samples.
    pub fn samples(&self, text: &str, speed: f32) -> Result<Vec<f32>, SpeechError> {
        let ids = self.g2p.tokenize(text);
        if ids.len() <= 2 {
            return Ok(Vec::new());
        }
        let inner_len = (ids.len() - 2).min(MAX_TOKENS);
        let style = self.voice_pack.style_for(inner_len).to_vec();
        let clamped_speed = if speed.is_finite() && speed > 0.1 {
            speed.clamp(0.5, 2.0)
        } else {
            1.0
        };

        let tokens_tensor = Tensor::from_array(([1usize, ids.len()], ids))
            .map_err(|e| SpeechError::Runtime(format!("tokens tensor: {e}")))?;
        let style_tensor = Tensor::from_array(([1usize, STYLE_DIM], style))
            .map_err(|e| SpeechError::Runtime(format!("style tensor: {e}")))?;
        let speed_tensor = Tensor::from_array(([1usize], vec![clamped_speed]))
            .map_err(|e| SpeechError::Runtime(format!("speed tensor: {e}")))?;

        let mut session = self
            .session
            .lock()
            .map_err(|_| SpeechError::Runtime("speech session mutex poisoned".into()))?;

        let inputs = vec![
            (self.tokens_input.as_str(), tokens_tensor.into_dyn()),
            (self.style_input.as_str(), style_tensor.into_dyn()),
            (self.speed_input.as_str(), speed_tensor.into_dyn()),
        ];

        let outputs = session
            .run(inputs)
            .map_err(|e| SpeechError::Runtime(format!("ONNX inference failed: {e}")))?;

        let (_, first_out) = outputs
            .iter()
            .next()
            .ok_or_else(|| SpeechError::Runtime("ONNX model returned no outputs".into()))?;
        let (_, slice) = first_out
            .try_extract_tensor::<f32>()
            .map_err(|e| SpeechError::Runtime(format!("extracting audio samples: {e}")))?;

        Ok(slice.to_vec())
    }

    /// Synthesizes a piece, falling back to two halves on error so one bad phrase
    /// never aborts the entire read.
    pub fn speak(&self, text: &str, speed: f32) -> Vec<f32> {
        match self.samples(text, speed) {
            Ok(s) => return s,
            Err(e) => {
                eprintln!("acmd-speech: piece failed, trying two halves: {text:?}: {e}");
            }
        }
        let mut out = Vec::new();
        for half in halves(text) {
            match self.samples(&half, speed) {
                Ok(s) => out.extend(s),
                Err(e) => {
                    eprintln!("acmd-speech: half failed, skipped: {half:?}: {e}");
                }
            }
        }
        out
    }
}

fn find_model_file(onnx_dir: &Path) -> Result<std::path::PathBuf, SpeechError> {
    for name in [
        "kokoro-v1.0.int8.onnx",
        "kokoro-v1.0.fp16.onnx",
        "kokoro-v1.0.onnx",
        "model_quantized.onnx",
        "model_fp16.onnx",
        "model.onnx",
    ] {
        let p = onnx_dir.join(name);
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(SpeechError::BadRequest(
        "the model isn't installed: run `acmd speech install`".into(),
    ))
}

fn build_session(model_path: &Path) -> Result<(Environment, Session), SpeechError> {
    let env = ort::init()
        .with_name("acmd-speech")
        .build()
        .map_err(|e| SpeechError::Runtime(format!("ONNX environment: {e}")))?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 6))
        .unwrap_or(4);

    #[allow(unused_mut)]
    let mut builder = Session::builder(&env)
        .map_err(|e| SpeechError::Runtime(format!("ONNX session builder: {e}")))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| SpeechError::Runtime(format!("ONNX optimization level: {e}")))?
        .with_intra_threads(threads)
        .map_err(|e| SpeechError::Runtime(format!("ONNX intra threads: {e}")))?;

    // Kokoro-82M int8 has dynamic-length sequence ops and DynamicQuantizeLinear
    // nodes that fragment under CoreML (5s cold start vs 0.6s on CPU, and slower
    // steady-state RTF). Default to ONNX Runtime's ARM64 NEON / x86 AVX2 CPU
    // kernels (~10x faster than real-time on Apple Silicon), while keeping CoreML
    // opt-in via ACMD_SPEECH_COREML=1.
    #[cfg(target_os = "macos")]
    let mut builder = {
        let use_coreml =
            std::env::var("ACMD_SPEECH_COREML").is_ok_and(|v| !v.is_empty() && v != "0");
        if use_coreml {
            match builder.with_execution_providers([CoreML::default().build()]) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("acmd-speech: CoreML EP unavailable, falling back to CPU: {e}");
                    Session::builder(&env)
                        .map_err(|err| {
                            SpeechError::Runtime(format!("ONNX session builder: {err}"))
                        })?
                        .with_optimization_level(GraphOptimizationLevel::Level3)
                        .map_err(|err| SpeechError::Runtime(format!("ONNX optimization: {err}")))?
                        .with_intra_threads(threads)
                        .map_err(|err| SpeechError::Runtime(format!("ONNX threads: {err}")))?
                }
            }
        } else {
            builder
        }
    };

    let session = builder
        .commit_from_file(model_path)
        .map_err(|e| SpeechError::Runtime(format!("loading {}: {e}", model_path.display())))?;
    Ok((env, session))
}

fn resolve_input_names(session: &Session) -> Result<(String, String, String), SpeechError> {
    let names: Vec<String> = session
        .inputs()
        .iter()
        .map(|i| i.name().to_string())
        .collect();
    let tokens = names
        .iter()
        .find(|n| n.as_str() == "tokens" || n.as_str() == "input_ids")
        .cloned()
        .ok_or_else(|| SpeechError::Runtime(format!("unexpected Kokoro ONNX inputs: {names:?}")))?;
    let style = names
        .iter()
        .find(|n| n.as_str() == "style")
        .cloned()
        .unwrap_or_else(|| "style".to_string());
    let speed = names
        .iter()
        .find(|n| n.as_str() == "speed")
        .cloned()
        .unwrap_or_else(|| "speed".to_string());
    Ok((tokens, style, speed))
}
