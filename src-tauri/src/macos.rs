//! O que só existe no macOS: o ajudante nativo (`escriba-mac`, em Swift, que
//! vai dentro do .app), a captura do som do Mac por ele e o PATH do usuário
//! (apps abertos pelo Finder não herdam o PATH do terminal, então as CLIs do
//! Homebrew, do npm e do `~/.local/bin` não seriam achadas).

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// O ajudante: ao lado do executável no .app (Contents/MacOS) e no `tauri dev`;
/// em testes, o que o build.rs compilou em `binaries/`.
pub fn helper() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.parent()?.join("escriba-mac");
    if beside.is_file() {
        return Some(beside);
    }
    let built = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries").join(format!("escriba-mac-{}", env!("TARGET_TRIPLE")));
    built.is_file().then_some(built)
}

// ── Som do Mac ───────────────────────────────────────────────────────────────

/// A captura do som do Mac em andamento; parar = soltar (o ajudante sai
/// quando a entrada dele fecha).
pub struct SystemAudio {
    child: Child,
}

impl Drop for SystemAudio {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Começa a capturar o som do Mac; as amostras mono 16 kHz vão para `buf`.
pub fn capture_system(buf: Arc<Mutex<Vec<f32>>>) -> Result<SystemAudio, String> {
    let bin = helper().ok_or("o ajudante escriba-mac não está no app")?;
    let mut child = Command::new(bin)
        .arg("capture")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut out = child.stdout.take().ok_or("sem saída do ajudante")?;
    let mut rate = [0u8; 4];
    if out.read_exact(&mut rate).is_err() {
        let mut err = String::new();
        if let Some(mut e) = child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        let _ = child.wait();
        return Err(if err.trim().is_empty() { "o ajudante não começou a captura".into() } else { err.trim().to_string() });
    }
    let rate = u32::from_le_bytes(rate);
    if let Some(mut e) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = e.read_to_string(&mut s);
            if !s.trim().is_empty() {
                crate::log(format!("som do Mac: {}", s.trim()));
            }
        });
    }
    std::thread::Builder::new()
        .name("escriba-mac-audio".into())
        .spawn(move || {
            let mut dec = crate::audio::Decimator::new(rate);
            let mut raw = vec![0u8; 4096 * 4];
            let mut carry: Vec<u8> = Vec::new();
            loop {
                let n = match out.read(&mut raw) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                carry.extend_from_slice(&raw[..n]);
                let whole = carry.len() - carry.len() % 4;
                let mono: Vec<f32> = carry[..whole].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                carry.drain(..whole);
                let mut res = Vec::with_capacity(mono.len() / 2 + 1);
                dec.push(&mono, &mut res);
                if let Ok(mut b) = buf.lock() {
                    b.extend_from_slice(&res);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(SystemAudio { child })
}

// ── PATH do usuário ──────────────────────────────────────────────────────────

/// O PATH do shell de login do usuário (lido uma vez), mais as pastas de
/// sempre das CLIs.
pub fn user_path() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let home = std::env::var("HOME").unwrap_or_default();
        let mut dirs: Vec<String> = Vec::new();
        let mut add = |d: &str| {
            if !d.is_empty() && !dirs.iter().any(|x| x == d) {
                dirs.push(d.to_string());
            }
        };
        if let Some(p) = login_shell_path() {
            p.split(':').for_each(&mut add);
        }
        std::env::var("PATH").unwrap_or_default().split(':').for_each(&mut add);
        for d in [
            format!("{home}/.local/bin"),
            format!("{home}/.claude/local"),
            format!("{home}/.npm-global/bin"),
            format!("{home}/.antigravity/bin"),
            format!("{home}/.gemini/bin"),
            "/opt/homebrew/bin".into(),
            "/usr/local/bin".into(),
            "/Applications/Antigravity.app/Contents/Resources/app/bin".into(),
            "/usr/bin".into(),
            "/bin".into(),
        ] {
            add(&d);
        }
        dirs.join(":")
    })
}

fn login_shell_path() -> Option<String> {
    let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/zsh".into());
    let mut child = Command::new(shell)
        .args(["-ilc", "printf '__ESCRIBA__%s__ESCRIBA__' \"$PATH\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    let start = out.find("__ESCRIBA__")? + "__ESCRIBA__".len();
    let end = start + out[start..].find("__ESCRIBA__")?;
    Some(out[start..end].to_string())
}

/// Acha um executável no PATH do usuário.
pub fn which(name: &str) -> Option<PathBuf> {
    user_path().split(':').map(|d| PathBuf::from(d).join(name)).find(|p| p.is_file())
}

/// Abre um script no Terminal (para o login das CLIs, que é interativo).
pub fn open_in_terminal(script: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::settings::data_dir().join("cli");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("login.command");
    std::fs::write(&file, format!("#!/bin/zsh\nexport PATH=\"{}\"\nclear\n{script}\n", user_path())).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    Command::new("open").args(["-a", "Terminal"]).arg(&file).spawn().map_err(|e| format!("Não consegui abrir o Terminal: {e}"))?;
    Ok(())
}

/// Abre um arquivo, pasta ou link com o app padrão (`open`), ou mostra no Finder.
pub fn open(target: &str, reveal: bool) -> Result<(), String> {
    let mut cmd = Command::new("open");
    if reveal {
        cmd.arg("-R");
    }
    cmd.arg(target).spawn().map_err(|e| e.to_string())?;
    Ok(())
}
