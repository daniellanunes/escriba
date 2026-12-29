//! Respostas ao vivo: escuta os outros da reunião (o som do PC), entende cada
//! fala e mostra na janelinha o que responder. Não grava nada e é separado da
//! gravação para ata.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::mpsc;

use crate::audio::{self, Shared, RATE};
use crate::live_ai;
use crate::live_stt::{Stt, Vad, Voice, FRAME};
use crate::{detect, settings, settings::Settings};

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub seq: u64,
    pub question: String,
    pub answer: String,
    pub topics: Vec<String>,
    pub done: bool,
    pub by: String,
    /// Do fim da pergunta até a resposta começar a aparecer.
    pub ms: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveState {
    pub running: bool,
    pub platform: String,
    pub label: String,
    pub error: String,
    pub cards: Vec<Card>,
}

struct Run {
    stop: Arc<AtomicBool>,
    platform: String,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static CARDS: Mutex<Vec<Card>> = Mutex::new(Vec::new());
static ERROR: Mutex<String> = Mutex::new(String::new());
static DISMISSED: Mutex<Option<String>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn state() -> LiveState {
    let platform = lock(&RUN).as_ref().map(|r| r.platform.clone());
    LiveState {
        running: platform.is_some(),
        label: platform.as_deref().map(detect::label_of).unwrap_or_default().into(),
        platform: platform.unwrap_or_default(),
        error: lock(&ERROR).clone(),
        cards: lock(&CARDS).clone(),
    }
}

fn changed() {
    crate::emit("live-state", &state());
}

fn set_error(e: &str) {
    let mut g = lock(&ERROR);
    if *g == e {
        return;
    }
    *g = e.into();
    drop(g);
    changed();
}

/// Começa a escutar. `platform` vazio = a reunião aberta agora.
pub fn start(platform: Option<String>) -> Result<(), String> {
    let s = settings::load();
    let platform = platform.or_else(|| detect::snapshot(&s.detect_apps).0.map(|d| d.platform)).unwrap_or_else(|| "manual".into());
    let mut run = lock(&RUN);
    if run.is_some() {
        return Ok(());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::unbounded_channel();
    let flag = stop.clone();
    std::thread::Builder::new().name("escriba-live".into()).spawn(move || capture(flag, tx)).map_err(|e| e.to_string())?;
    *run = Some(Run { stop, platform: platform.clone() });
    drop(run);
    lock(&CARDS).clear();
    lock(&ERROR).clear();
    *lock(&DISMISSED) = None;
    tauri::async_runtime::spawn(converse(rx));
    crate::log(format!("respostas ao vivo: escutando ({platform})"));
    changed();
    Ok(())
}

/// Para. `by_user` = não volta sozinho enquanto for a mesma reunião.
pub fn stop(by_user: bool) {
    let Some(r) = lock(&RUN).take() else { return };
    r.stop.store(true, Ordering::SeqCst);
    if by_user && r.platform != "manual" {
        *lock(&DISMISSED) = Some(r.platform);
    }
    live_ai::cool();
    crate::log("respostas ao vivo: parou".into());
    changed();
}

/// O som do PC, em falas separadas. Reabre se a saída de áudio mudar (ex.: fone).
fn capture(stop: Arc<AtomicBool>, tx: mpsc::UnboundedSender<Voice>) {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let mut vad = Vad::new();
    let mut pending: Vec<i16> = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        let buf: Shared = Arc::new(Mutex::new(Vec::new()));
        let device = host.default_output_device();
        let name = device.as_ref().and_then(|d| d.name().ok()).unwrap_or_default();
        #[cfg(not(target_os = "macos"))]
        let stream = device.ok_or_else(|| "nenhuma saída de áudio".to_string()).and_then(|d| audio::open_capture(&d, buf.clone(), true));
        // No Mac quem escuta o sistema é o ajudante nativo, como na gravação.
        #[cfg(target_os = "macos")]
        let stream = crate::macos::capture_system(buf.clone());
        if let Err(e) = &stream {
            crate::log(format!("ao vivo, som do PC: {e}"));
            set_error("Não consegui escutar o som do PC. Confira o fone ou a caixa de som.");
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        let (mut heard, mut checked) = (Instant::now(), Instant::now());
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(30));
            let got = std::mem::take(&mut *lock(&buf));
            if !got.is_empty() {
                heard = Instant::now();
                pending.extend(audio::to_i16(&got, got.len()));
            } else if heard.elapsed() > Duration::from_millis(120) {
                // Sem nada tocando o Windows não manda áudio: isso é silêncio.
                let n = (heard.elapsed().as_secs_f64() * f64::from(RATE)) as usize;
                pending.extend(std::iter::repeat_n(0i16, n));
                heard = Instant::now();
            }
            let whole = pending.len() / FRAME * FRAME;
            for f in pending.drain(..whole).collect::<Vec<_>>().chunks(FRAME) {
                if let Some(v) = vad.feed(f) {
                    if tx.send(v).is_err() {
                        return;
                    }
                }
            }
            if checked.elapsed() > Duration::from_secs(3) {
                checked = Instant::now();
                let now = host.default_output_device().and_then(|d| d.name().ok()).unwrap_or_default();
                if now != name {
                    crate::log("ao vivo: a saída de áudio mudou".into());
                    break;
                }
            }
        }
    }
}

