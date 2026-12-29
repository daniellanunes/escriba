//! Transcrição com quatro motores (escolha nas configurações):
//! - ElevenLabs Scribe: a reunião inteira de uma vez, com separação de falantes
//!   e o glossário como "keyterms" (o mais preciso em português);
//! - Gemini: a reunião inteira (Files API), com falantes, guiado pelo glossário;
//! - OpenAI: gpt-4o-transcribe-diarize em blocos de 10 min (com falantes);
//! - Groq Whisper: cada faixa (você / outros) em blocos de 5 min.
//! Todos devolvem `Raw`: trechos com tempo, falante (id cru) e texto.

use std::path::Path;

use reqwest::multipart::{Form, Part};
use serde_json::{json, Value};

use crate::ai::{client, http_error};
use crate::audio::{self, RATE, SILENT_RMS};
use crate::settings::{self, Settings};

#[derive(Debug, Clone, PartialEq)]
pub struct Raw {
    pub start: f64,
    pub end: f64,
    /// "me" / "others" (faixas separadas) ou o rótulo do motor ("speaker_0", "A"…).
    pub speaker: String,
    pub text: String,
}

/// O que o motor sabe sobre os falantes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Speakers {
    /// Faixa do microfone = "me", som do PC = "others".
    Tracks,
    /// O motor separou as vozes (rótulos próprios).
    Diarized,
}

pub struct Progress<'a>(pub &'a (dyn Fn(String) + Send + Sync));

/// Transcreve a reunião em `dir` (voce.wav, outros.wav e/ou audio.wav).
pub async fn run(dir: &Path, title: &str, s: &Settings, progress: Progress<'_>) -> Result<(Vec<Raw>, Speakers), String> {
    let provider = s.stt_provider.as_str();
    let model = s.stt_model();
    let key = settings::secret(provider).ok_or_else(|| format!("Falta a chave de API da {} (Configurações → Transcrição).", crate::ai::provider_label(provider)))?;
    let vocab = s.vocab_list();
    let mix = audio::mix_path(dir);
    let has_tracks = audio::mic_path(dir).exists() || audio::pc_path(dir).exists();
    if !mix.exists() && has_tracks {
        (progress.0)("Preparando o áudio…".into());
        audio::mix_to(&audio::mic_path(dir), &audio::pc_path(dir), &mix)?;
    }
    // Só silêncio: nem gasta crédito no provedor.
    if mix.exists() && !audio::envelope(&mix).iter().any(|v| f64::from(*v) >= SILENT_RMS * 2.0) {
        return Err("Não ouvi fala nenhuma na gravação. Confira se o microfone e o som do PC estavam funcionando.".into());
    }
    match provider {
        "elevenlabs" => {
            (progress.0)("Transcrevendo com a ElevenLabs…".into());
            Ok((elevenlabs(&mix, &key, &model, &vocab, s.elevenlabs_keyterms).await?, Speakers::Diarized))
        }
        "gemini" => {
            (progress.0)("Transcrevendo com o Gemini…".into());
            Ok((gemini(&mix, &key, &model, title, &vocab).await?, Speakers::Diarized))
        }
        "openai" => {
            if model.contains("diarize") {
                Ok((openai_diarized(&mix, &key, &model, progress).await?, Speakers::Diarized))
            } else if has_tracks {
                Ok((by_tracks(dir, "openai", &key, &model, title, &vocab, progress).await?, Speakers::Tracks))
            } else {
                Ok((single_track(&mix, "openai", &key, &model, title, &vocab, progress).await?, Speakers::Diarized))
            }
        }
        _ => {
            if has_tracks {
                Ok((by_tracks(dir, "groq", &key, &model, title, &vocab, progress).await?, Speakers::Tracks))
            } else {
                Ok((single_track(&mix, "groq", &key, &model, title, &vocab, progress).await?, Speakers::Diarized))
            }
        }
    }
}

fn wav_part(bytes: Vec<u8>, name: &str) -> Part {
    Part::bytes(bytes).file_name(name.to_string()).mime_str("audio/wav").expect("mime")
}

// ── ElevenLabs Scribe ────────────────────────────────────────────────────────

