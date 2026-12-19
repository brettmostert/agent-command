//! acmd-speech: cross-platform local Kokoro-82M speech service.
//!
//!   acmd-speech --prefetch --dir DIR --voice SPEC
//!   acmd-speech --serve SOCKET --dir DIR --voice SPEC [--idle SECONDS]
//!   acmd-speech --version

mod audio;
mod core;
mod engine;
mod g2p;
mod server;
mod voices;

use crate::core::SpeechError;
use crate::engine::Engine;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Options {
    prefetch: bool,
    serve: Option<PathBuf>,
    dir: Option<PathBuf>,
    voice: String,
    idle: f64,
}

fn parse_args(args: &[String]) -> Result<Options, SpeechError> {
    let mut o = Options {
        prefetch: false,
        serve: None,
        dir: None,
        voice: "af_heart:0.6,af_bella:0.4".to_string(),
        idle: 600.0,
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let next = |idx: &mut usize, flag: &str| -> Result<String, SpeechError> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| SpeechError::BadRequest(format!("{flag} needs a value")))
        };
        match a {
            "--prefetch" => o.prefetch = true,
            "--serve" => o.serve = Some(PathBuf::from(next(&mut i, a)?)),
            "--dir" => o.dir = Some(PathBuf::from(next(&mut i, a)?)),
            "--voice" => o.voice = next(&mut i, a)?,
            "--model" => {
                let _ = next(&mut i, a)?; // accepted and ignored; model is fixed
            }
            "--idle" => {
                let raw = next(&mut i, a)?;
                let v: f64 = raw
                    .parse()
                    .map_err(|_| SpeechError::BadRequest("bad --idle".into()))?;
                if !v.is_finite() || v <= 0.0 {
                    return Err(SpeechError::BadRequest("bad --idle".into()));
                }
                o.idle = v;
            }
            "--version" => {
                println!("acmd-speech (ONNX Runtime, Kokoro-82M)");
                std::process::exit(0);
            }
            other => {
                return Err(SpeechError::BadRequest(format!("unknown argument {other}")));
            }
        }
        i += 1;
    }
    if o.dir.is_none() {
        return Err(SpeechError::BadRequest("--dir is required".into()));
    }
    if !o.prefetch && o.serve.is_none() {
        return Err(SpeechError::BadRequest("--prefetch or --serve".into()));
    }
    Ok(o)
}

fn run() -> Result<(), SpeechError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let o = parse_args(&args)?;
    let dir = o.dir.unwrap();
    std::fs::create_dir_all(&dir)
        .map_err(|e| SpeechError::Runtime(format!("creating {}: {e}", dir.display())))?;

    let t0 = Instant::now();
    let engine = Arc::new(Engine::load(&dir, &o.voice)?);
    // Warm up the first inference before answering so the first read starts immediately.
    let _ = engine.samples("Ready.", 1.0)?;
    eprintln!(
        "acmd-speech: loaded in {:.2} s (voice {})",
        t0.elapsed().as_secs_f64(),
        engine.voice
    );

    if o.prefetch {
        println!("{}", dir.display());
        return Ok(());
    }
    let sock = o.serve.unwrap();
    server::serve(engine, &sock, Duration::from_secs_f64(o.idle))
}

fn main() {
    if let Err(e) = run() {
        eprintln!("acmd-speech: {e}");
        std::process::exit(1);
    }
}