/// A conversa: transcreve cada fala e pede a resposta sem travar a próxima.
async fn converse(mut rx: mpsc::UnboundedReceiver<Voice>) {
    let mut stt = Stt::new(settings::load());
    stt.warm().await;
    live_ai::warm(&settings::load());
    let mut lines: Vec<String> = Vec::new();
    let mut seq = 0u64;
    while let Some(v) = rx.recv().await {
        match v {
            Voice::Start(pre) => {
                crate::emit("live-hearing", &true);
                stt.begin(&pre).await;
            }
            Voice::Audio(a) => {
                if let Some(t) = stt.push(&a) {
                    crate::emit("live-heard", &t);
                }
            }
            Voice::End => {
                let ended = Instant::now();
                crate::emit("live-hearing", &false);
                let before = lines.last().cloned().unwrap_or_default();
                let text = match stt.end(&before).await {
                    Ok(t) => t,
                    Err(e) => {
                        set_error(&e);
                        continue;
                    }
                };
                if text.is_empty() || crate::transcribe::is_noise(&text) {
                    continue;
                }
                crate::emit("live-heard", &text);
                seq += 1;
                let s = settings::load();
                let answered: Vec<(String, String)> = {
                    let g = lock(&CARDS);
                    g.iter().skip(g.len().saturating_sub(4)).filter(|c| c.done).map(|c| (c.question.clone(), c.answer.clone())).collect()
                };
                let user = live_ai::request(&s, &lines, &answered, &text);
                lines.push(text);
                if lines.len() > 14 {
                    lines.remove(0);
                }
                tauri::async_runtime::spawn(reply(s, seq, user, ended));
                stt.warm().await; // se a conexão caiu, já deixa outra pronta
            }
        }
    }
}

/// Guarda (ou atualiza) o cartão, na ordem das falas.
fn put(card: Card) {
    let mut g = lock(&CARDS);
    match g.iter_mut().find(|c| c.seq == card.seq) {
        Some(c) => *c = card.clone(),
        None => {
            g.push(card.clone());
            g.sort_by_key(|c| c.seq);
            if g.len() > 60 {
                g.remove(0);
            }
        }
    }
    drop(g);
    crate::emit("live-card", &card);
}

async fn reply(s: Settings, seq: u64, user: String, ended: Instant) {
    let mut card = Card { seq, ..Default::default() };
    let r = live_ai::answer(&s, &user, |raw| {
        let p = live_ai::parse(raw);
        if p.for_me == Some(true) && !p.answer.is_empty() {
            if card.ms == 0 {
                card.ms = ended.elapsed().as_millis() as u64;
            }
            (card.question, card.answer, card.topics) = (p.question, p.answer, p.topics);
            if lock(&RUN).is_some() {
                put(card.clone());
            }
        }
    })
    .await;
    live_ai::warm(&s);
    if lock(&RUN).is_none() {
        live_ai::cool();
        return;
    }
    match r {
        Ok((_, by)) => {
            if !card.answer.is_empty() {
                card.done = true;
                card.by = by;
                put(card);
            }
            set_error("");
        }
        Err(e) => set_error(&e),
    }
}

