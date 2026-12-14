//! Modo diagnóstico: durante uma reunião de verdade, registra o que o Meet,
//! Teams, Zoom… expõem por acessibilidade (UI Automation, o mesmo recurso dos
//! leitores de tela). Serve para descobrir se dá para saber "quem está
//! falando" pela tela antes de construir a identificação de participantes.
//! Tudo fica numa pasta local; nada sai do PC.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct MeetingWindow {
    pub hwnd: isize,
    pub exe: String,
    pub title: String,
    pub platform: String,
}

/// Janelas que parecem de reunião (pelo título ou pelo programa).
#[cfg(windows)]
pub fn meeting_windows() -> Vec<MeetingWindow> {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let out = &mut *(lp.0 as *mut Vec<(isize, u32, String)>);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return BOOL(1);
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        out.push((hwnd.0 as isize, pid, String::from_utf16_lossy(&buf[..n.max(0) as usize])));
        BOOL(1)
    }

    let mut raw: Vec<(isize, u32, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut raw as *mut _ as isize));
    }
    let exe_of = |pid: u32| unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\').next().unwrap_or("").to_lowercase()
    };
    let mut out = Vec::new();
    for (hwnd, pid, title) in raw {
        let exe = exe_of(pid);
        if exe == crate::detect::own_exe() {
            continue;
        }
        let platform = if let Some((p, _)) = crate::detect::browser_platform(&title) {
            p.to_string()
        } else if exe.contains("teams") {
            "teams".into()
        } else if exe.starts_with("zoom") {
            "zoom".into()
        } else if exe.contains("whatsapp") {
            "whatsapp".into()
        } else {
            continue;
        };
        out.push(MeetingWindow { hwnd, exe, title, platform });
    }
    out
}

#[cfg(not(windows))]
pub fn meeting_windows() -> Vec<MeetingWindow> {
    Vec::new()
}

/// Uma "foto" da árvore de acessibilidade de uma janela: uma linha por
/// elemento que tem algum texto. Mesma ordem a cada foto, para comparar.
#[cfg(windows)]
fn snapshot(auto: &windows::Win32::UI::Accessibility::IUIAutomation, cache: &windows::Win32::UI::Accessibility::IUIAutomationCacheRequest, hwnd: isize) -> Result<Vec<String>, String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Accessibility::TreeScope_Descendants;
    unsafe {
        let root = auto.ElementFromHandle(HWND(hwnd as *mut _)).map_err(|e| format!("janela: {e}"))?;
        let cond = auto.CreateTrueCondition().map_err(|e| e.to_string())?;
        let all = root.FindAllBuildCache(TreeScope_Descendants, &cond, cache).map_err(|e| format!("árvore: {e}"))?;
        let n = all.Length().unwrap_or(0).min(12_000);
        let mut lines = Vec::with_capacity(n as usize);
        for i in 0..n {
            let Ok(el) = all.GetElement(i) else { continue };
            let s = |r: windows::core::Result<windows::core::BSTR>| r.map(|b| b.to_string()).unwrap_or_default().replace(['\n', '\r', '\t'], " ");
            let name = s(el.CachedName());
            let kind = s(el.CachedLocalizedControlType());
            let class = s(el.CachedClassName());
            let id = s(el.CachedAutomationId());
            let status = s(el.CachedItemStatus());
            let help = s(el.CachedHelpText());
            let role = s(el.CachedAriaRole());
            let aria = aria_clean(&s(el.CachedAriaProperties()));
            let desc = {
                use windows::core::Interface;
                el.cast::<windows::Win32::UI::Accessibility::IUIAutomationElement6>().map(|e6| s(e6.CachedFullDescription())).unwrap_or_default()
            };
            if name.is_empty() && status.is_empty() && help.is_empty() && aria.is_empty() && desc.is_empty() {
                continue;
            }
            let mut l = format!("[{kind}] {name}");
            for (k, v) in [("class", &class), ("id", &id), ("role", &role), ("aria", &aria), ("status", &status), ("help", &help), ("desc", &desc)] {
                if !v.is_empty() {
                    let _ = write!(l, " | {k}={v}");
                }
            }
            lines.push(l.chars().take(400).collect());
        }
        Ok(lines)
    }
}

/// O Chrome/Edge/Teams só expõem o conteúdo da página quando acham que há um
/// leitor de tela: pedir o objeto de acessibilidade das janelas de conteúdo
/// (como os leitores fazem) liga isso. Inofensivo para a página.
#[cfg(windows)]
pub fn wake_accessibility(hwnd: isize) {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_GETOBJECT};
    unsafe extern "system" fn each(child: HWND, _lp: LPARAM) -> BOOL {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(child, &mut buf);
        let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        if class.starts_with("Chrome_RenderWidgetHostHWND") || class.starts_with("Chrome_WidgetWin") {
            let mut res = 0usize;
            // OBJID_CLIENT = -4
            let _ = SendMessageTimeoutW(child, WM_GETOBJECT, WPARAM(0), LPARAM(-4), SMTO_ABORTIFHUNG, 500, Some(&mut res));
        }
        BOOL(1)
    }
    unsafe {
        // OBJID_CLIENT (-4, MSAA) e UiaRootObjectId (-25, UI Automation).
        for obj in [-4isize, -25] {
            let _ = SendMessageTimeoutW(HWND(hwnd as *mut _), WM_GETOBJECT, WPARAM(0), LPARAM(obj), SMTO_ABORTIFHUNG, 500, None);
        }
        let _ = EnumChildWindows(Some(HWND(hwnd as *mut _)), Some(each), LPARAM(0));
    }
}

