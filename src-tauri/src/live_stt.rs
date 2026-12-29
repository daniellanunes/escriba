//! Transcrição ao vivo de uma fala por vez. No Gemini o áudio sobe enquanto a
//! pessoa fala (Live API), então o texto sai logo depois da última palavra; nos
//! outros provedores (ou se a conexão falhar) a fala vai inteira quando termina.

use std::time::{Duration, Instant};

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::audio::{self, RATE};
use crate::settings::{self, Settings};

pub const LIVE_MODEL: &str = "gemini-transcribe-live-1";
/// Transcrição do Gemini por trecho (reserva da Live API).
const GEMINI_BATCH: &str = "gemini-3.5-flash-lite";
/// A sessão da Live API vale 10 min; troca antes, entre uma fala e outra.
const MAX_AGE: Duration = Duration::from_secs(8 * 60);
/// Espera pelo texto final. Passou disso, vale o provisório (ou a transcrição do trecho).
const FINAL_WAIT: Duration = Duration::from_millis(900);

/// Nomes e termos que o reconhecimento precisa acertar.
pub fn vocabulary(s: &Settings) -> Vec<String> {
    let mut v = s.my_names();
    for w in s.vocab_list() {
        if !v.iter().any(|x| x.eq_ignore_ascii_case(&w)) {
            v.push(w);
        }
    }
    v.truncate(100);
    v
}

pub fn setup_message(s: &Settings) -> Value {
    let mut tr = json!({ "languageCodes": if s.live_language.is_empty() { json!([]) } else { json!([s.live_language]) } });
    let vocab = vocabulary(s);
    if !vocab.is_empty() {
        tr["customVocabulary"] = json!(vocab);
    }
    json!({ "setup": {
        "model": format!("models/{LIVE_MODEL}"),
        "generationConfig": { "responseModalities": ["TEXT"] },
        // Quem marca o começo e o fim da fala é o Escriba (mais rápido e previsível).
        "realtimeInputConfig": { "automaticActivityDetection": { "disabled": true } },
        "inputAudioTranscription": tr,
    }})
}

#[derive(Debug, PartialEq)]
pub enum Heard {
    Ready,
    Interim(String),
    Final(String),
    TurnDone,
}

pub fn parse_server(v: &Value) -> Vec<Heard> {
    let mut out = Vec::new();
    if v.get("setupComplete").is_some() {
        out.push(Heard::Ready);
    }
    let Some(c) = v.get("serverContent") else { return out };
    let text = |k: &str| c.get(k).and_then(|t| t.get("text")).and_then(Value::as_str).map(str::to_string);
    if let Some(t) = text("interimInputTranscription") {
        out.push(Heard::Interim(t));
    }
    if let Some(t) = text("inputTranscription") {
        out.push(Heard::Final(t));
    }
    if ["turnComplete", "generationComplete"].iter().any(|k| c.get(*k).and_then(Value::as_bool).unwrap_or(false)) {
        out.push(Heard::TurnDone);
    }
    out
}

struct Conn {
    tx: mpsc::UnboundedSender<Value>,
    rx: mpsc::UnboundedReceiver<Heard>,
    born: Instant,
}

