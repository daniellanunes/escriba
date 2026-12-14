//! O estado da gravação (uma por vez) e o vigia que detecta reuniões.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::audio::{self, Control, Recorded};
use crate::detect::{self, Detected};
use crate::meetings::{self, Meeting};
use crate::settings;

struct Active {
    id: String,
    platform: String,
    ctl: Arc<Control>,
    thread: std::thread::JoinHandle<Result<Recorded, String>>,
    started: Instant,
    paused_at: Option<Instant>,
    paused_total: Duration,
    /// Começou sozinho (detecção) — pode parar sozinho quando a reunião acabar.
    auto: bool,
}

impl Active {
    fn elapsed(&self) -> u64 {
        let paused = self.paused_total + self.paused_at.map(|p| p.elapsed()).unwrap_or_default();
        self.started.elapsed().saturating_sub(paused).as_secs()
    }
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
/// Reunião detectada esperando o usuário (modo "perguntar").
static DETECTED: Mutex<Option<Detected>> = Mutex::new(None);
/// Plataforma que o usuário mandou ignorar (até a reunião acabar).
static DISMISSED: Mutex<Option<String>> = Mutex::new(None);
/// A reunião acabou mas a gravação segue (modo "perguntar ao acabar").
static ENDED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecState {
    /// "idle" | "detected" | "recording" | "paused" | "naming".
    pub status: String,
    pub id: String,
    pub platform: String,
    pub label: String,
    pub title_hint: String,
    pub elapsed_secs: u64,
    pub keep_audio: bool,
    /// A chamada terminou e a gravação continua (perguntar se para).
    pub meeting_ended: bool,
    pub auto: bool,
}

/// A reunião mais recente esperando um título.
fn naming() -> Option<Meeting> {
    meetings::list().into_iter().find(|m| m.status == "naming")
}

pub fn state() -> RecState {
    let s = settings::load();
    if let Some(a) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let m = meetings::load(&a.id).unwrap_or_default();
        return RecState {
            status: if a.paused_at.is_some() { "paused".into() } else { "recording".into() },
            id: a.id.clone(),
            platform: a.platform.clone(),
            label: detect::label_of(&a.platform).into(),
            title_hint: m.title_hint,
            elapsed_secs: a.elapsed(),
            keep_audio: s.keep_audio,
            meeting_ended: ENDED.load(Ordering::SeqCst),
            auto: a.auto,
        };
    }
    if let Some(m) = naming() {
        return RecState {
            status: "naming".into(),
            id: m.id.clone(),
            platform: m.platform.clone(),
            label: detect::label_of(&m.platform).into(),
            title_hint: m.title_hint.clone(),
            elapsed_secs: m.duration_secs,
            keep_audio: s.keep_audio,
            ..Default::default()
        };
    }
    if let Some(d) = DETECTED.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return RecState { status: "detected".into(), platform: d.platform, label: d.label, title_hint: d.title_hint, keep_audio: s.keep_audio, ..Default::default() };
    }
    RecState { status: "idle".into(), keep_audio: s.keep_audio, ..Default::default() }
}