/// Com as respostas ligadas, abre sozinho quando uma reunião começa e fecha quando acaba.
pub fn watch() {
    std::thread::Builder::new()
        .name("escriba-live-detect".into())
        .spawn(|| {
            let (mut seen, mut gone) = (0u32, 0u32);
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let s = settings::load();
                let platform = lock(&RUN).as_ref().map(|r| r.platform.clone());
                if let Some(p) = platform {
                    seen = 0;
                    if p == "manual" {
                        continue;
                    }
                    let (_, mic, running) = detect::snapshot(&s.detect_apps);
                    let running = if running.is_empty() { detect::running() } else { running };
                    gone = if detect::still_on(&p, &mic, &running) { 0 } else { gone + 1 };
                    if gone >= 4 {
                        gone = 0;
                        stop(false);
                        crate::hide_answers();
                    }
                    continue;
                }
                if !s.live_enabled {
                    seen = 0;
                    continue;
                }
                match detect::snapshot(&s.detect_apps).0 {
                    Some(d) => {
                        gone = 0;
                        if lock(&DISMISSED).as_deref() == Some(d.platform.as_str()) {
                            continue;
                        }
                        seen += 1;
                        if seen >= 2 {
                            seen = 0;
                            crate::show_answers();
                            if let Err(e) = start(Some(d.platform)) {
                                set_error(&e);
                            }
                        }
                    }
                    None => {
                        seen = 0;
                        gone += 1;
                        if gone >= 3 {
                            gone = 0;
                            *lock(&DISMISSED) = None;
                        }
                    }
                }
            }
        })
        .expect("thread das respostas");
}

// ── Lugar da janelinha ───────────────────────────────────────────────────────

/// Posição e tamanho em pixels reais (valem em qualquer monitor).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

fn place_file() -> std::path::PathBuf {
    settings::data_dir().join("respostas-janela.json")
}

pub fn load_place() -> Option<Place> {
    serde_json::from_str(&std::fs::read_to_string(place_file()).ok()?).ok()
}

/// Salva meio segundo depois do último movimento.
pub fn save_place(p: Place) {
    static TURN: AtomicU64 = AtomicU64::new(0);
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        if TURN.load(Ordering::SeqCst) == turn {
            let _ = std::fs::write(place_file(), serde_json::to_vec(&p).unwrap_or_default());
        }
    });
}

