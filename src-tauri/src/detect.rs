//! Detecção de reunião: quem está usando o microfone agora (o registro de
//! privacidade do Windows, ou o Core Audio no macOS, marca isso em tempo real) cruzado com os programas
//! abertos e os títulos das janelas (a aba do Meet no navegador, a chamada do
//! Teams…). Nada de áudio é lido aqui.

use serde::Serialize;

use crate::settings::DetectApps;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    /// "meet" | "teams" | "zoom" | "whatsapp" | "discord" | "slack".
    pub platform: String,
    /// "Google Meet", "Microsoft Teams"…
    pub label: String,
    /// O nome da reunião quando dá para ler do título da janela ("Daily").
    pub title_hint: String,
}

pub fn label_of(platform: &str) -> &'static str {
    match platform {
        "meet" => "Google Meet",
        "teams" => "Microsoft Teams",
        "zoom" => "Zoom",
        "whatsapp" => "WhatsApp",
        "discord" => "Discord",
        "slack" => "Slack",
        _ => "Reunião",
    }
}

/// Os navegadores (nomes internos; "safari" só existe no Mac).
const BROWSERS: [&str; 9] = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe", "zen.exe", "safari"];

/// Um programa usando o microfone: o nome do .exe (minúsculo) ou, para apps
/// da Store, o nome do pacote.
#[derive(Debug, Clone, PartialEq)]
pub enum MicUser {
    Exe(String),
    Package(String),
}

#[derive(Debug, Clone)]
pub struct Window {
    pub exe: String,
    pub title: String,
}

/// O que se lê do título de uma janela.
pub fn browser_platform(title: &str) -> Option<(&'static str, String)> {
    let t = title.trim();
    let low = t.to_lowercase();
    for p in ["Meet - ", "Meet – ", "Meet — "] {
        if let Some(rest) = t.strip_prefix(p) {
            return Some(("meet", meet_hint(rest)));
        }
    }
    if low.contains("meet.google.com") {
        return Some(("meet", String::new()));
    }
    if low.contains("microsoft teams") {
        return Some(("teams", teams_hint(t)));
    }
    if low.contains("zoom") && (low.contains("meeting") || low.contains("reunião") || low.contains("reuniao") || low.contains("app.zoom.us")) {
        return Some(("zoom", String::new()));
    }
    if low.contains("discord") {
        return Some(("discord", String::new()));
    }
    if low.contains("slack") && low.contains("huddle") {
        return Some(("slack", String::new()));
    }
    None
}

/// "abc-defg-hij - Google Chrome" → "" (só o código); "Daily - Google Chrome" → "Daily".
pub fn meet_hint(rest: &str) -> String {
    let mut name = rest.trim();
    for sep in [" - Google Chrome", " — Safari", " - Safari", " - Arc", " — Mozilla Firefox", " - Microsoft", " — Microsoft", " - Brave", " - Opera", " - Vivaldi", " e mais ", " and "] {
        if let Some(i) = name.find(sep) {
            name = &name[..i];
        }
    }
    let name = name.trim();
    let is_code = {
        let parts: Vec<&str> = name.split('-').collect();
        parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase()))
    };
    if is_code { String::new() } else { name.to_string() }
}

/// "Daily | Microsoft Teams" → "Daily" (nada se for só a tela do Teams).
pub fn teams_hint(title: &str) -> String {
    let first = title.split('|').next().unwrap_or("").trim();
    let low = first.to_lowercase();
    let generic = ["microsoft teams", "chat", "calendário", "calendar", "atividade", "activity", "equipes", "teams", "reunião", "meeting", "chamadas", "calls"];
    if first.is_empty() || generic.iter().any(|g| low == *g) || title.trim().to_lowercase().starts_with("microsoft teams") {
        String::new()
    } else {
        first.to_string()
    }
}