async fn connect(s: &Settings) -> Result<Conn, String> {
    let key = settings::secret("gemini").ok_or("Gemini: sem chave de API")?;
    let url = format!("wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key={key}");
    // O erro da conexão pode citar a URL (com a chave): nunca vai para o log.
    let (ws, _) = tokio::time::timeout(Duration::from_secs(6), tokio_tungstenite::connect_async(url))
        .await
        .map_err(|_| "Gemini ao vivo: a conexão demorou demais".to_string())?
        .map_err(|_| "Gemini ao vivo: não conectou".to_string())?;
    let (mut sink, mut stream) = ws.split();
    let (tx, mut out_rx) = mpsc::unbounded_channel::<Value>();
    let (in_tx, mut rx) = mpsc::unbounded_channel::<Heard>();
    tokio::spawn(async move {
        while let Some(v) = out_rx.recv().await {
            if sink.send(Message::Text(v.to_string())).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    tokio::spawn(async move {
        while let Some(Ok(m)) = stream.next().await {
            let raw = match m {
                Message::Text(t) => t.as_bytes().to_vec(),
                Message::Binary(b) => b.to_vec(),
                Message::Close(c) => {
                    if let Some(c) = c {
                        crate::log(format!("Gemini ao vivo fechou: {} {}", c.code, c.reason));
                    }
                    break;
                }
                _ => continue,
            };
            if let Ok(v) = serde_json::from_slice::<Value>(&raw) {
                for h in parse_server(&v) {
                    if in_tx.send(h).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let _ = tx.send(setup_message(s));
    match tokio::time::timeout(Duration::from_secs(6), rx.recv()).await {
        Ok(Some(Heard::Ready)) => Ok(Conn { tx, rx, born: Instant::now() }),
        _ => Err("Gemini ao vivo: a sessão não abriu".into()),
    }
}

/// O reconhecedor de uma reunião: `begin` → `push`… → `end`.
pub struct Stt {
    s: Settings,
    conn: Option<Conn>,
    samples: Vec<i16>,
    interim: String,
    /// O que o Gemini já fechou no meio da fala (numa pausa, por exemplo).
    closed: String,
    streaming: bool,
    /// Depois de falhar ao conectar, espera um pouco antes de tentar de novo.
    retry_at: Option<Instant>,
}

impl Stt {
    pub fn new(s: Settings) -> Self {
        Self { s, conn: None, samples: Vec::new(), interim: String::new(), closed: String::new(), streaming: false, retry_at: None }
    }

    fn alive(&self) -> bool {
        self.conn.as_ref().is_some_and(|c| !c.tx.is_closed() && !c.rx.is_closed() && c.born.elapsed() < MAX_AGE)
    }

    /// Deixa a conexão pronta antes de alguém falar.
    pub async fn warm(&mut self) {
        if self.s.live_stt != "gemini" || self.alive() || self.retry_at.is_some_and(|t| Instant::now() < t) {
            return;
        }
        match connect(&self.s).await {
            Ok(c) => {
                self.conn = Some(c);
                self.retry_at = None;
            }
            Err(e) => {
                crate::log(e);
                self.conn = None;
                self.retry_at = Some(Instant::now() + Duration::from_secs(20));
            }
        }
    }

    pub async fn begin(&mut self, pre: &[i16]) {
        self.samples.clear();
        self.interim.clear();
        self.closed.clear();
        self.warm().await;
        self.streaming = self.alive();
        if let Some(c) = self.conn.as_mut() {
            while c.rx.try_recv().is_ok() {}
            let _ = c.tx.send(json!({ "realtimeInput": { "activityStart": {} } }));
        }
        self.push(pre);
    }

    /// Manda mais um pedaço; devolve o texto provisório quando muda.
    pub fn push(&mut self, chunk: &[i16]) -> Option<String> {
        self.samples.extend_from_slice(chunk);
        let c = self.conn.as_mut().filter(|_| self.streaming)?;
        let bytes: Vec<u8> = chunk.iter().flat_map(|v| v.to_le_bytes()).collect();
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        if c.tx.send(json!({ "realtimeInput": { "audio": { "data": data, "mimeType": "audio/pcm;rate=16000" } } })).is_err() {
            self.streaming = false;
            return None;
        }
        let mut changed = None;
        while let Ok(h) = c.rx.try_recv() {
            match h {
                Heard::Interim(t) => self.interim = t,
                Heard::Final(t) => {
                    self.closed.push_str(&t);
                    self.interim.clear();
                }
                _ => continue,
            }
            changed = Some(format!("{}{}", self.closed, self.interim));
        }
        changed
    }

    /// A pessoa parou de falar: o texto definitivo.
    pub async fn end(&mut self, before: &str) -> Result<String, String> {
        if self.streaming {
            if let Some(c) = self.conn.as_mut() {
                let _ = c.tx.send(json!({ "realtimeInput": { "activityEnd": {} } }));
                let mut limit = Instant::now() + FINAL_WAIT;
                let mut turn_done = false;
                let mut text = std::mem::take(&mut self.closed);
                let mut fresh = false;
                loop {
                    // Com texto na mão, só espera um possível resto curtinho.
                    let wait = match (text.is_empty(), fresh) {
                        (true, _) => limit.saturating_duration_since(Instant::now()),
                        (false, false) => limit.saturating_duration_since(Instant::now()).min(Duration::from_millis(600)),
                        (false, true) => Duration::from_millis(120),
                    };
                    match tokio::time::timeout(wait, c.rx.recv()).await {
                        Ok(Some(Heard::Final(t))) => {
                            text.push_str(&t);
                            fresh = true;
                        }
                        Ok(Some(Heard::TurnDone)) if !text.trim().is_empty() => break,
                        Ok(Some(Heard::TurnDone)) => {
                            // Fechou sem texto: só um instante para um texto atrasado.
                            turn_done = true;
                            limit = limit.min(Instant::now() + Duration::from_millis(300));
                        }
                        Ok(Some(Heard::Interim(t))) => self.interim = t,
                        Ok(Some(_)) => {}
                        Ok(None) | Err(_) => break,
                    }
                }
                if !fresh && !text.is_empty() && !self.interim.is_empty() {
                    text.push_str(&self.interim); // o fim da frase ainda estava provisório
                }
                let text = text.trim().to_string();
                if !text.is_empty() {
                    return Ok(text);
                }
                let interim = self.interim.trim().to_string();
                if !interim.is_empty() {
                    // Ele ouviu tudo, só não fechou: o provisório já é a frase inteira.
                    crate::log("Gemini ao vivo: usei o texto provisório".into());
                    self.conn = None; // o final atrasado não pode cair na próxima fala
                    return Ok(interim);
                }
                if turn_done {
                    return Ok(String::new()); // era só um som, sem fala
                }
                crate::log(format!("Gemini ao vivo: sem texto final em {:.1} s de áudio, transcrevendo o trecho", self.samples.len() as f32 / RATE as f32));
                self.conn = None;
            }
        }
        batch(&self.s, &self.samples, before).await
    }
}

/// Transcreve a fala inteira de uma vez; se o escolhido falhar, tenta os outros com chave.
pub async fn batch(s: &Settings, samples: &[i16], before: &str) -> Result<String, String> {
    let mut order = vec![s.live_stt.as_str()];
    order.extend(["gemini", "groq", "openai"].into_iter().filter(|p| *p != s.live_stt));
    let mut errors = Vec::new();
    for p in order {
        let Some(key) = settings::secret(p) else {
            if p == s.live_stt {
                errors.push(format!("{}: sem chave de API", crate::ai::provider_label(p)));
            }
            continue;
        };
        let r = tokio::time::timeout(Duration::from_secs(5), one(s, p, &key, samples, before)).await;
        match r.unwrap_or_else(|_| Err(format!("{}: a transcrição demorou demais", crate::ai::provider_label(p)))) {
            Ok(t) => return Ok(t),
            Err(e) => {
                crate::log(format!("ao vivo: {e}"));
                errors.push(e);
            }
        }
    }
    Err(errors.join(" | "))
}

async fn one(s: &Settings, provider: &str, key: &str, samples: &[i16], before: &str) -> Result<String, String> {
    let vocab = vocabulary(s);
    if provider != "gemini" {
        let model = if provider == "groq" { "whisper-large-v3" } else { "gpt-4o-transcribe" };
        let prompt = crate::transcribe::context_prompt("entrevista", &vocab, before);
        let segs = crate::transcribe::whisper_block(provider, key, model, samples, &prompt).await?;
        return Ok(segs.into_iter().map(|(_, _, t)| t).collect::<Vec<_>>().join(" "));
    }
    let data = base64::engine::general_purpose::STANDARD.encode(audio::wav_bytes(samples));
    let ask = format!(
        "Transcreva exatamente o que é dito neste áudio, no idioma falado, com pontuação. Responda só com a transcrição. Se não houver fala, responda com uma linha vazia.\nNomes e termos possíveis: {}.\nO que foi dito antes (não repita): {before}",
        vocab.join(", ")
    );
    let body = json!({
        "contents": [{ "role": "user", "parts": [{ "inlineData": { "mimeType": "audio/wav", "data": data } }, { "text": ask }] }],
        "generationConfig": { "temperature": 0, "thinkingConfig": { "thinkingLevel": "minimal" } },
    });
    let r = crate::ai::client(15)
        .post(format!("https://generativelanguage.googleapis.com/v1beta/models/{GEMINI_BATCH}:generateContent"))
        .header("x-goog-api-key", key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Gemini: {e}"))?;
    if !r.status().is_success() {
        return Err(crate::ai::http_error("Gemini", r).await);
    }
    let v: Value = r.json().await.map_err(|e| format!("Gemini: {e}"))?;
    Ok(crate::ai::gemini_text(&v).trim().to_string())
}

// ── Começo e fim de cada fala ────────────────────────────────────────────────

/// 30 ms.
pub const FRAME: usize = (RATE as usize * 30) / 1000;
/// Silêncio que encerra uma fala (~660 ms).
const QUIET_END: u32 = 22;
/// Áudio guardado antes do começo, para não cortar a primeira sílaba (~360 ms).
const PRE: usize = FRAME * 12;
/// Uma fala longa é cortada aqui (~40 s).
const MAX_FRAMES: u32 = 1333;
/// Som mínimo para ser fala (~240 ms). Um estalo nem chega ao reconhecedor: ele
/// deixaria a sessão do Gemini sem fechar a pergunta seguinte.
const MIN_VOICED: u32 = 8;

#[derive(Debug, PartialEq)]
pub enum Voice {
    Start(Vec<i16>),
    Audio(Vec<i16>),
    End,
}

pub struct Vad {
    noise: f64,
    speaking: bool,
    hot: u32,
    quiet: u32,
    voiced: u32,
    frames: u32,
    pre: Vec<i16>,
    /// Já passou do mínimo e foi anunciada com `Start`.
    confirmed: bool,
}

impl Vad {
    pub fn new() -> Self {
        Self { noise: 30.0, speaking: false, hot: 0, quiet: 0, voiced: 0, frames: 0, pre: Vec::new(), confirmed: false }
    }

    pub fn feed(&mut self, frame: &[i16]) -> Option<Voice> {
        let level = audio::rms(frame);
        // O som do PC tem silêncio limpo: dá para ouvir quem fala baixo. No meio da
        // fala o limite cai, para um fim de palavra fraco não cortar a pergunta.
        let start = (self.noise * 3.0).clamp(45.0, 900.0);
        let loud = level > if self.speaking { start * 0.5 } else { start };
        if !self.speaking {
            self.pre.extend_from_slice(frame);
            if self.pre.len() > PRE {
                self.pre.drain(..self.pre.len() - PRE);
            }
            if loud {
                self.hot += 1;
            } else {
                self.hot = 0;
                self.noise = self.noise * 0.95 + level * 0.05;
            }
            if self.hot < 3 {
                return None;
            }
            (self.speaking, self.confirmed) = (true, false);
            (self.quiet, self.voiced, self.frames) = (0, 3, 3);
            return None;
        }
        self.frames += 1;
        if loud {
            self.quiet = 0;
            self.voiced += 1;
        } else {
            self.quiet += 1;
        }
        if self.quiet >= QUIET_END || self.frames >= MAX_FRAMES {
            self.speaking = false;
            self.hot = 0;
            if !self.confirmed {
                self.pre.drain(..self.pre.len().saturating_sub(PRE));
                return None;
            }
            return Some(Voice::End);
        }
        if !self.confirmed {
            self.pre.extend_from_slice(frame);
            if self.voiced < MIN_VOICED {
                return None;
            }
            self.confirmed = true;
            return Some(Voice::Start(std::mem::take(&mut self.pre)));
        }
        Some(Voice::Audio(frame.to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vad_finds_one_utterance_and_keeps_the_start() {
        let mut v = Vad::new();
        let (quiet, loud) = (vec![0i16; FRAME], vec![3000i16; FRAME]);
        let mut ev = Vec::new();
        // Uma pausa curta no meio não corta a pergunta.
        for (f, n) in [(&quiet, 20), (&loud, 30), (&quiet, 10), (&loud, 20), (&quiet, 30)] {
            for _ in 0..n {
                ev.extend(v.feed(f));
            }
        }
        assert!(matches!(&ev[0], Voice::Start(p) if p.len() == PRE + FRAME * (MIN_VOICED as usize - 3)));
        assert_eq!(ev.iter().filter(|e| matches!(e, Voice::Start(_))).count(), 1);
        assert_eq!(ev.last(), Some(&Voice::End));
    }

    #[test]
    fn vad_keeps_a_quiet_speaker_in_one_piece() {
        let mut v = Vad::new();
        let mut ev = Vec::new();
        // Voz baixa, com um trecho mais fraco e longo no meio.
        for (level, n) in [(0i16, 40), (70, 30), (35, 25), (70, 20), (0, 30)] {
            for _ in 0..n {
                ev.extend(v.feed(&vec![level; FRAME]));
            }
        }
        assert_eq!(ev.iter().filter(|e| matches!(e, Voice::Start(_))).count(), 1);
        assert_eq!(ev.last(), Some(&Voice::End));
    }

    #[test]
    fn vad_ignores_a_click_and_hears_the_question_after_it() {
        let mut v = Vad::new();
        let mut ev = Vec::new();
        for (level, n) in [(0i16, 20), (4000, 4), (0, 40), (3000, 30), (0, 30)] {
            for _ in 0..n {
                ev.extend(v.feed(&vec![level; FRAME]));
            }
        }
        assert!(matches!(&ev[0], Voice::Start(p) if p.iter().all(|x| *x != 4000)));
        assert_eq!(ev.iter().filter(|e| matches!(e, Voice::Start(_))).count(), 1);
        assert_eq!(ev.last(), Some(&Voice::End));
    }

    #[test]
    fn reads_live_messages() {
        assert_eq!(parse_server(&json!({ "setupComplete": {} })), vec![Heard::Ready]);
        let v = json!({ "serverContent": { "interimInputTranscription": { "text": "Dani" } } });
        assert_eq!(parse_server(&v), vec![Heard::Interim("Dani".into())]);
        let v = json!({ "serverContent": { "inputTranscription": { "text": "Daniel?" }, "turnComplete": true } });
        assert_eq!(parse_server(&v), vec![Heard::Final("Daniel?".into()), Heard::TurnDone]);
    }

    #[test]
    fn names_go_first_in_the_vocabulary() {
        let s = Settings { live_names: "Daniel, Levi".into(), vocabulary: "React Native\nlevi".into(), ..Default::default() };
        assert_eq!(vocabulary(&s), vec!["Daniel", "Levi", "React Native"]);
        assert_eq!(setup_message(&s)["setup"]["inputAudioTranscription"]["customVocabulary"][0], "Daniel");
    }
}
