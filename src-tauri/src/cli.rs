//! A IA da ata pela conta do usuário, sem chave de API: o Escriba roda a CLI
//! oficial em que a pessoa já entrou (Claude Code, Gemini CLI ou Codex) e usa
//! o plano dela. Serve só para texto (revisão e ata); o áudio continua indo
//! para o motor de transcrição com chave.

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;

/// "claude-cli" (Claude Code), "gemini-cli" (Antigravity, conta Google) e
/// "codex-cli" (ChatGPT). O Gemini CLI antigo com conta pessoal foi encerrado
/// pelo Google em 2026; o login Google agora passa pela CLI do Antigravity (`agy`).
pub const CLIS: [&str; 3] = ["claude-cli", "gemini-cli", "codex-cli"];

pub fn is_cli(provider: &str) -> bool {
    CLIS.contains(&provider)
}

pub(crate) fn bin_name(provider: &str) -> &'static str {
    match provider {
        "claude-cli" => "claude",
        "gemini-cli" => "agy",
        _ => "codex",
    }
}

pub fn label(provider: &str) -> &'static str {
    match provider {
        "claude-cli" => "Claude (conta)",
        "gemini-cli" => "Gemini (conta)",
        _ => "ChatGPT (conta)",
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

#[cfg(windows)]
pub(crate) const NO_WINDOW: u32 = 0x0800_0000;

/// Acha o executável: PATH, npm global ou ~/.local/bin.
pub fn find(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Ok(out) = std::process::Command::new("where.exe").arg(name).creation_flags(NO_WINDOW).output() {
            if out.status.success() {
                let lines: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect();
                // No Windows o "gemini" sem extensão é o script do bash: o .cmd é o que roda.
                if let Some(p) = lines.iter().find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("exe"))) {
                    return Some(p.clone());
                }
            }
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let p = PathBuf::from(appdata).join("npm").join(format!("{name}.cmd"));
            if p.exists() {
                return Some(p);
            }
        }
        if let Some(h) = home() {
            for dir in [h.join(".local").join("bin"), h.join(".gemini").join("bin")] {
                let p = dir.join(format!("{name}.exe"));
                if p.exists() {
                    return Some(p);
                }
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::which(name)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let out = std::process::Command::new("which").arg(name).output().ok()?;
        let first = String::from_utf8_lossy(&out.stdout).lines().next()?.trim().to_string();
        (!first.is_empty()).then(|| PathBuf::from(first))
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub logged_in: bool,
    /// E-mail / plano, quando a CLI guarda.
    pub account: String,
}

fn read_json(p: PathBuf) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

pub fn status(provider: &str) -> CliStatus {
    let installed = find(bin_name(provider)).is_some();
    let h = home().unwrap_or_default();
    let (logged_in, account) = match provider {
        "claude-cli" => {
            let creds = read_json(h.join(".claude").join(".credentials.json")).unwrap_or_default();
            let ok = creds["claudeAiOauth"]["accessToken"].as_str().is_some_and(|t| !t.trim().is_empty());
            // No macOS o Claude Code guarda o login nas Chaves, não no arquivo.
            // Só confere se o item existe (sem -w, então não pede a senha do Mac).
            #[cfg(target_os = "macos")]
            let ok = ok
                || std::process::Command::new("/usr/bin/security")
                    .args(["find-generic-password", "-s", "Claude Code-credentials"])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success());
            let email = read_json(h.join(".claude.json")).and_then(|p| p["oauthAccount"]["emailAddress"].as_str().map(str::to_string)).unwrap_or_default();
            let plan = creds["claudeAiOauth"]["subscriptionType"].as_str().unwrap_or("").to_string();
            (ok, [email, plan].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))
        }
        "gemini-cli" => {
            // `agy login` (Antigravity) grava o token aqui; os caminhos antigos do
            // Gemini CLI (oauth_creds.json/google_accounts.json) não são mais criados.
            let token = h.join(".gemini").join("antigravity-acp").join("antigravity-oauth-token");
            let ok = token.exists();
            let email = read_json(token)
                .and_then(|v| {
                    v["email"].as_str()
                        .or_else(|| v["account"].as_str())
                        .or_else(|| v["account"]["email"].as_str())
                        .map(str::to_string)
                })
                .unwrap_or_default();
            (ok, email)
        }
        _ => {
            let auth = read_json(h.join(".codex").join("auth.json"));
            let ok = auth.as_ref().is_some_and(|a| !a["tokens"].is_null() || a["OPENAI_API_KEY"].as_str().is_some_and(|k| !k.is_empty()));
            (ok, String::new())
        }
    };
    CliStatus { id: provider.into(), name: label(provider).into(), installed, logged_in: installed && logged_in, account }
}