async fn elevenlabs(mix: &Path, key: &str, model: &str, vocab: &[String], keyterms: bool) -> Result<Vec<Raw>, String> {
    let bytes = std::fs::read(mix).map_err(|e| e.to_string())?;
    let terms: Vec<String> = if keyterms { vocab.iter().filter(|w| w.chars().count() <= 50).take(1000).cloned().collect() } else { Vec::new() };
    let send = |with_terms: bool| {
        let mut form = Form::new()
            .text("model_id", model.to_string())
            .text("language_code", "por")
            .text("diarize", "true")
            .text("tag_audio_events", "false")
            .text("timestamps_granularity", "word")
            .part("file", wav_part(bytes.clone(), "reuniao.wav"));
        if with_terms {
            for t in &terms {
                form = form.text("keyterms", t.clone());
            }
        }
        client(1800).post("https://api.elevenlabs.io/v1/speech-to-text").header("xi-api-key", key.to_string()).multipart(form).send()
    };
    let mut r = send(!terms.is_empty()).await.map_err(|e| format!("ElevenLabs: {e}"))?;
    if !terms.is_empty() && matches!(r.status().as_u16(), 400 | 422) {
        // Modelo sem suporte a keyterms: de novo, sem o glossário.
        crate::log(format!("elevenlabs: {} — tentando sem keyterms", http_error("ElevenLabs", r).await));
        r = send(false).await.map_err(|e| format!("ElevenLabs: {e}"))?;
    }
    if !r.status().is_success() {
        return Err(http_error("ElevenLabs", r).await);
    }
    let v: Value = r.json().await.map_err(|e| format!("ElevenLabs: {e}"))?;
    Ok(group_words(&v))
}