/// O núcleo da detecção (puro, testável): dado quem usa o microfone, os
/// programas rodando e as janelas, qual reunião está acontecendo.
pub fn decide(mic: &[MicUser], running: &[String], windows: &[Window], apps: &DetectApps, own_exe: &str) -> Option<Detected> {
    let exe_on = |name: &str| mic.iter().any(|m| matches!(m, MicUser::Exe(e) if e == name)) && running.iter().any(|r| r == name);
    let pkg_on = |frag: &str| mic.iter().any(|m| matches!(m, MicUser::Package(p) if p.to_lowercase().contains(frag)));
    let hint_from = |exe: &str, f: fn(&str) -> String| windows.iter().filter(|w| w.exe == exe).map(|w| f(&w.title)).find(|h| !h.is_empty()).unwrap_or_default();
    let found = |p: &str, hint: String| Some(Detected { platform: p.into(), label: label_of(p).into(), title_hint: hint });

    // Programas de reunião: o microfone em uso já é a chamada.
    if apps.teams && (exe_on("ms-teams.exe") || exe_on("teams.exe") || pkg_on("msteams") || pkg_on("microsoftteams")) {
        let hint = { let h = hint_from("ms-teams.exe", teams_hint); if h.is_empty() { hint_from("teams.exe", teams_hint) } else { h } };
        return found("teams", hint);
    }
    if apps.zoom && exe_on("zoom.exe") {
        return found("zoom", String::new());
    }
    if apps.whatsapp && (exe_on("whatsapp.exe") || exe_on("whatsapp.root.exe") || pkg_on("whatsappdesktop")) {
        return found("whatsapp", String::new());
    }
    if apps.slack && (exe_on("slack.exe") || pkg_on("slackdesktop")) {
        return found("slack", String::new());
    }
    if apps.discord && exe_on("discord.exe") {
        return found("discord", String::new());
    }

    // Navegador com o microfone aberto + uma aba de reunião.
    for b in BROWSERS {
        if b == own_exe || !exe_on(b) {
            continue;
        }
        for w in windows.iter().filter(|w| w.exe == b) {
            if let Some((p, hint)) = browser_platform(&w.title) {
                let on = match p {
                    "meet" => apps.meet,
                    "teams" => apps.teams,
                    "zoom" => apps.zoom,
                    "discord" => apps.discord,
                    "slack" => apps.slack,
                    _ => false,
                };
                if on {
                    return found(p, hint);
                }
            }
        }
    }
    None
}

/// A reunião (já detectada) continua? Basta o mesmo programa seguir com o
/// microfone aberto: no navegador, trocar de aba não encerra a chamada.
pub fn still_on(platform: &str, mic: &[MicUser], running: &[String]) -> bool {
    let exe_on = |name: &str| mic.iter().any(|m| matches!(m, MicUser::Exe(e) if e == name)) && running.iter().any(|r| r == name);
    let pkg_on = |frag: &str| mic.iter().any(|m| matches!(m, MicUser::Package(p) if p.to_lowercase().contains(frag)));
    let app = match platform {
        "teams" => exe_on("ms-teams.exe") || exe_on("teams.exe") || pkg_on("msteams") || pkg_on("microsoftteams"),
        "zoom" => exe_on("zoom.exe"),
        "whatsapp" => exe_on("whatsapp.exe") || exe_on("whatsapp.root.exe") || pkg_on("whatsappdesktop"),
        "slack" => exe_on("slack.exe") || pkg_on("slackdesktop"),
        "discord" => exe_on("discord.exe"),
        _ => false,
    };
    app || BROWSERS.iter().any(|b| exe_on(b))
}

// ── Leitura do Windows ───────────────────────────────────────────────────────

#[cfg(windows)]
pub fn mic_users() -> Vec<MicUser> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    let mut out = Vec::new();
    let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(BASE) else { return out };
    let in_use = |k: &RegKey| {
        let start: u64 = k.get_value("LastUsedTimeStart").unwrap_or(0);
        let stop: u64 = k.get_value("LastUsedTimeStop").unwrap_or(1);
        start > 0 && stop == 0
    };
    if let Ok(np) = root.open_subkey("NonPackaged") {
        for name in np.enum_keys().flatten() {
            if let Ok(k) = np.open_subkey(&name) {
                if in_use(&k) {
                    let exe = name.rsplit('#').next().unwrap_or(&name).to_lowercase();
                    out.push(MicUser::Exe(exe));
                }
            }
        }
    }
    for name in root.enum_keys().flatten() {
        if name == "NonPackaged" {
            continue;
        }
        if let Ok(k) = root.open_subkey(&name) {
            if in_use(&k) {
                out.push(MicUser::Package(name));
            }
        }
    }
    out
}

