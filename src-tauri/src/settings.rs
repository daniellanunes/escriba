//! Configurações do Escriba (settings.json na pasta de dados do app) e as
//! chaves de API (no Gerenciador de Credenciais do Windows ou nas Chaves do
//! macOS, nunca no JSON).

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static CACHE: Mutex<Option<Settings>> = Mutex::new(None);

pub fn init_dir(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    let _ = DATA_DIR.set(dir);
}

/// %APPDATA%\com.escriba.app (Windows) ou ~/Library/Application Support/com.escriba.app (macOS)
pub fn data_dir() -> PathBuf {
    DATA_DIR.get().cloned().unwrap_or_else(|| std::env::temp_dir().join("escriba"))
}

fn file() -> PathBuf {
    data_dir().join("settings.json")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DetectApps {
    pub meet: bool,
    pub teams: bool,
    pub zoom: bool,
    pub whatsapp: bool,
    pub discord: bool,
    pub slack: bool,
}

impl Default for DetectApps {
    fn default() -> Self {
        Self { meet: true, teams: true, zoom: true, whatsapp: true, discord: false, slack: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Models {
    pub elevenlabs: String,
    pub groq: String,
    pub openai: String,
    pub gemini: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AiModels {
    pub gemini: String,
    pub groq: String,
    pub openai: String,
    pub anthropic: String,
    /// Modelo do Gemini pela conta Google (Antigravity).
    #[serde(rename = "gemini-cli")]
    pub gemini_cli: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    // ── Gravação ──
    /// "auto" = grava sozinho | "ask" = abre a pílula e espera o comando | "off".
    pub detect_mode: String,
    pub detect_apps: DetectApps,
    /// Quando a reunião acaba durante a gravação: "stop" | "ask".
    pub on_meeting_end: String,
    /// Atalho global para gravar/parar.
    pub shortcut: String,
    /// Valor marcado por padrão em "salvar o áudio".
    pub keep_audio: bool,
    /// Nome do microfone ("" = padrão do sistema).
    pub mic_device: String,
    /// "top" | "top-right" | "bottom-right".
    pub pill_position: String,

    // ── Transcrição ──
    /// "elevenlabs" | "groq" | "openai" | "gemini".
    pub stt_provider: String,
    pub stt_models: Models,
    /// ElevenLabs: manda o glossário como "keyterms" (mais preciso, custa um pouco mais).
    pub elevenlabs_keyterms: bool,

    // ── Ata ──
    /// "gemini" | "groq" | "openai" | "anthropic" (chave de API) ou
    /// "claude-cli" | "gemini-cli" | "codex-cli" (conta da pessoa, pela CLI).
    pub ai_provider: String,
    pub ai_models: AiModels,
    /// Revisão da transcrição pela IA (só corrige palavras mal ouvidas).
    pub fix_transcript: bool,
    /// Como o usuário aparece na transcrição.
    pub my_name: String,
    /// Nomes, siglas e termos que aparecem nas reuniões (um por linha ou vírgula).
    pub vocabulary: String,

    // ── Respostas ao vivo ──
    /// Abre a janelinha e responde sozinho quando uma reunião começa.
    pub live_enabled: bool,
    /// Quem transcreve ao vivo: "gemini" | "groq" | "openai".
    pub live_stt: String,
    /// Quem escreve a resposta (os mesmos provedores da ata).
    pub live_ai: String,
    /// Modelo da resposta ("" = o recomendado do provedor).
    pub live_model: String,
    /// "interview" = as perguntas são para mim | "group" = só quando falam comigo.
    pub live_mode: String,
    /// Como me chamam, separado por vírgula.
    pub live_names: String,
    /// "pt-BR" | "en-US" | "" (automático).
    pub live_language: String,
    /// Currículo, projetos e jeito de falar: a única fonte de fatos das respostas.
    pub live_profile: String,
    /// Tamanho da letra da janelinha.
    pub live_font: u32,

    // ── Integrações ──
    pub api_enabled: bool,
    pub api_port: u16,
    pub api_token: String,
    pub webhooks: Vec<String>,
    /// Pasta onde cada ata vira um .md (ex.: o cofre do Obsidian). "" = desligado.
    pub markdown_dir: String,
    /// Guarda cada ata na memória do Obsidian (pasta com index.md do cofre) e liga no index.
    pub obsidian_memory: bool,

    // ── Sistema ──
    /// "system" | "light" | "dark".
    pub theme: String,
    pub autostart: bool,
    /// Já passou pela tela de boas-vindas.
    pub onboarded: bool,
    /// Já avisou que fechar a janela deixa o Escriba rodando na bandeja.
    pub tray_hint_shown: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            detect_mode: "ask".into(),
            detect_apps: DetectApps::default(),
            on_meeting_end: "stop".into(),
            shortcut: "Ctrl+Alt+R".into(),
            keep_audio: false,
            mic_device: String::new(),
            pill_position: "top".into(),
            stt_provider: "elevenlabs".into(),
            stt_models: Models::default(),
            elevenlabs_keyterms: true,
            ai_provider: "gemini".into(),
            ai_models: AiModels::default(),
            fix_transcript: true,
            my_name: "Você".into(),
            vocabulary: String::new(),
            live_enabled: false,
            live_stt: "gemini".into(),
            live_ai: "claude-cli".into(),
            live_model: String::new(),
            live_mode: "interview".into(),
            live_names: String::new(),
            live_language: "pt-BR".into(),
            live_profile: String::new(),
            live_font: 18,
            api_enabled: true,
            api_port: 47_821,
            api_token: String::new(),
            webhooks: Vec::new(),
            markdown_dir: String::new(),
            obsidian_memory: true,
            theme: "system".into(),
            autostart: true,
            onboarded: false,
            tray_hint_shown: false,
        }
    }
}

impl Default for Models {
    fn default() -> Self {
        Self {
            elevenlabs: "scribe_v2".into(),
            groq: "whisper-large-v3".into(),
            openai: "gpt-4o-transcribe-diarize".into(),
            gemini: "gemini-flash-latest".into(),
        }
    }
}

impl Default for AiModels {
    fn default() -> Self {
        Self {
            gemini: "gemini-flash-latest".into(),
            groq: "openai/gpt-oss-120b".into(),
            openai: "gpt-5-mini".into(),
            anthropic: "claude-sonnet-5-5".into(),
            gemini_cli: "gemini-4-neon-medium".into(),
        }
    }
}

impl Settings {
    pub fn stt_model(&self) -> String {
        let m = match self.stt_provider.as_str() {
            "groq" => &self.stt_models.groq,
            "openai" => &self.stt_models.openai,
            "gemini" => &self.stt_models.gemini,
            _ => &self.stt_models.elevenlabs,
        };
        if m.trim().is_empty() {
            let d = Models::default();
            match self.stt_provider.as_str() {
                "groq" => d.groq,
                "openai" => d.openai,
                "gemini" => d.gemini,
                _ => d.elevenlabs,
            }
        } else {
            m.trim().to_string()
        }
    }

    pub fn ai_model(&self, provider: &str) -> String {
        let d = AiModels::default();
        let (m, def) = match provider {
            "groq" => (&self.ai_models.groq, d.groq),
            "openai" => (&self.ai_models.openai, d.openai),
            "anthropic" => (&self.ai_models.anthropic, d.anthropic),
            "gemini-cli" => (&self.ai_models.gemini_cli, d.gemini_cli),
            _ => (&self.ai_models.gemini, d.gemini),
        };
        if m.trim().is_empty() { def } else { m.trim().to_string() }
    }

    /// O glossário como lista (sem repetidos, sem vazios).
    pub fn vocab_list(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for w in self.vocabulary.split([',', ';', '\n']) {
            let w = w.trim();
            if !w.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(w)) {
                out.push(w.to_string());
            }
        }
        out
    }

    /// Os nomes pelos quais me chamam na reunião.
    pub fn my_names(&self) -> Vec<String> {
        let mut out: Vec<String> = self.live_names.split([',', ';', '\n']).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
        if out.is_empty() && self.me() != "Você" {
            out.push(self.me());
        }
        out
    }

    pub fn me(&self) -> String {
        let n = self.my_name.trim();
        if n.is_empty() { "Você".into() } else { n.to_string() }
    }
}

pub fn random_token() -> String {
    let mut b = [0u8; 24];
    let _ = getrandom::getrandom(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn load() -> Settings {
    if let Some(s) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return s;
    }
    let mut s: Settings = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if s.api_token.is_empty() {
        s.api_token = random_token();
        let _ = write(&s);
    }
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.clone());
    s
}

fn write(s: &Settings) -> Result<(), String> {
    let tmp = file().with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, file()).map_err(|e| e.to_string())
}

pub fn save(s: &Settings) -> Result<(), String> {
    write(s)?;
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.clone());
    Ok(())
}