/// Liga o aviso "há um leitor de tela" do Windows enquanto o guard existir;
/// ao sair, volta ao valor que estava. O Chrome/Edge/Teams só expõem o
/// conteúdo das páginas quando esse aviso está ligado.
#[cfg(windows)]
pub struct ScreenReaderFlag {
    was: bool,
}

#[cfg(windows)]
impl ScreenReaderFlag {
    pub fn on() -> Self {
        use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETSCREENREADER, SPI_SETSCREENREADER, SPIF_SENDCHANGE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
        let mut was = windows::core::BOOL(0);
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETSCREENREADER, 0, Some(&mut was as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            if !was.as_bool() {
                let _ = SystemParametersInfoW(SPI_SETSCREENREADER, 1, None, SPIF_SENDCHANGE);
            }
        }
        Self { was: was.as_bool() }
    }
}

#[cfg(windows)]
impl Drop for ScreenReaderFlag {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_SETSCREENREADER, SPIF_SENDCHANGE};
        if !self.was {
            unsafe {
                let _ = SystemParametersInfoW(SPI_SETSCREENREADER, 0, None, SPIF_SENDCHANGE);
            }
        }
    }
}

#[cfg(all(test, windows))]
pub fn screen_reader_flag() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETSCREENREADER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
    let mut v = windows::core::BOOL(0);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETSCREENREADER, 0, Some(&mut v as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    v.as_bool()
}

/// Tira das propriedades ARIA o que é só valor padrão (falso/vazio).
fn aria_clean(a: &str) -> String {
    a.split(';')
        .filter(|kv| {
            let v = kv.split_once('=').map(|(_, v)| v).unwrap_or("");
            !v.is_empty() && v != "false" && !kv.starts_with("readonly=true")
        })
        .collect::<Vec<_>>()
        .join(";")
}

pub fn folder() -> PathBuf {
    crate::settings::data_dir().join("diagnostico")
}

/// Captura por `seconds` segundos, 1 foto por segundo. Devolve a pasta.
#[cfg(windows)]
pub fn capture(seconds: u32) -> Result<PathBuf, String> {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::*;

    let wins = meeting_windows();
    if wins.is_empty() {
        return Err("Não achei nenhuma janela de reunião aberta (Meet, Teams, Zoom ou WhatsApp). Entre na reunião e tente de novo.".into());
    }
    let dir = folder().join(chrono::Local::now().format("%Y%m%d-%H%M%S").to_string());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut list = String::new();
    for (i, w) in wins.iter().enumerate() {
        let _ = writeln!(list, "janela {}: [{}] {} — {}", i + 1, w.platform, w.exe, w.title);
    }
    std::fs::write(dir.join("janelas.txt"), &list).map_err(|e| e.to_string())?;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    // Só durante a captura; o guard devolve o valor original ao terminar.
    let _flag = ScreenReaderFlag::on();
    let result = (|| -> Result<(), String> {
        let auto: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.map_err(|e| format!("UI Automation: {e}"))?;
        let cache = unsafe { auto.CreateCacheRequest() }.map_err(|e| e.to_string())?;
        for p in [
            UIA_NamePropertyId,
            UIA_LocalizedControlTypePropertyId,
            UIA_ClassNamePropertyId,
            UIA_AutomationIdPropertyId,
            UIA_ItemStatusPropertyId,
            UIA_HelpTextPropertyId,
            UIA_AriaRolePropertyId,
            UIA_AriaPropertiesPropertyId,
            UIA_FullDescriptionPropertyId,
        ] {
            unsafe { cache.AddProperty(p) }.map_err(|e| e.to_string())?;
        }

        for w in &wins {
            wake_accessibility(w.hwnd);
        }
        std::thread::sleep(Duration::from_millis(2500));
        let mut prev: Vec<BTreeSet<String>> = vec![BTreeSet::new(); wins.len()];
        let mut changes = String::new();
        let start = Instant::now();
        for tick in 0..seconds.max(5) {
            let t0 = Instant::now();
            for (wi, w) in wins.iter().enumerate() {
                let lines = match snapshot(&auto, &cache, w.hwnd) {
                    Ok(l) => l,
                    Err(e) => {
                        let _ = writeln!(changes, "\n== {:>4.0}s janela {}: erro {e}", start.elapsed().as_secs_f32(), wi + 1);
                        continue;
                    }
                };
                // A primeira foto e uma a cada 15 s vão inteiras; o resto, só o que mudou.
                if tick == 0 || tick % 15 == 0 {
                    let _ = std::fs::write(dir.join(format!("janela{}-foto-{:03}s.txt", wi + 1, start.elapsed().as_secs())), lines.join("\n"));
                }
                let now: BTreeSet<String> = lines.into_iter().collect();
                if tick > 0 {
                    let added: Vec<&String> = now.difference(&prev[wi]).collect();
                    let gone: Vec<&String> = prev[wi].difference(&now).collect();
                    if !added.is_empty() || !gone.is_empty() {
                        let _ = writeln!(changes, "\n== {:>4.0}s janela {} (+{} −{})", start.elapsed().as_secs_f32(), wi + 1, added.len(), gone.len());
                        for a in added.iter().take(60) {
                            let _ = writeln!(changes, "+ {a}");
                        }
                        for g in gone.iter().take(60) {
                            let _ = writeln!(changes, "- {g}");
                        }
                    }
                }
                prev[wi] = now;
            }
            let _ = std::fs::write(dir.join("mudancas.txt"), &changes);
            if let Some(rest) = Duration::from_secs(1).checked_sub(t0.elapsed()) {
                std::thread::sleep(rest);
            }
        }
        Ok(())
    })();
    unsafe { CoUninitialize() };
    result.map(|_| dir)
}