#[cfg(windows)]
fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Os .exe rodando agora (minúsculos).
#[cfg(windows)]
pub fn running() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let name = wide_to_string(&e.szExeFile).to_lowercase();
                if !out.contains(&name) {
                    out.push(name);
                }
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// As janelas visíveis com título e o .exe de cada uma.
#[cfg(windows)]
pub fn windows_list() -> Vec<Window> {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let out = &mut *(lp.0 as *mut Vec<(u32, String)>);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return BOOL(1);
        }
        let mut buf = vec![0u16; len as usize + 1];
        GetWindowTextW(hwnd, &mut buf);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        out.push((pid, wide_to_string(&buf)));
        BOOL(1)
    }

    let mut raw: Vec<(u32, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut raw as *mut _ as isize));
    }
    let mut names: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    raw.into_iter()
        .map(|(pid, title)| {
            let exe = names
                .entry(pid)
                .or_insert_with(|| unsafe {
                    let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
                    let _ = CloseHandle(h);
                    if !ok {
                        return String::new();
                    }
                    let path = String::from_utf16_lossy(&buf[..len as usize]);
                    path.rsplit('\\').next().unwrap_or("").to_lowercase()
                })
                .clone();
            Window { exe, title }
        })
        .collect()
}

// ── Leitura do macOS ─────────────────────────────────────────────────────────
//
// No Mac quem lê o sistema é o ajudante nativo (`escriba-mac snapshot`): o Core
// Audio diz que processos usam o microfone e o CGWindowList (ou a
// Acessibilidade) dá os títulos das janelas. Os apps vêm como bundle id e são
// traduzidos para os mesmos nomes internos que a detecção usa no Windows
// ("chrome.exe", "zoom.exe"…), assim `decide` vale para os dois sistemas.

/// Bundle id (ou o começo dele, para os processos "helper") → nome interno.
#[cfg(any(target_os = "macos", test))]
pub fn mac_app(bundle: &str) -> Option<&'static str> {
    const MAP: [(&str, &str); 19] = [
        ("com.google.chrome", "chrome.exe"),
        ("com.microsoft.edgemac", "msedge.exe"),
        ("org.mozilla.firefox", "firefox.exe"),
        ("com.brave.browser", "brave.exe"),
        ("com.operasoftware.opera", "opera.exe"),
        ("com.vivaldi.vivaldi", "vivaldi.exe"),
        ("company.thebrowser.browser", "arc.exe"),
        ("app.zen-browser.zen", "zen.exe"),
        ("com.apple.safari", "safari"),
        // O Safari (e todo app WebKit) captura o microfone pelo processo GPU do WebKit.
        ("com.apple.webkit.gpu", "safari"),
        ("com.microsoft.teams2", "ms-teams.exe"),
        ("com.microsoft.teams", "teams.exe"),
        ("us.zoom.xos", "zoom.exe"),
        ("us.zoom.", "zoom.exe"),
        ("net.whatsapp.whatsapp", "whatsapp.exe"),
        ("desktop.whatsapp", "whatsapp.exe"),
        ("com.tinyspeck.slackmacgap", "slack.exe"),
        ("com.hnc.discord", "discord.exe"),
        ("com.hnc.", "discord.exe"),
    ];
    let b = bundle.to_lowercase();
    MAP.iter().find(|(prefix, _)| b == *prefix || b.starts_with(&format!("{prefix}.")) || (prefix.ends_with('.') && b.starts_with(prefix))).map(|(_, n)| *n)
}

#[cfg(target_os = "macos")]
#[derive(Default)]
struct MacSnapshot {
    mic: Vec<MicUser>,
    running: Vec<String>,
    windows: Vec<Window>,
}

#[cfg(target_os = "macos")]
fn mac_snapshot() -> MacSnapshot {
    let Some(bin) = crate::macos::helper() else { return MacSnapshot::default() };
    let Ok(out) = std::process::Command::new(bin).arg("snapshot").stdin(std::process::Stdio::null()).output() else { return MacSnapshot::default() };
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let names = |key: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for n in v[key].as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter_map(mac_app) {
            if !out.iter().any(|o| o == n) {
                out.push(n.to_string());
            }
        }
        out
    };
    let mic = names("mic").into_iter().map(MicUser::Exe).collect();
    let mut running = names("running");
    // O processo GPU do WebKit conta como o Safari aberto.
    if v["mic"].as_array().into_iter().flatten().any(|x| x.as_str().is_some_and(|s| s.to_lowercase().starts_with("com.apple.webkit.gpu"))) && !running.iter().any(|r| r == "safari") {
        running.push("safari".into());
    }
    let windows = v["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| Some(Window { exe: mac_app(w["app"].as_str()?)?.to_string(), title: w["title"].as_str()?.to_string() }))
        .collect();
    MacSnapshot { mic, running, windows }
}

