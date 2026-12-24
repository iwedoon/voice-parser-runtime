//! Local speech recognition server for tinyasr models, with the same request as whisper.cpp `whisper-server`:
//! `POST /inference`, multipart/form-data, field `file` = 16 kHz mono WAV,
//! optional field `prompt` = text with rare words to expect; the answer is `{"text": "..."}`.
//!
//! Copyright (C) 2026 iwedoon. Licence: GPL-3.0-or-later, see LICENSE.
mod audio;
mod http;

use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tinyasr::{Models, Transcription, Word};

const USAGE: &str = "usage: tinyasr-server -m MODEL.tzf -vm SILERO_VAD.onnx -l LANGUAGE [-t THREADS] [--host 127.0.0.1] [--port 8178]";
const BEAM: usize = 4;

struct Args {
    model: String,
    vad: String,
    lang: String,
    threads: usize,
    host: String,
    port: u16,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args { model: String::new(), vad: String::new(), lang: String::new(), threads: 4, host: "127.0.0.1".into(), port: 8178 };
    let mut args = args;
    while let Some(name) = args.next() {
        let value = args.next().ok_or(format!("no value for {name}"))?;
        match name.as_str() {
            "-m" => a.model = value,
            "-vm" => a.vad = value,
            "-l" => a.lang = value,
            "-t" => a.threads = value.parse().map_err(|_| "bad -t")?,
            "--host" => a.host = value,
            "--port" => a.port = value.parse().map_err(|_| "bad --port")?,
            _ => return Err(format!("unknown option {name}")),
        }
    }
    if a.model.is_empty() || a.vad.is_empty() || a.lang.is_empty() {
        return Err("-m, -vm and -l are required".into());
    }
    Ok(a)
}

fn append(text: &mut String, words: &[Word]) {
    for w in words {
        if !text.is_empty() && !w.join && !text.ends_with('\n') && !w.text.starts_with('\n') {
            text.push(' ');
        }
        text.push_str(&w.text);
    }
}

/// One text from the texts of the pieces. "..." that closes a sentence cut between pieces is dropped.
fn join_pieces(texts: &[String]) -> String {
    let texts: Vec<&str> = texts.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
    let mut out = String::new();
    for (i, t) in texts.iter().enumerate() {
        let t = if i + 1 < texts.len() { t.trim_end_matches("...").trim_end_matches('…').trim_end() } else { t };
        if t.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(t);
    }
    out
}

fn recognize(models: &Models, lang: &str, prompt: &str, pcm: &[f32]) -> String {
    let texts: Vec<String> = audio::pieces(pcm)
        .into_iter()
        .map(|range| {
            let mut text = String::new();
            let mut t = Transcription::new(models, &[lang], BEAM);
            if !prompt.is_empty() {
                // Rare words of the prompt become more likely; the library skips the common ones and picks the score.
                t.set_context(&[(prompt, 1.0)], 0.0);
            }
            for chunk in audio::padded(&pcm[range]).chunks(audio::RATE) {
                t.push(chunk);
                while let Some(words) = t.next() {
                    append(&mut text, &words);
                }
            }
            t.finish();
            while let Some(words) = t.next() {
                append(&mut text, &words);
            }
            text
        })
        .collect();
    join_pieces(&texts)
}

fn handle(stream: TcpStream, models: &Mutex<Models>, lang: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let error = |status: &str, e: &str| http::respond(&stream, status, &format!("{{\"error\":{}}}", http::json_string(e)));
    let request = match http::read_request(&stream) {
        Ok(r) => r,
        Err(e) => return error("400 Bad Request", &e),
    };
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => http::respond(&stream, "200 OK", "{\"status\":\"ok\"}"),
        ("POST", "/inference") => {
            let Some(file) = http::form_field(&request.content_type, &request.body, "file") else {
                return error("400 Bad Request", "no form field \"file\"");
            };
            let pcm = match audio::read_wav(file) {
                Ok(p) => p,
                Err(e) => return error("400 Bad Request", &e),
            };
            let prompt = http::form_field(&request.content_type, &request.body, "prompt").unwrap_or_default();
            let prompt = String::from_utf8_lossy(prompt);
            let models = models.lock().unwrap_or_else(|e| e.into_inner());
            let text = recognize(&models, lang, prompt.trim(), &pcm);
            http::respond(&stream, "200 OK", &format!("{{\"text\":{}}}", http::json_string(&text)));
        }
        _ => error("404 Not Found", "not found"),
    }
}

fn run() -> Result<(), String> {
    let a = parse_args(std::env::args().skip(1)).map_err(|e| format!("{e}\n{USAGE}"))?;
    let mut models = Models::load_file(&a.model, &a.vad).map_err(|e| format!("cannot load the model: {e}"))?;
    if !models.langs().iter().any(|l| l.eq_ignore_ascii_case(&a.lang)) {
        return Err(format!("the model has no language {}, it has: {}", a.lang, models.langs().join(", ")));
    }
    if a.threads > 1 {
        models.set_threads(a.threads);
    }
    let listener = TcpListener::bind((a.host.as_str(), a.port)).map_err(|e| format!("cannot listen on {}:{}: {e}", a.host, a.port))?;
    eprintln!("tinyasr-server {}: listening on {}:{}", env!("CARGO_PKG_VERSION"), a.host, a.port);
    let models = Arc::new(Mutex::new(models));
    let lang: Arc<str> = a.lang.into();
    for stream in listener.incoming().flatten() {
        let (models, lang) = (models.clone(), lang.clone());
        std::thread::spawn(move || handle(stream, &models, &lang));
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_pieces() {
        let t = ["Привет, это...".to_string(), " ".to_string(), "длинная фраза...".to_string()];
        assert_eq!(join_pieces(&t), "Привет, это длинная фраза...");
    }

    #[test]
    fn requires_options() {
        let parse = |s: &str| parse_args(s.split_whitespace().map(String::from));
        assert!(parse("-m a -vm b").is_err());
        assert!(parse("-m a -vm b -l ru -x 1").is_err());
        let a = parse("-m a -vm b -l ru --port 9000").unwrap();
        assert_eq!((a.port, a.threads, a.host.as_str()), (9000, 4, "127.0.0.1"));
    }
}