/// A barra de arrastar ainda aparece em algum monitor (x, y, largura, altura)?
pub fn reachable(p: &Place, monitors: &[(i32, i32, u32, u32)]) -> bool {
    let (cx, cy) = (p.x + p.w as i32 / 2, p.y + 16);
    monitors.iter().any(|(x, y, w, h)| cx >= *x && cx < x + *w as i32 && cy >= *y && cy < y + *h as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_on_a_missing_monitor_is_not_reachable() {
        let two = [(0, 0, 1920, 1080), (-1920, 0, 1920, 1080)];
        let p = Place { x: -1200, y: 0, w: 460, h: 230 };
        assert!(reachable(&p, &two));
        assert!(!reachable(&p, &two[..1]));
    }

    /// Fala de verdade (WAV 16 kHz) → transcrição → resposta, no ritmo real.
    /// `LIVE_WAVS=pasta LIVE_STT=gemini LIVE_AI=gemini cargo test real_live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_live_pipeline() {
        let var = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
        let s = Settings {
            live_stt: var("LIVE_STT", "gemini"),
            live_ai: var("LIVE_AI", "gemini"),
            live_model: var("LIVE_MODEL", ""),
            live_mode: var("LIVE_MODE", "interview"),
            live_names: "Daniel, Levi".into(),
            live_profile: std::fs::read_to_string(var("LIVE_PROFILE", "")).unwrap_or_default(),
            vocabulary: "React Native, Kotlin, Swift, Jarvis".into(),
            ..Default::default()
        };
        let mut files: Vec<_> = std::fs::read_dir(var("LIVE_WAVS", "")).unwrap().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
        files.sort();
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let mut stt = Stt::new(s.clone());
            let t = Instant::now();
            stt.warm().await;
            live_ai::warm(&s);
            println!("conexão: {} ms", t.elapsed().as_millis());
            tokio::time::sleep(Duration::from_secs(3)).await;
            let mut lines: Vec<String> = Vec::new();
            for f in files {
                println!("\n── {}", f.file_name().unwrap().to_string_lossy());
                let mut samples = audio::read_range(&f, 0, audio::samples_in(&f));
                samples.extend(vec![0i16; RATE as usize]);
                let mut vad = Vad::new();
                for frame in samples.chunks_exact(FRAME) {
                    tokio::time::sleep(Duration::from_millis(28)).await;
                    match vad.feed(frame) {
                        Some(Voice::Start(p)) => stt.begin(&p).await,
                        Some(Voice::Audio(a)) => {
                            stt.push(&a);
                        }
                        Some(Voice::End) => {
                            let end = Instant::now();
                            let text = stt.end("").await;
                            println!("ouviu ({} ms): {text:?}", end.elapsed().as_millis());
                            let Ok(text) = text else { continue };
                            let user = live_ai::request(&s, &lines, &[], &text);
                            lines.push(text);
                            let mut first = 0;
                            let r = live_ai::answer(&s, &user, |raw| {
                                if first == 0 && !live_ai::parse(raw).answer.is_empty() {
                                    first = end.elapsed().as_millis();
                                }
                            })
                            .await;
                            live_ai::warm(&s);
                            println!("começou {first} ms · completo {} ms\n{r:?}", end.elapsed().as_millis());
                        }
                        None => {}
                    }
                }
            }
            live_ai::cool();
        });
    }

    /// O som de verdade do PC: toca os WAVs de LIVE_WAVS e transcreve o que o
    /// loopback ouviu. `cargo test --lib real_loopback -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_loopback() {
        let dir = std::env::var("LIVE_WAVS").unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let s2 = stop.clone();
        std::thread::spawn(move || capture(s2, tx));
        let s3 = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            let ps = format!("Get-ChildItem '{dir}/*.wav' | Sort-Object Name | ForEach-Object {{ (New-Object Media.SoundPlayer $_.FullName).PlaySync(); Start-Sleep 2 }}");
            let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ps]).status();
            std::thread::sleep(Duration::from_secs(1));
            s3.store(true, Ordering::SeqCst);
        });
        let s = Settings { live_stt: "gemini".into(), live_names: "Daniel, Levi".into(), vocabulary: "React Native, Kotlin".into(), ..Default::default() };
        tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async {
            let mut stt = Stt::new(s);
            stt.warm().await;
            let t0 = Instant::now();
            let at = || t0.elapsed().as_millis();
            while let Some(v) = rx.recv().await {
                match v {
                    Voice::Start(p) => {
                        println!("{} começo", at());
                        stt.begin(&p).await;
                    }
                    Voice::Audio(a) => {
                        stt.push(&a);
                    }
                    Voice::End => {
                        let e = Instant::now();
                        let r = stt.end("").await;
                        println!("{} ouviu ({} ms): {r:?}", at(), e.elapsed().as_millis());
                    }
                }
            }
        });
    }

    /// Só a transcrição, com o áudio dos WAVs em tempo real e na mesma fila do app.
    /// `cargo test --lib real_transcription -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_transcription() {
        let mut files: Vec<_> = std::fs::read_dir(std::env::var("LIVE_WAVS").unwrap()).unwrap().flatten().map(|f| f.path()).collect();
        files.sort();
        let s = Settings { live_stt: "gemini".into(), live_names: "Daniel, Levi".into(), vocabulary: "React Native, Kotlin".into(), ..Default::default() };
        tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async {
            let mut stt = Stt::new(s);
            stt.warm().await;
            let (tx, mut rx) = mpsc::unbounded_channel();
            std::thread::spawn(move || {
                let mut vad = Vad::new();
                for f in files {
                    let mut samples = audio::read_range(&f, 0, audio::samples_in(&f));
                    samples.extend(vec![0i16; RATE as usize * 3 / 2]);
                    for frame in samples.chunks_exact(FRAME) {
                        std::thread::sleep(Duration::from_millis(29));
                        if let Some(v) = vad.feed(frame) {
                            let _ = tx.send((Instant::now(), v));
                        }
                    }
                }
            });
            while let Some((at, v)) = rx.recv().await {
                match v {
                    Voice::Start(p) => stt.begin(&p).await,
                    Voice::Audio(a) => {
                        stt.push(&a);
                    }
                    Voice::End => {
                        let r = stt.end("").await;
                        println!("ouviu ({} ms depois da fala): {r:?}", at.elapsed().as_millis());
                        stt.warm().await;
                    }
                }
            }
        });
    }
}