#[cfg(target_os = "macos")]
pub fn running() -> Vec<String> {
    mac_snapshot().running
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn mic_users() -> Vec<MicUser> {
    Vec::new()
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn running() -> Vec<String> {
    Vec::new()
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn windows_list() -> Vec<Window> {
    Vec::new()
}

pub fn own_exe() -> String {
    std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// Uma leitura completa do sistema.
pub fn snapshot(apps: &DetectApps) -> (Option<Detected>, Vec<MicUser>, Vec<String>) {
    let own = own_exe();
    #[cfg(target_os = "macos")]
    let (mic, running, wins) = {
        let m = mac_snapshot();
        (m.mic, m.running, m.windows)
    };
    #[cfg(not(target_os = "macos"))]
    let mic: Vec<MicUser> = mic_users();
    let mic: Vec<MicUser> = mic.into_iter().filter(|m| !matches!(m, MicUser::Exe(e) if *e == own)).collect();
    if mic.is_empty() {
        return (None, mic, Vec::new());
    }
    #[cfg(not(target_os = "macos"))]
    let (running, wins) = (running(), windows_list());
    (decide(&mic, &running, &wins, apps, &own), mic, running)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(exe: &str, title: &str) -> Window {
        Window { exe: exe.into(), title: title.into() }
    }

    #[test]
    fn meet_in_the_browser_needs_the_mic_and_the_tab() {
        let apps = DetectApps::default();
        let running = vec!["chrome.exe".to_string()];
        let wins = vec![w("chrome.exe", "Meet - Daily do time - Google Chrome")];
        assert_eq!(decide(&[], &running, &wins, &apps, "escriba.exe"), None);
        let mic = vec![MicUser::Exe("chrome.exe".into())];
        let d = decide(&mic, &running, &wins, &apps, "escriba.exe").unwrap();
        assert_eq!(d.platform, "meet");
        assert_eq!(d.title_hint, "Daily do time");
        // Microfone aberto num site qualquer não é reunião.
        assert_eq!(decide(&mic, &running, &[w("chrome.exe", "YouTube - Google Chrome")], &apps, "escriba.exe"), None);
    }

    #[test]
    fn meet_code_is_not_a_title() {
        assert_eq!(meet_hint("abc-defg-hij - Google Chrome"), "");
        assert_eq!(meet_hint("Planejamento Q1 e mais 2 páginas - Pessoal - Microsoft Edge"), "Planejamento Q1");
    }

    #[test]
    fn desktop_apps_and_stale_registry() {
        let apps = DetectApps::default();
        let mic = vec![MicUser::Exe("zoom.exe".into())];
        // Registro velho (o Zoom nem está aberto): nada.
        assert_eq!(decide(&mic, &[], &[], &apps, "x"), None);
        assert_eq!(decide(&mic, &["zoom.exe".into()], &[], &apps, "x").unwrap().platform, "zoom");
        let pkg = vec![MicUser::Package("MSTeams_8wekyb3d8bbwe".into())];
        let d = decide(&pkg, &[], &[w("ms-teams.exe", "Sprint review | Microsoft Teams")], &apps, "x").unwrap();
        assert_eq!((d.platform.as_str(), d.title_hint.as_str()), ("teams", "Sprint review"));
        assert_eq!(teams_hint("Chat | Microsoft Teams"), "");
    }

    #[test]
    fn mac_bundles_map_to_the_same_apps() {
        assert_eq!(mac_app("com.google.Chrome.helper"), Some("chrome.exe"));
        assert_eq!(mac_app("com.google.Chrome"), Some("chrome.exe"));
        assert_eq!(mac_app("us.zoom.xos"), Some("zoom.exe"));
        assert_eq!(mac_app("com.microsoft.teams2"), Some("ms-teams.exe"));
        assert_eq!(mac_app("com.apple.WebKit.GPU"), Some("safari"));
        assert_eq!(mac_app("com.google.ChromeRemoteDesktop"), None);
        assert_eq!(mac_app("com.escriba.app"), None);
        let apps = DetectApps::default();
        let mic = vec![MicUser::Exe("safari".into())];
        let d = decide(&mic, &["safari".into()], &[w("safari", "Meet - Planejamento")], &apps, "escriba").unwrap();
        assert_eq!((d.platform.as_str(), d.title_hint.as_str()), ("meet", "Planejamento"));
    }

    #[test]
    fn disabled_app_is_ignored() {
        let apps = DetectApps { zoom: false, ..Default::default() };
        assert_eq!(decide(&[MicUser::Exe("zoom.exe".into())], &["zoom.exe".into()], &[], &apps, "x"), None);
    }
}
