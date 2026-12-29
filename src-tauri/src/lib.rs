//! Escriba: percebe a reunião, grava, transcreve com precisão e escreve a ata.

mod ai;
mod audio;
mod cli;
mod diag;
mod detect;
#[cfg(target_os = "macos")]
mod macos;
mod live;
mod live_ai;
mod live_stt;
mod meetings;
mod obsidian;
mod pipeline;
mod recorder;
mod server;
mod settings;
mod transcribe;
mod update;

use std::collections::HashMap;
use std::io::Write;
use std::sync::OnceLock;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, Wry};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use meetings::{Meeting, Minutes};
use settings::Settings;

static APP: OnceLock<AppHandle> = OnceLock::new();
static TRAY_REC: OnceLock<MenuItem<Wry>> = OnceLock::new();

// ── Utilidades usadas pelos módulos ──────────────────────────────────────────

pub(crate) fn log(line: String) {
    let path = settings::data_dir().join("escriba.log");
    if std::fs::metadata(&path).map(|m| m.len() > 2_000_000).unwrap_or(false) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} {line}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
    #[cfg(debug_assertions)]
    eprintln!("[escriba] {line}");
}

pub(crate) fn emit<T: Serialize + Clone>(event: &str, payload: &T) {
    if let Some(app) = APP.get() {
        let _ = app.emit(event, payload.clone());
    }
}

pub(crate) fn emit_meeting(m: &Meeting) {
    emit("meeting", &meetings::summary_of(m));
}