pub fn all_status() -> Vec<CliStatus> {
    CLIS.iter().map(|p| status(p)).collect()
}

/// Abre um terminal visível para a pessoa entrar na conta (instala a CLI antes, se faltar).
#[cfg(target_os = "macos")]
pub fn login(provider: &str) -> Result<String, String> {
    if !is_cli(provider) {
        return Err("CLI desconhecida.".into());
    }
    let quote = |p: &PathBuf| format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"));
    let (install, login_args) = match provider {
        "claude-cli" => ("curl -fsSL https://claude.ai/install.sh | bash && export PATH=\"$HOME/.local/bin:$PATH\"", "auth login"),
        "gemini-cli" => ("echo 'Instale o Antigravity e volte aqui.'; open 'https://antigravity.google/download'; exit 0", "login"),
        _ => ("if command -v brew >/dev/null; then brew install --cask codex; else npm install -g @openai/codex; fi", "login"),
    };
    let name = bin_name(provider);
    let step = match find(name) {
        Some(bin) => format!("{} {login_args}", quote(&bin)),
        None => format!("echo 'Instalando...'; {install}; {name} {login_args}"),
    };
    let tip = if provider == "gemini-cli" { "Entre com a sua conta Google no navegador." } else { "Siga as instruções no navegador." };
    let script = format!(
        "printf '\\033[33mEscriba: entrando na sua conta ({})\\033[0m\\n'\necho '{tip}'\necho\n{step}\necho\nprintf '\\033[32mPronto! Pode fechar esta janela e voltar ao Escriba.\\033[0m\\n'",
        label(provider)
    );
    crate::macos::open_in_terminal(&script)?;
    Ok("Terminal aberto: entre na conta e volte aqui.".into())
}

/// Abre um PowerShell visível para a pessoa entrar na conta (instala a CLI antes, se faltar).
#[cfg(not(target_os = "macos"))]
pub fn login(provider: &str) -> Result<String, String> {
    if !is_cli(provider) {
        return Err("CLI desconhecida.".into());
    }
    let name = bin_name(provider);
    let found = find(name);
    let run = |bin: &PathBuf, args: &str| format!("& '{}' {args}", bin.to_string_lossy().replace('\'', "''"));
    let (install, login) = match provider {
        "claude-cli" => ("irm https://claude.ai/install.ps1 | iex; $env:Path += \";$HOME\\.local\\bin\"", "claude auth login"),
        "gemini-cli" => ("Write-Host 'Instale o Antigravity e volte aqui.'; Start-Process 'https://antigravity.google/download'", "agy login"),
        _ => ("npm install -g @openai/codex", "codex login"),
    };
    let step = match &found {
        Some(bin) => run(bin, login.split_once(' ').map(|(_, a)| a).unwrap_or("")),
        None => format!("Write-Host 'Instalando...'; {install}; {login}"),
    };
    let tip = if provider == "gemini-cli" { "Entre com a sua conta Google no navegador." } else { "Siga as instruções no navegador." };
    let script = format!(
        "Write-Host 'Escriba: entrando na sua conta ({})' -ForegroundColor Yellow; Write-Host '{tip}'; Write-Host ''; {step}; Write-Host ''; Write-Host 'Pronto! Pode fechar esta janela e voltar ao Escriba.' -ForegroundColor Green",
        label(provider)
    );
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "Escriba - login", "powershell", "-NoExit", "-Command", &script])
            .spawn()
            .map_err(|e| format!("Não consegui abrir o terminal: {e}"))?;
        Ok("Terminal aberto: entre na conta e volte aqui.".into())
    }
    #[cfg(not(windows))]
    {
        let _ = script;
        Err("Só no Windows.".into())
    }
}