pub fn is_recording() -> bool {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Começa a gravar. `platform` vazio = a reunião detectada agora (ou "manual").
pub fn start(platform: Option<String>, title_hint: Option<String>, auto: bool) -> Result<Meeting, String> {
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if active.is_some() {
        return Err("Já existe uma gravação em andamento.".into());
    }
    let det = DETECTED.lock().unwrap_or_else(|e| e.into_inner()).take();
    let platform = platform.filter(|p| !p.is_empty()).or_else(|| det.as_ref().map(|d| d.platform.clone())).unwrap_or_else(|| "manual".into());
    let hint = title_hint.filter(|t| !t.trim().is_empty()).or_else(|| det.as_ref().map(|d| d.title_hint.clone())).unwrap_or_default();
    let now = chrono::Local::now();
    let id = now.format("%Y%m%d-%H%M%S").to_string();
    let m = Meeting {
        id: id.clone(),
        title: String::new(),
        platform: platform.clone(),
        started: now.timestamp(),
        status: "recording".into(),
        title_hint: hint.trim().to_string(),
        keep_audio: settings::load().keep_audio,
        ..Default::default()
    };
    meetings::save(&m)?;
    let ctl = Arc::new(Control { stop: AtomicBool::new(false), paused: AtomicBool::new(false) });
    let dir = meetings::dir_of(&id);
    let mic = settings::load().mic_device;
    let thread = {
        let ctl = ctl.clone();
        std::thread::Builder::new()
            .name("escriba-rec".into())
            .spawn(move || {
                let mut last = Instant::now();
                audio::record(dir, mic, ctl, |lv| {
                    if last.elapsed() >= Duration::from_millis(90) {
                        last = Instant::now();
                        crate::emit("level", &lv);
                    }
                })
            })
            .map_err(|e| e.to_string())?
    };
    ENDED.store(false, Ordering::SeqCst);
    *active = Some(Active { id, platform, ctl, thread, started: Instant::now(), paused_at: None, paused_total: Duration::ZERO, auto });
    drop(active);
    crate::log(format!("gravando ({})", m.platform));
    crate::state_changed();
    Ok(m)
}

pub fn set_paused(paused: bool) -> Result<(), String> {
    let mut g = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    let a = g.as_mut().ok_or("Nada sendo gravado.")?;
    a.ctl.paused.store(paused, Ordering::SeqCst);
    match (paused, a.paused_at) {
        (true, None) => a.paused_at = Some(Instant::now()),
        (false, Some(p)) => {
            a.paused_total += p.elapsed();
            a.paused_at = None;
        }
        _ => {}
    }
    drop(g);
    crate::state_changed();
    Ok(())
}

/// Para a gravação; a reunião fica esperando o título ("naming").
pub fn stop() -> Result<Meeting, String> {
    let a = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).take().ok_or("Nada sendo gravado.")?;
    a.ctl.stop.store(true, Ordering::SeqCst);
    // A chamada pode continuar: não detecta (nem grava sozinho) de novo até ela acabar.
    if a.platform != "manual" && a.platform != "api" {
        *DISMISSED.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.platform.clone());
    }
    let rec = a.thread.join().map_err(|_| "A gravação travou.".to_string())?;
    ENDED.store(false, Ordering::SeqCst);
    let r = match rec {
        Ok(r) => meetings::update(&a.id, |m| {
            m.status = "naming".into();
            m.ended = chrono::Local::now().timestamp();
            m.duration_secs = u64::from(r.samples / audio::RATE);
            m.sources = r.sources.clone();
        }),
        Err(e) => {
            let _ = meetings::update(&a.id, |m| {
                m.status = "error".into();
                m.error = e.clone();
            });
            Err(e)
        }
    };
    crate::state_changed();
    r
}

/// O usuário deu o título: processa.
pub fn finalize(id: &str, title: &str, keep_audio: bool) -> Result<Meeting, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Dê um título para a reunião.".into());
    }
    let m = meetings::update(id, |m| {
        m.title = title.chars().take(120).collect();
        m.keep_audio = keep_audio;
        m.status = "transcribing".into();
        m.progress = "Na fila…".into();
    })?;
    crate::pipeline::spawn(id.to_string(), false);
    crate::state_changed();
    Ok(m)
}

pub fn discard(id: &str) -> Result<(), String> {
    meetings::delete(id)?;
    crate::state_changed();
    Ok(())
}

pub fn dismiss() {
    if let Some(d) = DETECTED.lock().unwrap_or_else(|e| e.into_inner()).take() {
        *DISMISSED.lock().unwrap_or_else(|e| e.into_inner()) = Some(d.platform);
    }
    crate::state_changed();
}