pub(crate) fn state_changed() {
    let st = recorder::state();
    if let Some(item) = TRAY_REC.get() {
        let _ = item.set_text(match st.status.as_str() {
            "recording" | "paused" => "Parar gravação",
            _ => "Gravar agora",
        });
    }
    emit("rec-state", &st);
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Done {
    id: String,
    ok: bool,
    title: String,
    error: String,
}

pub(crate) fn notify_done(id: &str, ok: bool) {
    let m = meetings::load(id).unwrap_or_default();
    emit("meeting-done", &Done { id: id.into(), ok, title: m.title, error: m.error });
    show_pill();
}

const PILL_W: f64 = 420.0;

fn place_pill(app: &AppHandle, w: f64, h: f64) {
    let Some(win) = app.get_webview_window("pill") else { return };
    let _ = win.set_size(tauri::LogicalSize::new(w, h));
    let Ok(Some(mon)) = win.primary_monitor() else { return };
    let scale = mon.scale_factor();
    let area = mon.work_area();
    let (mw, mh) = (f64::from(area.size.width) / scale, f64::from(area.size.height) / scale);
    let (ox, oy) = (f64::from(area.position.x) / scale, f64::from(area.position.y) / scale);
    let (x, y) = match settings::load().pill_position.as_str() {
        "top-right" => (ox + mw - w - 16.0, oy + 16.0),
        "bottom-right" => (ox + mw - w - 16.0, oy + mh - h - 16.0),
        _ => (ox + (mw - w) / 2.0, oy + 10.0),
    };
    let _ = win.set_position(tauri::LogicalPosition::new(x, y));
}

pub(crate) fn show_pill() {
    let Some(app) = APP.get() else { return };
    if let Some(win) = app.get_webview_window("pill") {
        let _ = win.show();
        let _ = win.set_always_on_top(true);
    }
    state_changed();
}

/// A janelinha das respostas: abre onde o usuário deixou, em qualquer monitor.
pub(crate) fn show_answers() {
    let Some(app) = APP.get() else { return };
    let Some(win) = app.get_webview_window("answers") else { return };
    if !win.is_visible().unwrap_or(false) {
        let monitors: Vec<_> = win.available_monitors().unwrap_or_default().iter().map(|m| (m.position().x, m.position().y, m.size().width, m.size().height)).collect();
        match live::load_place().filter(|p| live::reachable(p, &monitors)) {
            Some(p) => {
                // Duas vezes: ao mudar de monitor o Windows reajusta o tamanho pela escala.
                for _ in 0..2 {
                    let _ = win.set_position(tauri::PhysicalPosition::new(p.x, p.y));
                    let _ = win.set_size(tauri::PhysicalSize::new(p.w, p.h));
                }
            }
            None => {
                // Primeira vez: no alto e no centro, perto da webcam.
                if let Ok(Some(m)) = win.primary_monitor() {
                    let w = win.outer_size().map(|s| s.width).unwrap_or(460);
                    let x = m.position().x + (m.size().width.saturating_sub(w) / 2) as i32;
                    let _ = win.set_position(tauri::PhysicalPosition::new(x, m.position().y));
                }
            }
        }
        let _ = win.show();
    }
    let _ = win.set_always_on_top(true);
}

pub(crate) fn hide_answers() {
    if let Some(w) = APP.get().and_then(|a| a.get_webview_window("answers")) {
        let _ = w.hide();
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn toggle_recording(app: &AppHandle) {
    let st = recorder::state();
    match st.status.as_str() {
        "recording" | "paused" => {
            let _ = recorder::stop();
        }
        "naming" => {}
        _ => {
            if let Err(e) = recorder::start(None, None, false) {
                log(format!("atalho: {e}"));
            }
        }
    }
    let _ = app;
    show_pill();
}

fn apply_shortcut(app: &AppHandle, s: &Settings) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if !s.shortcut.trim().is_empty() {
        if let Err(e) = gs.register(s.shortcut.trim()) {
            log(format!("atalho {}: {e}", s.shortcut));
        }
    }
}

fn apply_autostart(app: &AppHandle, on: bool) {
    let al = app.autolaunch();
    let now = al.is_enabled().unwrap_or(false);
    if on && !now {
        let _ = al.enable();
    } else if !on && now {
        let _ = al.disable();
    }
}

// ── Comandos (a interface chama) ─────────────────────────────────────────────

#[tauri::command]
fn get_state() -> recorder::RecState {
    recorder::state()
}

#[tauri::command]
async fn start_recording(platform: Option<String>) -> Result<Meeting, String> {
    let r = recorder::start(platform, None, false);
    show_pill();
    r
}

#[tauri::command]
async fn set_paused(paused: bool) -> Result<(), String> {
    recorder::set_paused(paused)
}

#[tauri::command]
async fn stop_recording() -> Result<Meeting, String> {
    let r = recorder::stop();
    show_pill();
    r
}

#[tauri::command]
async fn finalize_meeting(id: String, title: String, keep_audio: bool) -> Result<Meeting, String> {
    recorder::finalize(&id, &title, keep_audio)
}

#[tauri::command]
async fn discard_meeting(id: String) -> Result<(), String> {
    recorder::discard(&id)
}

#[tauri::command]
fn dismiss_detection() {
    recorder::dismiss();
}

#[tauri::command]
async fn list_meetings() -> Vec<Meeting> {
    meetings::list().iter().map(meetings::summary_of).collect()
}

#[tauri::command]
async fn get_meeting(id: String) -> Result<Meeting, String> {
    meetings::load(&id).ok_or_else(|| "Reunião não encontrada.".into())
}

#[tauri::command]
async fn delete_meeting(id: String) -> Result<(), String> {
    if recorder::state().id == id && recorder::is_recording() {
        return Err("Pare a gravação antes de apagar.".into());
    }
    meetings::delete(&id)?;
    state_changed();
    Ok(())
}

#[tauri::command]
async fn rename_meeting(id: String, title: String) -> Result<Meeting, String> {
    let t = title.trim().to_string();
    if t.is_empty() {
        return Err("O título não pode ficar vazio.".into());
    }
    let m = meetings::update(&id, |m| m.title = t.chars().take(120).collect())?;
    refresh_markdown(&id).await;
    Ok(m)
}

#[tauri::command]
async fn rename_speaker(id: String, speaker: String, name: String) -> Result<Meeting, String> {
    let name = name.trim().replace(':', "");
    if name.is_empty() {
        return Err("Nome vazio.".into());
    }
    let m = meetings::update(&id, |m| {
        let old = m.speakers.iter().find(|s| s.id == speaker).map(|s| s.name.clone()).unwrap_or_default();
        for s in &mut m.speakers {
            if s.id == speaker {
                s.name = name.clone();
                s.guess.clear();
            }
        }
        // O nome também muda dentro da ata já escrita.
        if let (Some(a), false) = (m.minutes.as_mut(), old.is_empty()) {
            for t in &mut a.tasks {
                if t.owner == old {
                    t.owner = name.clone();
                }
            }
        }
    })?;
    refresh_markdown(&id).await;
    Ok(m)
}

#[tauri::command]
async fn edit_segment(id: String, index: usize, text: String) -> Result<Meeting, String> {
    let m = meetings::update(&id, |m| {
        if let Some(s) = m.segments.get_mut(index) {
            s.text = text.trim().to_string();
        }
    })?;
    refresh_markdown(&id).await;
    Ok(m)
}

#[tauri::command]
async fn save_minutes(id: String, minutes: Minutes) -> Result<Meeting, String> {
    let m = meetings::update(&id, |m| m.minutes = Some(minutes.clone()))?;
    refresh_markdown(&id).await;
    Ok(m)
}

/// Reescreve o .md exportado (se houver) depois de uma edição.
async fn refresh_markdown(id: &str) {
    if let Some(m) = meetings::load(id) {
        if !m.markdown_file.is_empty() && m.status == "done" {
            let _ = std::fs::write(&m.markdown_file, meetings::markdown(&m));
        }
        if !m.memory_file.is_empty() && m.status == "done" {
            let _ = std::fs::write(&m.memory_file, meetings::markdown(&m));
        }
    }
}

#[tauri::command]
async fn regenerate_minutes(id: String) -> Result<(), String> {
    let m = meetings::load(&id).ok_or("Reunião não encontrada.")?;
    if m.segments.is_empty() {
        return Err("Essa reunião ainda não tem transcrição.".into());
    }
    pipeline::spawn(id, false);
    Ok(())
}

#[tauri::command]
async fn retranscribe(id: String) -> Result<(), String> {
    let m = meetings::load(&id).ok_or("Reunião não encontrada.")?;
    let dir = meetings::dir_of(&id);
    if !audio::mix_path(&dir).exists() && !audio::mic_path(&dir).exists() && !audio::pc_path(&dir).exists() {
        return Err("O áudio dessa reunião não foi guardado.".into());
    }
    if m.title.is_empty() {
        return Err("Dê um título antes.".into());
    }
    pipeline::spawn(id, true);
    Ok(())
}

#[tauri::command]
async fn markdown_of(id: String) -> Result<String, String> {
    meetings::load(&id).map(|m| meetings::markdown(&m)).ok_or_else(|| "Reunião não encontrada.".into())
}

/// Salva o .md (na pasta das configurações ou em Documentos\Escriba) e devolve o caminho.
#[tauri::command]
async fn save_markdown(id: String) -> Result<String, String> {
    let m = meetings::load(&id).ok_or("Reunião não encontrada.")?;
    let s = settings::load();
    let dir = if s.markdown_dir.trim().is_empty() {
        APP.get().and_then(|a| a.path().document_dir().ok()).unwrap_or_else(std::env::temp_dir).join("Escriba")
    } else {
        std::path::PathBuf::from(s.markdown_dir.trim())
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(meetings::file_name(&m));
    std::fs::write(&path, meetings::markdown(&m)).map_err(|e| e.to_string())?;
    let p = path.to_string_lossy().to_string();
    meetings::update(&id, |m| m.markdown_file = p.clone())?;
    Ok(p)
}

#[tauri::command]
async fn reveal(path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    if !p.exists() {
        return Err("Arquivo não encontrado.".into());
    }
    #[cfg(windows)]
    {
        let arg = if p.is_dir() { path } else { format!("/select,{path}") };
        std::process::Command::new("explorer").arg(arg).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    macos::open(&path, !p.is_dir())?;
    Ok(())
}

#[tauri::command]
async fn audio_file(id: String) -> Result<String, String> {
    let p = audio::mix_path(&meetings::dir_of(&id));
    if p.exists() { Ok(p.to_string_lossy().to_string()) } else { Err("Sem áudio guardado.".into()) }
}

#[tauri::command]
async fn delete_audio(id: String) -> Result<Meeting, String> {
    let _ = std::fs::remove_file(audio::mix_path(&meetings::dir_of(&id)));
    meetings::update(&id, |m| {
        m.has_audio = false;
        m.keep_audio = false;
    })
}

#[tauri::command]
fn get_settings() -> Settings {
    settings::load()
}

#[tauri::command]
async fn save_settings(app: AppHandle, s: Settings) -> Result<Settings, String> {
    let old = settings::load();
    let mut s = s;
    if s.api_token.trim().is_empty() {
        s.api_token = old.api_token.clone();
    }
    s.api_port = s.api_port.max(1024);
    settings::save(&s)?;
    if old.shortcut != s.shortcut {
        apply_shortcut(&app, &s);
    }
    if old.autostart != s.autostart {
        apply_autostart(&app, s.autostart);
    }
    if old.api_enabled != s.api_enabled || old.api_port != s.api_port {
        server::restart();
    }
    state_changed();
    Ok(s)
}

#[tauri::command]
fn key_status() -> HashMap<String, bool> {
    settings::KEY_NAMES.iter().map(|k| (k.to_string(), settings::secret(k).is_some())).collect()
}

#[tauri::command]
async fn set_key(name: String, value: String) -> Result<(), String> {
    settings::set_secret(&name, &value)
}

#[tauri::command]
async fn test_key(name: String) -> Result<String, String> {
    ai::test_key(&name).await
}

static DIAG_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Janelas de reunião que o diagnóstico enxerga agora.
#[tauri::command]
async fn diag_windows() -> Vec<String> {
    diag::meeting_windows().into_iter().map(|w| format!("{} — {}", detect::label_of(&w.platform), w.title)).collect()
}

/// Modo diagnóstico: grava por `seconds` o que a janela da reunião expõe por acessibilidade.
#[tauri::command]
async fn diag_capture(seconds: u32) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    if DIAG_BUSY.swap(true, Ordering::SeqCst) {
        return Err("Já tem um diagnóstico rodando.".into());
    }
    let r = tauri::async_runtime::spawn_blocking(move || diag::capture(seconds.clamp(5, 600))).await;
    DIAG_BUSY.store(false, Ordering::SeqCst);
    let dir = r.map_err(|e| e.to_string())??;
    log(format!("Diagnóstico salvo em {}", dir.display()));
    Ok(dir.to_string_lossy().into_owned())
}

#[tauri::command]
async fn cli_status() -> Vec<cli::CliStatus> {
    cli::all_status()
}

#[tauri::command]
async fn obsidian_status() -> obsidian::MemoryStatus {
    obsidian::status()
}

#[tauri::command]
async fn check_update() -> Result<update::UpdateInfo, String> {
    update::check().await
}

/// Baixa o instalador da versão nova, abre e fecha o Escriba para ele poder instalar.
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    match recorder::state().status.as_str() {
        "recording" | "paused" => return Err("Pare a gravação antes de atualizar.".into()),
        "naming" => return Err("Dê o título da última gravação antes de atualizar.".into()),
        _ => {}
    }
    if meetings::list().iter().any(|m| matches!(m.status.as_str(), "transcribing" | "reviewing" | "writing")) {
        return Err("Espere a ata em andamento ficar pronta antes de atualizar.".into());
    }
    let path = update::download_installer().await?;
    // No macOS o .dmg abre no Finder: é só arrastar o Escriba para Aplicativos.
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg(&path).spawn().map_err(|e| format!("Não deu para abrir o instalador: {e}"))?;
    #[cfg(not(target_os = "macos"))]
    std::process::Command::new(&path).spawn().map_err(|e| format!("Não deu para abrir o instalador: {e}"))?;
    log(format!("Atualização: instalador aberto ({})", path.display()));
    app.exit(0);
    Ok(())
}

/// Abre um link https no navegador padrão (o webview não abre target="_blank").
#[tauri::command]
async fn open_url(url: String) -> Result<(), String> {
    let url = url.trim();
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err("Link inválido.".into());
    }
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(url).spawn().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    macos::open(url, false)?;
    Ok(())
}

#[tauri::command]
async fn cli_login(provider: String) -> Result<String, String> {
    cli::login(&provider)
}

#[tauri::command]
async fn audio_devices() -> audio::Devices {
    audio::devices()
}

#[tauri::command]
async fn new_token() -> Result<Settings, String> {
    let mut s = settings::load();
    s.api_token = settings::random_token();
    settings::save(&s)?;
    Ok(s)
}

#[tauri::command]
fn data_dir() -> String {
    settings::data_dir().to_string_lossy().to_string()
}

#[tauri::command]
fn pill_resize(app: AppHandle, width: f64, height: f64) {
    place_pill(&app, width.clamp(200.0, 640.0), height.clamp(40.0, 420.0));
}

#[tauri::command]
fn pill_hide(app: AppHandle) {
    if let Some(w) = app.get_webview_window("pill") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn open_main(app: AppHandle, id: Option<String>) {
    show_main(&app);
    if let Some(id) = id {
        let _ = app.emit_to("main", "open-meeting", id);
    }
}

#[tauri::command]
fn live_state() -> live::LiveState {
    live::state()
}

#[tauri::command]
async fn live_start() -> Result<(), String> {
    show_answers();
    live::start(None)
}

#[tauri::command]
async fn live_stop() {
    live::stop(true);
    hide_answers();
}

/// A altura da janelinha acompanha o texto (a largura é do usuário).
#[tauri::command]
fn live_fit(app: AppHandle, height: f64) {
    let Some(win) = app.get_webview_window("answers") else { return };
    let (Ok(size), Ok(pos), Ok(scale)) = (win.inner_size(), win.outer_position(), win.scale_factor()) else { return };
    let mut h = (height.clamp(60.0, 2000.0) * scale).ceil() as i32;
    if let Ok(Some(m)) = win.current_monitor() {
        // Não passa do fim da tela; num texto enorme, a rolagem resolve.
        let bottom = m.work_area().position.y + m.work_area().size.height as i32;
        h = h.min((bottom - pos.y).max((120.0 * scale) as i32));
    }
    if h != size.height as i32 {
        let _ = win.set_size(tauri::PhysicalSize::new(size.width, h as u32));
    }
}

/// Só mostra a janelinha, para escolher o lugar antes da reunião.
#[tauri::command]
async fn live_show() {
    show_answers();
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

// ── Início ───────────────────────────────────────────────────────────────────

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_recording(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let _ = APP.set(handle.clone());
            settings::init_dir(app.path().app_data_dir()?);
            let s = settings::load();
            log("Escriba iniciado".into());

            // A pílula flutuante (escondida até ter o que mostrar).
            WebviewWindowBuilder::new(app, "pill", WebviewUrl::App("pill.html".into()))
                .title("Escriba")
                .inner_size(PILL_W, 64.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .maximizable(false)
                .minimizable(false)
                .focused(false)
                .visible(false)
                // No Mac a pílula aparece em todos os Espaços e por cima de apps em tela cheia.
                .visible_on_all_workspaces(true)
                .build()?;
            place_pill(&handle, PILL_W, 64.0);

            // A janelinha das respostas ao vivo.
            let answers = WebviewWindowBuilder::new(app, "answers", WebviewUrl::App("answers.html".into()))
                .title("Escriba — Respostas")
                // Fica fora de compartilhamento de tela, gravação e print.
                .content_protected(true)
                .visible_on_all_workspaces(true)
                .inner_size(460.0, 230.0)
                .min_inner_size(280.0, 60.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(true)
                .maximizable(false)
                .minimizable(false)
                .focused(false)
                .visible(false)
                .build()?;
            let a2 = answers.clone();
            answers.on_window_event(move |e| {
                if matches!(e, tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)) && a2.is_visible().unwrap_or(false) {
                    if let (Ok(p), Ok(s)) = (a2.outer_position(), a2.inner_size()) {
                        live::save_place(live::Place { x: p.x, y: p.y, w: s.width, h: s.height });
                    }
                }
            });

            // Fechar a janela principal só esconde (o Escriba segue na bandeja).
            if let Some(main) = app.get_webview_window("main") {
                let m2 = main.clone();
                main.on_window_event(move |e| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                        api.prevent_close();
                        let _ = m2.hide();
                        // Na primeira vez, avisa que ele continua de olho nas reuniões.
                        let mut s = settings::load();
                        if !s.tray_hint_shown {
                            s.tray_hint_shown = true;
                            let _ = settings::save(&s);
                            let (title, text) = if cfg!(target_os = "macos") {
                                ("Continuo aqui na barra de menus", "Fico de olho e aviso quando uma reunião começar. Para sair: ícone do Escriba na barra de menus → Sair.")
                            } else {
                                ("Continuo aqui na bandeja", "Fico de olho e aviso quando uma reunião começar. Para sair: bandeja → Sair.")
                            };
                            emit("pill-toast", &serde_json::json!({ "title": title, "text": text }));
                            show_pill();
                        }
                    }
                });
                if !std::env::args().any(|a| a == "--hidden") {
                    let _ = main.show();
                }
            }

            // Bandeja.
            let open = MenuItem::with_id(app, "open", "Abrir o Escriba", true, None::<&str>)?;
            let rec = MenuItem::with_id(app, "rec", "Gravar agora", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &rec, &PredefinedMenuItem::separator(app)?, &quit])?;
            let _ = TRAY_REC.set(rec);
            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().cloned().ok_or("sem ícone")?)
                .tooltip("Escriba")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_main(app),
                    "rec" => toggle_recording(app),
                    "quit" => {
                        if recorder::is_recording() {
                            let _ = recorder::stop();
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            apply_shortcut(&handle, &s);
            if !cfg!(debug_assertions) {
                apply_autostart(&handle, s.autostart);
            }
            recorder::recover();
            recorder::watch();
            live::watch();
            server::restart();

            // Checa atualização em segundo plano; avisa a interface se houver versão nova.
            tauri::async_runtime::spawn(async {
                match update::check().await {
                    Ok(info) if info.has_update => emit("update-available", &info),
                    Ok(_) => {}
                    Err(e) => log(format!("checar atualização: {e}")),
                }
            });
            if recorder::state().status == "naming" {
                show_pill();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            start_recording,
            set_paused,
            stop_recording,
            finalize_meeting,
            discard_meeting,
            dismiss_detection,
            list_meetings,
            get_meeting,
            delete_meeting,
            rename_meeting,
            rename_speaker,
            edit_segment,
            save_minutes,
            regenerate_minutes,
            retranscribe,
            markdown_of,
            save_markdown,
            reveal,
            audio_file,
            delete_audio,
            get_settings,
            save_settings,
            key_status,
            set_key,
            test_key,
            audio_devices,
            cli_status,
            check_update,
            install_update,
            open_url,
            obsidian_status,
            diag_windows,
            diag_capture,
            cli_login,
            new_token,
            data_dir,
            pill_resize,
            pill_hide,
            open_main,
            live_state,
            live_start,
            live_stop,
            live_show,
            live_fit,
            quit,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Escriba")
        .run(|app, event| {
            // macOS: clicar no ícone do Dock com a janela escondida abre ela de novo.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { has_visible_windows: false, .. } = event {
                show_main(app);
            }
            let _ = (app, event);
        });
}