/// Pasta neutra onde a CLI roda (ela não mexe em projeto nenhum).
pub(crate) fn workdir() -> PathBuf {
    let d = crate::settings::data_dir().join("cli");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// O que vai na entrada da CLI: instruções + pedido.
pub fn prompt_text(system: &str, user: &str) -> String {
    format!("INSTRUÇÕES (siga à risca):\n{system}\n\n---\n\n{user}")
}

/// Uma resposta de texto pela CLI. Tudo vai pela entrada padrão (sem limite de tamanho).
pub async fn complete(provider: &str, system: &str, user: &str) -> Result<String, String> {
    complete_model(provider, "", system, user).await
}

pub async fn complete_model(provider: &str, model: &str, system: &str, user: &str) -> Result<String, String> {
    use tokio::io::AsyncWriteExt;
    let st = status(provider);
    let name = label(provider);
    if !st.installed {
        return Err(format!("{name}: a CLI não está instalada (Configurações → IA da ata → Entrar)."));
    }
    if !st.logged_in {
        return Err(format!("{name}: falta entrar na conta (Configurações → IA da ata → Entrar)."));
    }
    let bin = find(bin_name(provider)).ok_or_else(|| format!("{name}: CLI não encontrada."))?;
    let dir = workdir();
    let out_file = dir.join(format!("resposta-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out_file);

    let mut cmd = tokio::process::Command::new(&bin);
    match provider {
        // Sem ferramentas: o Claude Code só escreve texto.
        "claude-cli" => {
            cmd.args(["-p", "--tools", "", "--output-format", "text", "--system-prompt", "Você é o redator de atas do Escriba. Siga as instruções que vêm na mensagem e responda só o que elas pedem."]);
        }
        // Antigravity: o pedido vai como mensagem stream-json pela entrada;
        // sem aprovação automática, então ele não executa nada no PC.
        "gemini-cli" => {
            cmd.args(["--sandbox", "--disable-slash-commands", "--print-timeout", "600s", "--input-format=stream-json", "--output-format=stream-json", "--print="]);
            if !model.trim().is_empty() {
                cmd.arg(format!("--model={}", model.trim()));
            }
        }
        _ => {
            cmd.args(["exec", "--skip-git-repo-check", "-s", "read-only", "-o"]).arg(&out_file).arg("-");
        }
    }
    cmd.current_dir(&dir).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(NO_WINDOW);
    // Apps abertos pelo Finder não têm o PATH do terminal (o codex precisa do node).
    #[cfg(target_os = "macos")]
    cmd.env("PATH", crate::macos::user_path());
    let mut child = cmd.spawn().map_err(|e| format!("{name}: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let input = if provider == "gemini-cli" {
            format!("{}\n", serde_json::json!({ "event": "user", "message": { "role": "user", "content": prompt_text(system, user) } }))
        } else {
            prompt_text(system, user)
        };
        stdin.write_all(input.as_bytes()).await.map_err(|e| format!("{name}: {e}"))?;
        drop(stdin);
    }
    let out = tokio::time::timeout(Duration::from_secs(600), child.wait_with_output())
        .await
        .map_err(|_| format!("{name}: demorou mais de 10 minutos."))?
        .map_err(|e| format!("{name}: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if provider == "gemini-cli" {
        // A última linha "result" traz a resposta (ou o erro).
        let result = text.lines().rev().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).find(|v| v["event"] == "result");
        return match result {
            Some(r) if r["result"]["status"] == "SUCCESS" && !r["result"]["response"].as_str().unwrap_or("").trim().is_empty() => {
                Ok(r["result"]["response"].as_str().unwrap_or("").trim().to_string())
            }
            Some(r) => {
                let e = r["result"]["error"].as_str().unwrap_or("sem resposta").to_string();
                let low = e.to_lowercase();
                if low.contains("login") || low.contains("auth") || low.contains("sign in") {
                    Err(format!("{name}: o login expirou. Entre de novo em Configurações → IA da ata."))
                } else {
                    Err(format!("{name}: {}", e.chars().take(300).collect::<String>()))
                }
            }
            None => Err(format!("{name}: {}", String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>())),
        };
    }
    if provider == "codex-cli" {
        if let Ok(t) = std::fs::read_to_string(&out_file) {
            text = t.trim().to_string();
        }
        let _ = std::fs::remove_file(&out_file);
    }
    if out.status.success() && !text.is_empty() {
        return Ok(text);
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let msg = if err.is_empty() { text } else { err };
    let low = msg.to_lowercase();
    if low.contains("no longer supported") {
        return Err(format!("{name}: o Google encerrou esse login. Atualize o Antigravity ou use a chave de API do Gemini."));
    }
    if low.contains("login") || low.contains("auth") || low.contains("credential") {
        return Err(format!("{name}: o login expirou. Entre de novo em Configurações → IA da ata."));
    }
    Err(format!("{name}: {}", msg.chars().take(300).collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chama as CLIs de verdade (só roda com `cargo test -- --ignored`).
    #[test]
    #[ignore]
    fn real_cli_answers() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        for p in CLIS {
            let st = status(p);
            println!("{p}: instalado={} logado={} conta={}", st.installed, st.logged_in, st.account);
            if st.logged_in {
                let r = rt.block_on(complete(p, "Responda SOMENTE com um JSON: {\"ok\": true, \"resumo\": \"frase curta\"}", "Resuma: decidimos subir a versão 2.1 na sexta e o Levi faz o deploy."));
                println!("  -> {r:?}");
                assert!(r.is_ok());
            }
        }
    }
}