/// As palavras da ElevenLabs viram falas: muda de falante ou pausa longa = nova fala.
pub fn group_words(v: &Value) -> Vec<Raw> {
    let mut out: Vec<Raw> = Vec::new();
    let Some(words) = v.get("words").and_then(Value::as_array) else {
        let text = v.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
        return if text.is_empty() { out } else { vec![Raw { start: 0.0, end: 0.0, speaker: "speaker_0".into(), text }] };
    };
    for w in words {
        let kind = w.get("type").and_then(Value::as_str).unwrap_or("word");
        let text = w.get("text").and_then(Value::as_str).unwrap_or("");
        if kind == "audio_event" {
            continue;
        }
        let start = w.get("start").and_then(Value::as_f64).unwrap_or(0.0);
        let end = w.get("end").and_then(Value::as_f64).unwrap_or(start);
        if kind == "spacing" {
            if let Some(last) = out.last_mut() {
                last.text.push_str(text);
            }
            continue;
        }
        let speaker = w.get("speaker_id").and_then(Value::as_str).unwrap_or("speaker_0").to_string();
        let new = match out.last() {
            None => true,
            Some(l) => l.speaker != speaker || start - l.end > 2.5 || (l.text.len() > 600 && l.text.trim_end().ends_with(['.', '?', '!'])),
        };
        if new {
            out.push(Raw { start, end, speaker, text: text.to_string() });
        } else if let Some(l) = out.last_mut() {
            if !l.text.ends_with(char::is_whitespace) && !text.starts_with(char::is_whitespace) {
                l.text.push(' ');
            }
            l.text.push_str(text);
            l.end = end;
        }
    }
    for r in &mut out {
        r.text = r.text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    out.retain(|r| !r.text.is_empty());
    out
}

// ── Gemini ───────────────────────────────────────────────────────────────────

const GEMINI_PROMPT: &str = "Transcreva este áudio de uma reunião em português do Brasil, palavra por palavra (transcrição literal, \
sem resumir, sem corrigir o que foi dito, sem inventar). Separe as falas por pessoa: identifique as vozes diferentes e rotule \
como \"Pessoa 1\", \"Pessoa 2\"… de forma consistente do começo ao fim. Ignore silêncio, música e ruído. Quando não entender \
uma palavra, escreva [inaudível] em vez de chutar. Responda SOMENTE com um array JSON, em ordem de tempo: \
[{\"inicio\": \"MM:SS\", \"fim\": \"MM:SS\", \"falante\": \"Pessoa 1\", \"texto\": \"...\"}]. Para mais de uma hora use \"H:MM:SS\".";

async fn gemini(mix: &Path, key: &str, model: &str, title: &str, vocab: &[String]) -> Result<Vec<Raw>, String> {
    let bytes = std::fs::read(mix).map_err(|e| e.to_string())?;
    let c = client(1800);
    let audio_part = if bytes.len() < 14 * 1024 * 1024 {
        use base64::Engine;
        json!({ "inline_data": { "mime_type": "audio/wav", "data": base64::engine::general_purpose::STANDARD.encode(&bytes) } })
    } else {
        let uri = gemini_upload(&c, key, bytes).await?;
        json!({ "file_data": { "mime_type": "audio/wav", "file_uri": uri } })
    };
    let mut prompt = format!("{GEMINI_PROMPT}\nAssunto da reunião: {title}.");
    if !vocab.is_empty() {
        prompt.push_str(&format!(" Nomes e termos que aparecem (escreva exatamente assim): {}.", vocab.join(", ")));
    }
    let body = json!({
        "contents": [{ "role": "user", "parts": [audio_part, { "text": prompt }] }],
        "generationConfig": { "temperature": 0, "responseMimeType": "application/json" },
    });
    let r = c
        .post(format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"))
        .header("x-goog-api-key", key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Gemini: {e}"))?;
    if !r.status().is_success() {
        return Err(http_error("Gemini", r).await);
    }
    let v: Value = r.json().await.map_err(|e| format!("Gemini: {e}"))?;
    let text = crate::ai::gemini_text(&v);
    let arr = crate::ai::extract_json(&text).ok_or("Gemini: a resposta não veio no formato esperado.")?;
    Ok(parse_gemini(&arr))
}

/// Upload resumível (Files API) para áudios grandes; devolve o URI do arquivo.
async fn gemini_upload(c: &reqwest::Client, key: &str, bytes: Vec<u8>) -> Result<String, String> {
    let r = c
        .post("https://generativelanguage.googleapis.com/upload/v1beta/files")
        .header("x-goog-api-key", key)
        .header("X-Goog-Upload-Protocol", "resumable")
        .header("X-Goog-Upload-Command", "start")
        .header("X-Goog-Upload-Header-Content-Length", bytes.len().to_string())
        .header("X-Goog-Upload-Header-Content-Type", "audio/wav")
        .json(&json!({ "file": { "display_name": "reuniao-escriba" } }))
        .send()
        .await
        .map_err(|e| format!("Gemini (upload): {e}"))?;
    if !r.status().is_success() {
        return Err(http_error("Gemini (upload)", r).await);
    }
    let url = r.headers().get("x-goog-upload-url").and_then(|h| h.to_str().ok()).ok_or("Gemini: upload sem URL.")?.to_string();
    let len = bytes.len();
    let r = c
        .post(url)
        .header("Content-Length", len.to_string())
        .header("X-Goog-Upload-Offset", "0")
        .header("X-Goog-Upload-Command", "upload, finalize")
        .body(bytes)
        .send()
        .await
        .map_err(|e| format!("Gemini (upload): {e}"))?;
    if !r.status().is_success() {
        return Err(http_error("Gemini (upload)", r).await);
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let name = v.pointer("/file/name").and_then(Value::as_str).unwrap_or("").to_string();
    let uri = v.pointer("/file/uri").and_then(Value::as_str).ok_or("Gemini: upload sem URI.")?.to_string();
    // Espera o arquivo ficar pronto.
    for _ in 0..60 {
        let st = c
            .get(format!("https://generativelanguage.googleapis.com/v1beta/{name}"))
            .header("x-goog-api-key", key)
            .send()
            .await
            .ok();
        let state = match st {
            Some(r) => r.json::<Value>().await.ok().and_then(|v| v.get("state").and_then(Value::as_str).map(str::to_string)).unwrap_or_default(),
            None => String::new(),
        };
        if state == "ACTIVE" || state.is_empty() {
            break;
        }
        if state == "FAILED" {
            return Err("Gemini não conseguiu ler o áudio.".into());
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    Ok(uri)
}

/// "1:02:03" / "02:03" / "123.4" → segundos.
pub fn parse_time(v: &Value) -> f64 {
    if let Some(n) = v.as_f64() {
        return n;
    }
    let s = v.as_str().unwrap_or("").trim();
    let parts: Vec<f64> = s.split(':').map(|p| p.trim().parse::<f64>().unwrap_or(0.0)).collect();
    parts.iter().fold(0.0, |acc, p| acc * 60.0 + p)
}

pub fn parse_gemini(arr: &Value) -> Vec<Raw> {
    let items = arr.as_array().cloned().or_else(|| arr.as_object().and_then(|o| o.values().find_map(|v| v.as_array().cloned()))).unwrap_or_default();
    items
        .iter()
        .filter_map(|it| {
            let text = it.get("texto").or_else(|| it.get("text")).and_then(Value::as_str)?.trim().to_string();
            if text.is_empty() {
                return None;
            }
            let start = parse_time(it.get("inicio").or_else(|| it.get("start")).unwrap_or(&Value::Null));
            let end = parse_time(it.get("fim").or_else(|| it.get("end")).unwrap_or(&Value::Null)).max(start);
            let speaker = it.get("falante").or_else(|| it.get("speaker")).and_then(Value::as_str).unwrap_or("Pessoa 1").trim().to_string();
            Some(Raw { start, end, speaker, text })
        })
        .collect()
}

// ── OpenAI (com falantes) ────────────────────────────────────────────────────

/// Blocos de 10 min (o limite da OpenAI é 25 MB por arquivo).
const OPENAI_BLOCK: u32 = 600;

async fn openai_diarized(mix: &Path, key: &str, model: &str, progress: Progress<'_>) -> Result<Vec<Raw>, String> {
    let total = audio::samples_in(mix);
    let block = OPENAI_BLOCK * RATE;
    let blocks = total.div_ceil(block).max(1);
    let mut out = Vec::new();
    for b in 0..blocks {
        (progress.0)(format!("Transcrevendo com a OpenAI ({} de {blocks})…", b + 1));
        let samples = audio::read_range(mix, b * block, block.min(total - b * block));
        if audio::rms(&samples) < SILENT_RMS {
            continue;
        }
        let offset = f64::from(b * OPENAI_BLOCK);
        let form = Form::new()
            .text("model", model.to_string())
            .text("language", "pt")
            .text("response_format", "diarized_json")
            .text("chunking_strategy", "auto")
            .part("file", wav_part(audio::wav_bytes(&samples), "reuniao.wav"));
        let r = client(900)
            .post("https://api.openai.com/v1/audio/transcriptions")
            .bearer_auth(key)
            .multipart(form)
            .send()
            .await
            .map_err(|e| format!("OpenAI: {e}"))?;
        if !r.status().is_success() {
            return Err(http_error("OpenAI", r).await);
        }
        let v: Value = r.json().await.map_err(|e| format!("OpenAI: {e}"))?;
        for seg in v.get("segments").and_then(Value::as_array).cloned().unwrap_or_default() {
            let text = seg.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if text.is_empty() {
                continue;
            }
            out.push(Raw {
                start: offset + seg.get("start").and_then(Value::as_f64).unwrap_or(0.0),
                end: offset + seg.get("end").and_then(Value::as_f64).unwrap_or(0.0),
                // Os rótulos da OpenAI valem só dentro do bloco.
                speaker: format!("b{}-{}", b + 1, seg.get("speaker").and_then(Value::as_str).unwrap_or("A")),
                text,
            });
        }
    }
    Ok(out)
}

// ── Whisper (Groq / OpenAI) por faixa ────────────────────────────────────────

/// Blocos de 5 min (≈ 9,6 MB, dentro do limite do plano grátis da Groq).
const WHISPER_BLOCK: u32 = 300;

/// O contexto do Whisper: a reunião, o glossário e o fim do que veio antes
/// (para uma frase cortada no bloco continuar certa). Ele lê só ~224 tokens.
pub fn context_prompt(title: &str, vocab: &[String], before: &str) -> String {
    let mut words = String::new();
    for w in vocab {
        if words.chars().count() + w.chars().count() > 380 {
            break;
        }
        if !words.is_empty() {
            words.push_str(", ");
        }
        words.push_str(w);
    }
    let mut s = format!("Reunião em português do Brasil: {title}.");
    if !words.is_empty() {
        s.push_str(&format!(" Nomes e termos: {words}."));
    }
    let before = before.trim();
    if !before.is_empty() {
        let n = before.chars().count();
        let tail: String = before.chars().skip(n.saturating_sub(220)).collect();
        s.push(' ');
        s.push_str(tail.trim());
    }
    s
}

/// O que o Whisper escreve quando há só silêncio ou música.
pub fn is_noise(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    t.chars().filter(|c| c.is_alphanumeric()).count() < 2
        || ["legendas pela comunidade", "amara.org", "obrigado por assistir", "inscreva-se", "legenda adriana", "transcrição por", "legendado por", "tchau, tchau"]
            .iter()
            .any(|w| t.contains(w))
}

pub(crate) async fn whisper_block(provider: &str, key: &str, model: &str, samples: &[i16], prompt: &str) -> Result<Vec<(f64, f64, String)>, String> {
    let url = if provider == "groq" { "https://api.groq.com/openai/v1/audio/transcriptions" } else { "https://api.openai.com/v1/audio/transcriptions" };
    let verbose = provider == "groq" || model == "whisper-1";
    let form = Form::new()
        .text("model", model.to_string())
        .text("language", "pt")
        .text("temperature", "0")
        .text("prompt", prompt.to_string())
        .text("response_format", if verbose { "verbose_json" } else { "json" })
        .part("file", wav_part(audio::wav_bytes(samples), "trecho.wav"));
    let label = crate::ai::provider_label(provider);
    let r = client(600).post(url).bearer_auth(key).multipart(form).send().await.map_err(|e| format!("{label}: {e}"))?;
    if !r.status().is_success() {
        return Err(http_error(label, r).await);
    }
    let v: Value = r.json().await.map_err(|e| format!("{label}: {e}"))?;
    if let Some(segs) = v.get("segments").and_then(Value::as_array) {
        Ok(segs
            .iter()
            .filter(|s| {
                // Alucinação típica do Whisper: "fala" num trecho que ele mesmo acha que é silêncio.
                let ns = s.get("no_speech_prob").and_then(Value::as_f64).unwrap_or(0.0);
                let lp = s.get("avg_logprob").and_then(Value::as_f64).unwrap_or(0.0);
                !(ns > 0.6 && lp < -0.8)
            })
            .map(|s| {
                (
                    s.get("start").and_then(Value::as_f64).unwrap_or(0.0),
                    s.get("end").and_then(Value::as_f64).unwrap_or(0.0),
                    s.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string(),
                )
            })
            .filter(|(_, _, t)| !is_noise(t))
            .collect())
    } else {
        let t = v.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let dur = samples.len() as f64 / f64::from(RATE);
        Ok(if is_noise(&t) { Vec::new() } else { vec![(0.0, dur, t)] })
    }
}

/// Cada faixa separada: microfone = você, som do PC = os outros. Tira o eco
/// (o microfone ouvindo a chamada sem fone de ouvido).
async fn by_tracks(dir: &Path, provider: &str, key: &str, model: &str, title: &str, vocab: &[String], progress: Progress<'_>) -> Result<Vec<Raw>, String> {
    let tracks = [("me", audio::mic_path(dir)), ("others", audio::pc_path(dir))];
    let total = tracks.iter().map(|(_, p)| audio::samples_in(p)).max().unwrap_or(0);
    let block = WHISPER_BLOCK * RATE;
    let blocks = total.div_ceil(block).max(1);
    let gains: Vec<f32> = tracks.iter().map(|(_, p)| if p.exists() { audio::gain_for(p) } else { 1.0 }).collect();
    let mut mine: Vec<Raw> = Vec::new();
    let mut others: Vec<Raw> = Vec::new();
    let mut before = [String::new(), String::new()];
    for b in 0..blocks {
        (progress.0)(format!("Transcrevendo com a {} ({} de {blocks})…", crate::ai::provider_label(provider), b + 1));
        for (i, (who, path)) in tracks.iter().enumerate() {
            if !path.exists() {
                continue;
            }
            let n = block.min(audio::samples_in(path).saturating_sub(b * block));
            if n < RATE / 2 {
                continue;
            }
            let samples: Vec<i16> = audio::read_range(path, b * block, n).iter().map(|v| (f32::from(*v) * gains[i]).clamp(-32767.0, 32767.0) as i16).collect();
            if audio::rms(&samples) < SILENT_RMS {
                continue;
            }
            let prompt = context_prompt(title, vocab, &before[i]);
            let offset = f64::from(b * WHISPER_BLOCK);
            let lines = whisper_block(provider, key, model, &samples, &prompt).await?;
            for (s, e, t) in lines {
                before[i].push(' ');
                before[i].push_str(&t);
                let raw = Raw { start: offset + s, end: offset + e, speaker: (*who).to_string(), text: t };
                if *who == "me" { mine.push(raw) } else { others.push(raw) }
            }
        }
    }
    let mut all = drop_echo(mine, &others);
    all.extend(others);
    all.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
    Ok(all)
}

/// Só o áudio misturado (reprocessamento de áudio guardado): sem saber quem falou.
async fn single_track(mix: &Path, provider: &str, key: &str, model: &str, title: &str, vocab: &[String], progress: Progress<'_>) -> Result<Vec<Raw>, String> {
    let total = audio::samples_in(mix);
    let block = WHISPER_BLOCK * RATE;
    let blocks = total.div_ceil(block).max(1);
    let mut out = Vec::new();
    let mut before = String::new();
    for b in 0..blocks {
        (progress.0)(format!("Transcrevendo ({} de {blocks})…", b + 1));
        let samples = audio::read_range(mix, b * block, block.min(total - b * block));
        if audio::rms(&samples) < SILENT_RMS {
            continue;
        }
        let offset = f64::from(b * WHISPER_BLOCK);
        for (s, e, t) in whisper_block(provider, key, model, &samples, &context_prompt(title, vocab, &before)).await? {
            before.push(' ');
            before.push_str(&t);
            out.push(Raw { start: offset + s, end: offset + e, speaker: "speaker".into(), text: t });
        }
    }
    Ok(out)
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2).map(str::to_string).collect()
}

/// Uma fala do microfone que repete (no tempo e nas palavras) o que veio do PC é eco.
pub fn drop_echo(mine: Vec<Raw>, others: &[Raw]) -> Vec<Raw> {
    mine.into_iter()
        .filter(|m| {
            let mw = words(&m.text);
            if mw.is_empty() {
                return true;
            }
            !others.iter().any(|o| {
                if (o.start - m.start).abs() > 6.0 {
                    return false;
                }
                let ow = words(&o.text);
                let same = mw.iter().filter(|w| ow.contains(w)).count();
                same as f64 / mw.len() as f64 >= 0.6
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevenlabs_words_become_turns() {
        let v = json!({ "words": [
            { "text": "Bom", "start": 0.0, "end": 0.3, "type": "word", "speaker_id": "speaker_0" },
            { "text": " ", "start": 0.3, "end": 0.35, "type": "spacing", "speaker_id": "speaker_0" },
            { "text": "dia.", "start": 0.35, "end": 0.6, "type": "word", "speaker_id": "speaker_0" },
            { "text": "(risos)", "start": 0.6, "end": 1.0, "type": "audio_event", "speaker_id": "speaker_1" },
            { "text": "Oi!", "start": 1.0, "end": 1.2, "type": "word", "speaker_id": "speaker_1" }
        ]});
        let r = group_words(&v);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].text, "Bom dia.");
        assert_eq!((r[1].speaker.as_str(), r[1].text.as_str()), ("speaker_1", "Oi!"));
    }

    #[test]
    fn gemini_json_and_times() {
        let v = json!([{ "inicio": "1:02:03", "fim": "1:02:05", "falante": "Pessoa 2", "texto": "Fechado." }, { "inicio": "00:10", "texto": "" }]);
        let r = parse_gemini(&v);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].start, 3723.0);
        assert_eq!(r[0].speaker, "Pessoa 2");
    }

    #[test]
    fn echo_is_dropped() {
        let me = vec![
            Raw { start: 10.0, end: 12.0, speaker: "me".into(), text: "vamos subir a versão amanhã cedo".into() },
            Raw { start: 30.0, end: 31.0, speaker: "me".into(), text: "eu cuido disso".into() },
        ];
        let others = vec![Raw { start: 10.4, end: 12.0, speaker: "others".into(), text: "Vamos subir a versão amanhã cedo!".into() }];
        let kept = drop_echo(me, &others);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].text, "eu cuido disso");
    }

    #[test]
    fn whisper_context_is_short() {
        let vocab: Vec<String> = (0..200).map(|i| format!("Termo{i}")).collect();
        let p = context_prompt("Daily", &vocab, &"x".repeat(1000));
        assert!(p.chars().count() < 700);
        assert!(p.starts_with("Reunião em português do Brasil: Daily."));
    }
}