#[cfg(not(windows))]
pub fn capture(_seconds: u32) -> Result<PathBuf, String> {
    Err("Só no Windows.".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Lê a árvore de acessibilidade de uma janela de navegador (só com --ignored).
    #[test]
    #[ignore]
    fn reads_browser_tree() {
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
        use windows::Win32::UI::Accessibility::*;
        println!("janelas de reunião agora: {:?}", meeting_windows().iter().map(|w| (&w.platform, &w.title)).collect::<Vec<_>>());
        let wins = crate::detect::windows_list();
        let _ = wins;
        // acha uma janela de navegador pelo título
        let target = {
            use windows::core::{BOOL};
            use windows::Win32::Foundation::{HWND, LPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};
            unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
                let out = &mut *(lp.0 as *mut Vec<(isize, String)>);
                if IsWindowVisible(hwnd).as_bool() {
                    let mut buf = [0u16; 512];
                    let n = GetWindowTextW(hwnd, &mut buf);
                    let t = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                    if t.contains("Chrome") || t.contains("Edge") || t.contains("Brave") { out.push((hwnd.0 as isize, t)); }
                }
                BOOL(1)
            }
            let mut v: Vec<(isize, String)> = Vec::new();
            unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
            v.into_iter().next()
        };
        let Some((hwnd, title)) = target else { println!("sem navegador aberto"); return };
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let auto: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let cache = unsafe { auto.CreateCacheRequest() }.unwrap();
        for p in [UIA_NamePropertyId, UIA_LocalizedControlTypePropertyId, UIA_ClassNamePropertyId, UIA_AutomationIdPropertyId, UIA_ItemStatusPropertyId, UIA_HelpTextPropertyId, UIA_AriaRolePropertyId, UIA_AriaPropertiesPropertyId, UIA_FullDescriptionPropertyId] {
            unsafe { cache.AddProperty(p) }.unwrap();
        }
        {
            use windows::core::BOOL;
            use windows::Win32::Foundation::{HWND, LPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW, IsIconic};
            unsafe extern "system" fn ch(c: HWND, _l: LPARAM) -> BOOL {
                let mut b = [0u16; 128]; let n = GetClassNameW(c, &mut b);
                println!("   filho: {}", String::from_utf16_lossy(&b[..n.max(0) as usize])); BOOL(1)
            }
            unsafe {
                println!("minimizada: {}", IsIconic(HWND(hwnd as *mut _)).as_bool());
                let _ = EnumChildWindows(Some(HWND(hwnd as *mut _)), Some(ch), LPARAM(0));
            }
        }
        println!("aviso de leitor de tela antes: {}", screen_reader_flag());
        let guard = ScreenReaderFlag::on();
        println!("aviso durante o teste: {}", screen_reader_flag());
        wake_accessibility(hwnd);
        std::thread::sleep(Duration::from_millis(2500));
        for i in 0..5 {
            let t = Instant::now();
            let l = snapshot(&auto, &cache, hwnd).unwrap();
            println!("foto {i}: {} elementos em {:?} — janela: {}", l.len(), t.elapsed(), title.chars().take(60).collect::<String>());
            if i == 4 {
                let web: Vec<&String> = l.iter().filter(|x| !x.contains("class=")).collect();
                println!("   elementos da página (sem classe de janela): {}", web.len());
                for x in web.iter().take(5) { println!("   ex.: {}", x.chars().take(70).collect::<String>()); }
            }
            std::thread::sleep(Duration::from_millis(800));
        }
        drop(guard);
        println!("aviso depois (restaurado): {}", screen_reader_flag());
    }
}