// ── Chaves de API (Gerenciador de Credenciais do Windows / Chaves do macOS) ──

pub const KEY_NAMES: [&str; 5] = ["elevenlabs", "groq", "openai", "gemini", "anthropic"];

#[cfg(any(windows, target_os = "macos"))]
fn entry(name: &str) -> Option<keyring::Entry> {
    keyring::Entry::new("Escriba", &format!("api-key:{name}")).ok()
}

/// A chave de um provedor (ou a variável de ambiente equivalente, para testes).
pub fn secret(name: &str) -> Option<String> {
    #[cfg(any(windows, target_os = "macos"))]
    if let Some(v) = entry(name).and_then(|e| e.get_password().ok()).filter(|v| !v.trim().is_empty()) {
        return Some(v);
    }
    let env = match name {
        "elevenlabs" => "ELEVENLABS_API_KEY",
        "groq" => "GROQ_API_KEY",
        "openai" => "OPENAI_API_KEY",
        "gemini" => "GEMINI_API_KEY",
        "anthropic" => "ANTHROPIC_API_KEY",
        _ => return None,
    };
    std::env::var(env).ok().filter(|v| !v.trim().is_empty())
}

pub fn set_secret(name: &str, value: &str) -> Result<(), String> {
    if !KEY_NAMES.contains(&name) {
        return Err("Provedor desconhecido.".into());
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        let e = entry(name).ok_or("Não consegui abrir o cofre de senhas do sistema.")?;
        if value.trim().is_empty() {
            return match e.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(err) => Err(err.to_string()),
            };
        }
        e.set_password(value.trim()).map_err(|err| err.to_string())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = value;
        Err("Só no Windows e no macOS.".into())
    }
}