/// Uma gravação cortada por um travamento vira "naming" com o que deu tempo de gravar.
pub fn recover() {
    for m in meetings::list() {
        let dir = meetings::dir_of(&m.id);
        match m.status.as_str() {
            "recording" => {
                let a = audio::repair(&audio::mic_path(&dir)).unwrap_or(0);
                let b = audio::repair(&audio::pc_path(&dir)).unwrap_or(0);
                let secs = u64::from(a.max(b) / audio::RATE);
                if secs < 2 {
                    let _ = meetings::delete(&m.id);
                    continue;
                }
                let _ = meetings::update(&m.id, |m| {
                    m.status = "naming".into();
                    m.duration_secs = secs;
                    m.ended = m.started + secs as i64;
                });
            }
            "transcribing" | "reviewing" | "writing" => {
                if m.title.is_empty() {
                    let _ = meetings::update(&m.id, |m| m.status = "naming".into());
                } else {
                    crate::pipeline::spawn(m.id.clone(), false);
                }
            }
            _ => {}
        }
    }
}

/// O vigia: a cada 2 s olha quem usa o microfone.
pub fn watch() {
    std::thread::Builder::new()
        .name("escriba-detect".into())
        .spawn(|| {
            let mut seen = 0u32;
            let mut gone = 0u32;
            let mut ended = 0u32;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let s = settings::load();
                let active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|a| (a.platform.clone(), a.auto));
                if let Some((platform, _auto)) = active {
                    seen = 0;
                    if platform == "manual" || platform == "api" {
                        continue;
                    }
                    let (_, mic, running) = detect::snapshot(&s.detect_apps);
                    let running = if running.is_empty() { detect::running() } else { running };
                    if detect::still_on(&platform, &mic, &running) {
                        ended = 0;
                        if ENDED.swap(false, Ordering::SeqCst) {
                            crate::state_changed();
                        }
                        continue;
                    }
                    ended += 1;
                    // ~8 s sem a chamada: acabou.
                    if ended == 4 {
                        if s.on_meeting_end == "stop" {
                            crate::log("a reunião acabou: parando".to_string());
                            if stop().is_ok() {
                                crate::show_pill();
                            }
                        } else {
                            ENDED.store(true, Ordering::SeqCst);
                            crate::state_changed();
                            crate::show_pill();
                        }
                    }
                    continue;
                }
                ended = 0;
                if s.detect_mode == "off" {
                    if DETECTED.lock().unwrap_or_else(|e| e.into_inner()).take().is_some() {
                        crate::state_changed();
                    }
                    continue;
                }
                let (det, _, _) = detect::snapshot(&s.detect_apps);
                match det {
                    Some(d) => {
                        gone = 0;
                        let dismissed = DISMISSED.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        if dismissed.as_deref() == Some(d.platform.as_str()) {
                            continue;
                        }
                        seen += 1;
                        let known = DETECTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        if seen >= 2 && known.as_ref().map(|k| k.platform != d.platform).unwrap_or(true) {
                            crate::log(format!("reunião detectada: {}", d.label));
                            *DETECTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(d.clone());
                            if s.detect_mode == "auto" {
                                let _ = start(Some(d.platform.clone()), Some(d.title_hint.clone()), true);
                            } else {
                                crate::state_changed();
                            }
                            crate::show_pill();
                        } else if let Some(k) = known {
                            // O título da aba pode aparecer depois (ex.: entrou na sala).
                            if k.title_hint.is_empty() && !d.title_hint.is_empty() {
                                *DETECTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(d);
                                crate::state_changed();
                            }
                        }
                    }
                    None => {
                        seen = 0;
                        gone += 1;
                        if gone == 3 {
                            *DISMISSED.lock().unwrap_or_else(|e| e.into_inner()) = None;
                            if DETECTED.lock().unwrap_or_else(|e| e.into_inner()).take().is_some() {
                                crate::state_changed();
                            }
                        }
                    }
                }
            }
        })
        .expect("thread de detecção");
}
