//! As reuniões no disco: %APPDATA%\com.escriba.app\meetings\<id>\meeting.json
//! (e o áudio, enquanto é processado ou quando o usuário pede para guardar).

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Segment {
    /// Segundos desde o início da reunião.
    pub start: f64,
    pub end: f64,
    /// Id do falante (ver `Meeting::speakers`).
    pub speaker: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Speaker {
    pub id: String,
    pub name: String,
    /// É o usuário (a voz que veio do microfone).
    pub is_me: bool,
    /// Nome que a IA ouviu na conversa ("Pessoa 2 se apresentou como Ana"), só sugestão.
    pub guess: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Task {
    pub text: String,
    pub owner: String,
    /// "AAAA-MM-DD" ou "".
    pub due: String,
    /// A fala que gerou a tarefa, copiada da transcrição.
    pub quote: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Topic {
    pub title: String,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Minutes {
    pub summary: String,
    pub topics: Vec<Topic>,
    pub decisions: Vec<String>,
    pub tasks: Vec<Task>,
    /// Dúvidas e assuntos que ficaram em aberto.
    pub open_points: Vec<String>,
    /// Provedor/modelo que escreveu a ata.
    pub by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    /// "meet" | "teams" | "zoom" | "whatsapp" | "discord" | "slack" | "manual" | "api".
    pub platform: String,
    /// Unix (s).
    pub started: i64,
    pub ended: i64,
    pub duration_secs: u64,
    /// "recording" | "naming" | "transcribing" | "reviewing" | "writing" | "done" | "error".
    pub status: String,
    pub progress: String,
    pub error: String,
    /// Sugestão de título (do título da janela da reunião).
    pub title_hint: String,
    pub keep_audio: bool,
    /// Há um audio.wav guardado.
    pub has_audio: bool,
    pub sources: String,
    /// "elevenlabs · scribe_v2".
    pub stt: String,
    pub speakers: Vec<Speaker>,
    pub segments: Vec<Segment>,
    /// A transcrição antes da revisão da IA (para comparar), vazia se não houve revisão.
    pub segments_raw: Vec<Segment>,
    /// Quantos trechos a revisão corrigiu.
    pub fixed: u32,
    pub minutes: Option<Minutes>,
    /// Arquivo .md exportado, se houver.
    pub markdown_file: String,
    /// Nota da ata na memória do Obsidian, se houver.
    pub memory_file: String,
}

static LOCK: Mutex<()> = Mutex::new(());

pub fn root() -> PathBuf {
    crate::settings::data_dir().join("meetings")
}

pub fn dir_of(id: &str) -> PathBuf {
    root().join(id)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn load(id: &str) -> Option<Meeting> {
    if !valid_id(id) {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(dir_of(id).join("meeting.json")).ok()?).ok()
}

pub fn save(m: &Meeting) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = dir_of(&m.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("meeting.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("meeting.json")).map_err(|e| e.to_string())?;
    crate::emit_meeting(m);
    Ok(())
}

/// Carrega, muda e salva (a reunião tem que existir).
pub fn update(id: &str, f: impl FnOnce(&mut Meeting)) -> Result<Meeting, String> {
    let mut m = load(id).ok_or("Reunião não encontrada.")?;
    f(&mut m);
    save(&m)?;
    Ok(m)
}

pub fn list() -> Vec<Meeting> {
    let Ok(dirs) = std::fs::read_dir(root()) else { return Vec::new() };
    let mut out: Vec<Meeting> = dirs.flatten().filter_map(|d| load(&d.file_name().to_string_lossy())).collect();
    out.sort_by(|a, b| b.started.cmp(&a.started));
    out
}

/// A versão leve para a lista (sem a transcrição).
pub fn summary_of(m: &Meeting) -> Meeting {
    Meeting { segments: Vec::new(), segments_raw: Vec::new(), ..m.clone() }
}

pub fn delete(id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("Id inválido.".into());
    }
    std::fs::remove_dir_all(dir_of(id)).map_err(|e| e.to_string())
}

pub fn speaker_name(m: &Meeting, id: &str) -> String {
    m.speakers.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_else(|| id.to_string())
}

/// "[12:34]" (ou "[1:02:03]").
pub fn stamp(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("[{}:{:02}:{:02}]", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("[{:02}:{:02}]", s / 60, s % 60)
    }
}

/// A transcrição como texto: "[03:12] Ana: …", um parágrafo por fala.
pub fn transcript_text(m: &Meeting) -> String {
    m.segments
        .iter()
        .map(|s| {
            let who = speaker_name(m, &s.speaker);
            if who.is_empty() { format!("{} {}", stamp(s.start), s.text) } else { format!("{} {who}: {}", stamp(s.start), s.text) }
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn date_of(ts: i64) -> chrono::DateTime<chrono::Local> {
    chrono::DateTime::from_timestamp(ts, 0).map(|d| d.with_timezone(&chrono::Local)).unwrap_or_else(chrono::Local::now)
}

pub fn duration_label(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}h{:02}", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{} min", (secs / 60).max(1))
    }
}

/// A ata em Markdown (para o Obsidian, para copiar, para o webhook).
pub fn markdown(m: &Meeting) -> String {
    let d = date_of(m.started);
    let mut s = format!(
        "---\ntipo: ata\ndata: {}\nduracao: {}\nplataforma: {}\nescriba_id: {}\n---\n\n# {}\n\n",
        d.format("%Y-%m-%d %H:%M"),
        duration_label(m.duration_secs),
        crate::detect::label_of(&m.platform),
        m.id,
        m.title
    );
    let people: Vec<String> = m.speakers.iter().map(|p| p.name.clone()).collect();
    s.push_str(&format!("**Data:** {} · **Duração:** {}", d.format("%d/%m/%Y %H:%M"), duration_label(m.duration_secs)));
    if !people.is_empty() {
        s.push_str(&format!(" · **Participantes:** {}", people.join(", ")));
    }
    s.push_str("\n\n");
    if let Some(a) = &m.minutes {
        if !a.summary.is_empty() {
            s.push_str(&format!("## Resumo\n\n{}\n\n", a.summary));
        }
        if !a.topics.is_empty() {
            s.push_str("## Pontos discutidos\n\n");
            for t in &a.topics {
                s.push_str(&format!("- **{}** — {}\n", t.title, t.details));
            }
            s.push('\n');
        }
        if !a.decisions.is_empty() {
            s.push_str("## Decisões\n\n");
            for x in &a.decisions {
                s.push_str(&format!("- {x}\n"));
            }
            s.push('\n');
        }
        if !a.tasks.is_empty() {
            s.push_str("## Tarefas\n\n");
            for t in &a.tasks {
                let mut extra = Vec::new();
                if !t.owner.is_empty() {
                    extra.push(format!("responsável: {}", t.owner));
                }
                if !t.due.is_empty() {
                    extra.push(format!("prazo: {}", t.due));
                }
                let extra = if extra.is_empty() { String::new() } else { format!(" ({})", extra.join(", ")) };
                s.push_str(&format!("- [{}] {}{extra}\n", if t.done { "x" } else { " " }, t.text));
            }
            s.push('\n');
        }
        if !a.open_points.is_empty() {
            s.push_str("## Em aberto\n\n");
            for x in &a.open_points {
                s.push_str(&format!("- {x}\n"));
            }
            s.push('\n');
        }
    }
    if !m.segments.is_empty() {
        s.push_str("## Transcrição\n\n");
        s.push_str(&transcript_text(m));
        s.push('\n');
    }
    s
}

/// Nome de arquivo seguro: "2026-12-13 Daily.md".
pub fn file_name(m: &Meeting) -> String {
    let clean: String = m.title.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean: String = clean.chars().take(80).collect();
    format!("{} {}.md", date_of(m.started).format("%Y-%m-%d %Hh%M"), if clean.is_empty() { "Reunião".into() } else { clean })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_has_the_minutes() {
        let m = Meeting {
            id: "x".into(),
            title: "Daily: time/app".into(),
            started: 1_765_000_000,
            duration_secs: 900,
            speakers: vec![Speaker { id: "me".into(), name: "Levi".into(), is_me: true, guess: String::new() }],
            segments: vec![Segment { start: 75.0, end: 80.0, speaker: "me".into(), text: "Eu faço o deploy.".into() }],
            minutes: Some(Minutes {
                summary: "Alinhamento.".into(),
                tasks: vec![Task { text: "Fazer o deploy".into(), owner: "Levi".into(), ..Default::default() }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let md = markdown(&m);
        assert!(md.contains("## Resumo\n\nAlinhamento."));
        assert!(md.contains("- [ ] Fazer o deploy (responsável: Levi)"));
        assert!(md.contains("[01:15] Levi: Eu faço o deploy."));
        assert!(file_name(&m).ends_with(" Daily  time app.md".replace("  ", " ").as_str()));
    }
}
