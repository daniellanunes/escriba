//! Do áudio à ata: transcreve, descobre quem é você, junta as falas, revisa
//! as palavras mal ouvidas (sem reescrever nada), escreve a ata e entrega
//! (Markdown, webhooks, aviso na tela).

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Deserialize;

use crate::audio;
use crate::meetings::{self, Meeting, Minutes, Segment, Speaker, Task, Topic};
use crate::settings;
use crate::transcribe::{self, Raw, Speakers};

/// Reuniões sendo processadas agora (para não rodar duas vezes a mesma).
static BUSY: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn set_status(id: &str, status: &str, progress: &str) {
    let _ = meetings::update(id, |m| {
        m.status = status.into();
        m.progress = progress.into();
        m.error.clear();
    });
}

/// Processa a reunião em segundo plano.
pub fn spawn(id: String, retranscribe: bool) {
    tauri::async_runtime::spawn(async move {
        {
            let mut b = BUSY.lock().unwrap_or_else(|e| e.into_inner());
            if b.contains(&id) {
                return;
            }
            b.push(id.clone());
        }
        let r = process(&id, retranscribe).await;
        BUSY.lock().unwrap_or_else(|e| e.into_inner()).retain(|x| x != &id);
        if let Err(e) = r {
            crate::log(format!("reunião {id}: {e}"));
            let _ = meetings::update(&id, |m| {
                m.status = "error".into();
                m.error = e.clone();
                m.progress.clear();
            });
            crate::notify_done(&id, false);
        }
    });
}

async fn process(id: &str, retranscribe: bool) -> Result<(), String> {
    let s = settings::load();
    let m = meetings::load(id).ok_or("Reunião não encontrada.")?;
    let dir = meetings::dir_of(id);

    // 1. Transcrição (pula se já existe e só a ata vai ser refeita).
    if m.segments.is_empty() || retranscribe {
        set_status(id, "transcribing", "Transcrevendo…");
        let pid = id.to_string();
        let progress = move |p: String| {
            let _ = meetings::update(&pid, |m| m.progress = p.clone());
        };
        let (raws, kind) = transcribe::run(&dir, &m.title, &s, transcribe::Progress(&progress)).await?;
        if raws.is_empty() {
            return Err("Não ouvi fala nenhuma na gravação. Confira se o microfone e o som do PC estavam funcionando.".into());
        }
        let (speakers, segments) = build(&raws, kind, &dir, &s.me());
        meetings::update(id, |m| {
            m.speakers = speakers.clone();
            m.segments = segments.clone();
            m.segments_raw.clear();
            m.fixed = 0;
            m.stt = format!("{} · {}", crate::ai::provider_label(&s.stt_provider), s.stt_model());
        })?;

        // 2. Revisão das palavras mal ouvidas.
        if s.fix_transcript {
            set_status(id, "reviewing", "Revisando nomes e termos…");
            let m = meetings::load(id).ok_or("Reunião sumiu.")?;
            let (fixed, n) = fix_transcript(&m, &s.vocab_list()).await;
            if n > 0 {
                meetings::update(id, |m| {
                    m.segments_raw = m.segments.clone();
                    m.segments = fixed.clone();
                    m.fixed = n;
                })?;
            }
        }
    }

    // 3. A ata.
    set_status(id, "writing", "Escrevendo a ata…");
    let m = meetings::load(id).ok_or("Reunião sumiu.")?;
    let (minutes, guesses) = write_minutes(&m, &s.vocab_list()).await?;

    // 4. Entrega.
    let m = meetings::update(id, |m| {
        m.minutes = Some(minutes.clone());
        // Cada ata nova traz os seus palpites: os antigos saem.
        for sp in &mut m.speakers {
            sp.guess.clear();
            if let Some(g) = guesses.get(&sp.name) {
                if !sp.is_me && sp.name.starts_with("Participante") {
                    sp.guess = g.clone();
                }
            }
        }
        m.status = "done".into();
        m.progress.clear();
        m.error.clear();
    })?;
    cleanup_audio(&m);
    deliver(id).await;
    crate::notify_done(id, true);
    Ok(())
}

/// O áudio: guardado (só o misturado, para ouvir) ou apagado.
fn cleanup_audio(m: &Meeting) {
    let dir = meetings::dir_of(&m.id);
    let mix = audio::mix_path(&dir);
    if m.keep_audio {
        if !mix.exists() {
            let _ = audio::mix_to(&audio::mic_path(&dir), &audio::pc_path(&dir), &mix);
        }
        if mix.exists() {
            let _ = std::fs::remove_file(audio::mic_path(&dir));
            let _ = std::fs::remove_file(audio::pc_path(&dir));
            let _ = meetings::update(&m.id, |m| m.has_audio = true);
        }
    } else {
        for p in [mix, audio::mic_path(&dir), audio::pc_path(&dir)] {
            let _ = std::fs::remove_file(p);
        }
        let _ = meetings::update(&m.id, |m| m.has_audio = false);
    }
}

/// Markdown na pasta escolhida + webhooks.
pub async fn deliver(id: &str) {
    let s = settings::load();
    let Some(m) = meetings::load(id) else { return };
    let md = meetings::markdown(&m);
    if !s.markdown_dir.trim().is_empty() {
        let dir = std::path::PathBuf::from(s.markdown_dir.trim());
        let _ = std::fs::create_dir_all(&dir);
        // A mesma reunião reescreve o mesmo arquivo.
        let path = if m.markdown_file.is_empty() { dir.join(meetings::file_name(&m)) } else { std::path::PathBuf::from(&m.markdown_file) };
        match std::fs::write(&path, &md) {
            Ok(()) => {
                let p = path.to_string_lossy().to_string();
                let _ = meetings::update(id, |m| m.markdown_file = p.clone());
            }
            Err(e) => crate::log(format!("markdown: {e}")),
        }
    }
    // Memória do Obsidian: nota em <memória>/reunioes/ + link no index.md.
    if s.obsidian_memory {
        let existing = meetings::load(id).map(|x| x.memory_file).unwrap_or_default();
        match crate::obsidian::save(&m, &md, &existing) {
            Ok(path) => {
                let p = path.to_string_lossy().to_string();
                let _ = meetings::update(id, |m| m.memory_file = p.clone());
            }
            Err(e) => crate::log(format!("memória Obsidian: {e}")),
        }
    }
    let m = meetings::load(id).unwrap_or(m);
    for url in s.webhooks.iter().map(|u| u.trim()).filter(|u| u.starts_with("http")) {
        let body = serde_json::json!({ "event": "meeting.done", "meeting": m, "markdown": md });
        let r = crate::ai::client(30).post(url).header("X-Escriba-Token", &s.api_token).json(&body).send().await;
        match r {
            Ok(r) if r.status().is_success() => {}
            Ok(r) => crate::log(format!("webhook {url}: HTTP {}", r.status())),
            Err(e) => crate::log(format!("webhook {url}: {e}")),
        }
    }
}

// ── Falantes e falas ─────────────────────────────────────────────────────────

/// O grupo de um rótulo: os da OpenAI valem por bloco ("b3-A" → "b3").
fn group_of(label: &str) -> String {
    match label.split_once('-') {
        Some((g, _)) if g.starts_with('b') && g[1..].chars().all(|c| c.is_ascii_digit()) => g.to_string(),
        _ => String::new(),
    }
}

/// Quem é você: o falante cujas falas vêm, na maior parte, mais fortes no
/// microfone do que no som do PC.
pub fn identify_me(raws: &[Raw], mic: &[f32], pc: &[f32]) -> Vec<String> {
    let mut stats: HashMap<String, (f64, f64)> = HashMap::new();
    for r in raws {
        let (a, b) = ((r.start * 10.0) as usize, ((r.end * 10.0) as usize).max((r.start * 10.0) as usize + 1));
        let sum = |env: &[f32]| env.get(a.min(env.len())..b.min(env.len())).map(|w| w.iter().map(|x| f64::from(*x)).sum::<f64>()).unwrap_or(0.0);
        let (m, p) = (sum(mic), sum(pc));
        let dur = (r.end - r.start).max(0.1);
        let e = stats.entry(r.speaker.clone()).or_default();
        e.0 += dur;
        if m > p * 1.3 && m > 0.0 {
            e.1 += dur;
        }
    }
    let mut best: HashMap<String, (String, f64)> = HashMap::new();
    for (label, (total, mine)) in stats {
        let ratio = mine / total;
        if total < 2.0 || ratio < 0.5 {
            continue;
        }
        let g = group_of(&label);
        if best.get(&g).map(|(_, r)| ratio > *r).unwrap_or(true) {
            best.insert(g, (label, ratio));
        }
    }
    best.into_values().map(|(l, _)| l).collect()
}

/// Rótulos crus → falantes com nome; falas seguidas da mesma pessoa juntas.
pub fn build(raws: &[Raw], kind: Speakers, dir: &std::path::Path, me: &str) -> (Vec<Speaker>, Vec<Segment>) {
    let mut map: HashMap<String, String> = HashMap::new();
    let mut speakers: Vec<Speaker> = Vec::new();
    match kind {
        Speakers::Tracks => {
            speakers.push(Speaker { id: "me".into(), name: me.into(), is_me: true, guess: String::new() });
            speakers.push(Speaker { id: "others".into(), name: "Outros".into(), is_me: false, guess: String::new() });
            map.insert("me".into(), "me".into());
            map.insert("others".into(), "others".into());
        }
        Speakers::Diarized => {
            let mic = audio::mic_path(dir);
            let pc = audio::pc_path(dir);
            let mine = if mic.exists() && pc.exists() { identify_me(raws, &audio::envelope(&mic), &audio::envelope(&pc)) } else { Vec::new() };
            if !mine.is_empty() {
                speakers.push(Speaker { id: "me".into(), name: me.into(), is_me: true, guess: String::new() });
                for l in &mine {
                    map.insert(l.clone(), "me".into());
                }
            }
            let mut n = 0;
            for r in raws {
                if map.contains_key(&r.speaker) {
                    continue;
                }
                n += 1;
                let id = format!("p{n}");
                speakers.push(Speaker { id: id.clone(), name: format!("Participante {n}"), is_me: false, guess: String::new() });
                map.insert(r.speaker.clone(), id);
            }
        }
    }
    let mut segs: Vec<Segment> = Vec::new();
    for r in raws {
        let sp = map.get(&r.speaker).cloned().unwrap_or_else(|| "p1".into());
        match segs.last_mut() {
            Some(l) if l.speaker == sp && r.start - l.end < 2.0 && l.text.len() < 700 => {
                l.text.push(' ');
                l.text.push_str(r.text.trim());
                l.end = r.end.max(l.end);
            }
            _ => segs.push(Segment { start: r.start, end: r.end, speaker: sp, text: r.text.trim().to_string() }),
        }
    }
    // Falantes que sobraram sem fala nenhuma saem da lista.
    speakers.retain(|s| segs.iter().any(|g| g.speaker == s.id));
    (speakers, segs)
}

// ── Revisão da transcrição ───────────────────────────────────────────────────

const FIX_SYSTEM: &str = "Você revisa transcrições automáticas de reuniões em português do Brasil. \
Corrija SOMENTE: palavras que o reconhecimento de voz ouviu errado (trocadas por outra de som parecido que não faz sentido no contexto), \
nomes próprios, siglas e termos técnicos (siga a lista de nomes e termos) e pontuação. \
NÃO resuma, NÃO reescreva frases, NÃO mude o sentido, NÃO remova nem acrescente falas, NÃO traduza, NÃO corrija gramática da fala \
(\"a gente vai\", \"tá\", \"pra\" ficam como estão). Mantenha EXATAMENTE as mesmas linhas, cada uma começando com a mesma marcação \
\"[n] Nome:\". Em dúvida, mantenha a palavra original. Responda só com as linhas, sem comentários.";

fn para_tag(p: &str) -> Option<(usize, String)> {
    let p = p.trim();
    let rest = p.strip_prefix('[')?;
    let close = rest.find(']')?;
    let n: usize = rest[..close].trim().parse().ok()?;
    let after = rest[close + 1..].trim_start();
    let colon = after.find(':')?;
    Some((n, after[..colon].trim().to_string()))
}

/// O trecho corrigido é seguro? Mesmas linhas, mesmas marcações e quase o mesmo tamanho.
pub fn fix_ok(orig: &str, fixed: &str) -> bool {
    let a: Vec<&str> = orig.lines().filter(|p| !p.trim().is_empty()).collect();
    let b: Vec<&str> = fixed.lines().filter(|p| !p.trim().is_empty()).collect();
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let ratio = fixed.chars().count() as f64 / orig.chars().count().max(1) as f64;
    (0.85..=1.15).contains(&ratio) && a.iter().zip(&b).all(|(x, y)| para_tag(x).is_some() && para_tag(x) == para_tag(y))
}

async fn fix_transcript(m: &Meeting, vocab: &[String]) -> (Vec<Segment>, u32) {
    let lines: Vec<String> = m
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| format!("[{i}] {}: {}", meetings::speaker_name(m, &s.speaker).replace(':', ""), s.text.replace('\n', " ")))
        .collect();
    let mut out = m.segments.clone();
    let mut changed = 0u32;
    let mut chunk: Vec<String> = Vec::new();
    let mut chunks: Vec<Vec<String>> = Vec::new();
    for l in lines {
        if !chunk.is_empty() && chunk.iter().map(String::len).sum::<usize>() + l.len() > 6000 {
            chunks.push(std::mem::take(&mut chunk));
        }
        chunk.push(l);
    }
    if !chunk.is_empty() {
        chunks.push(chunk);
    }
    let vocab = if vocab.is_empty() { "(nenhum)".to_string() } else { vocab.join(", ") };
    for c in chunks {
        let orig = c.join("\n");
        let prompt = format!("Reunião: {}\nNomes e termos que podem aparecer: {vocab}\n\nTranscrição:\n{orig}", m.title);
        let fixed = match crate::ai::complete(FIX_SYSTEM, &prompt, false).await {
            Ok((t, _)) => t.trim().trim_start_matches("```text").trim_start_matches("```").trim_end_matches("```").trim().to_string(),
            Err(e) => {
                crate::log(format!("revisão: {e}"));
                continue;
            }
        };
        if !fix_ok(&orig, &fixed) {
            crate::log("revisão: trecho descartado (a IA mudou demais)".to_string());
            continue;
        }
        for line in fixed.lines().filter(|l| !l.trim().is_empty()) {
            let Some((n, _)) = para_tag(line) else { continue };
            let text = line.split_once(':').map(|(_, t)| t.trim().to_string()).unwrap_or_default();
            if let Some(seg) = out.get_mut(n) {
                if !text.is_empty() && seg.text != text {
                    seg.text = text;
                    changed += 1;
                }
            }
        }
    }
    (out, changed)
}

// ── A ata ────────────────────────────────────────────────────────────────────

const MINUTES_SYSTEM: &str = "Você escreve atas de reunião em português do Brasil, claras e fiéis. Use SOMENTE o que está na transcrição: \
não invente nomes, números, datas, decisões ou tarefas. Responda SOMENTE com um JSON válido neste formato: \
{\"resumo\": \"3 a 6 frases com o objetivo e o resultado da reunião\", \
\"pontos\": [{\"assunto\": \"tema curto\", \"detalhes\": \"o que foi dito sobre ele, 1 a 3 frases\"}], \
\"decisoes\": [\"decisão tomada, frase curta\"], \
\"tarefas\": [{\"tarefa\": \"verbo no infinitivo, até 14 palavras\", \"responsavel\": \"nome como aparece na transcrição, ou vazio\", \"prazo\": \"AAAA-MM-DD ou vazio\", \"trecho\": \"a fala da transcrição que gerou a tarefa, copiada\"}], \
\"pendencias\": [\"dúvida ou assunto que ficou em aberto\"], \
\"participantes\": [{\"rotulo\": \"Participante 1\", \"nome\": \"nome real\"}]}. \
Regras: tarefas só para ações concretas que alguém assumiu ou recebeu (não ideias soltas nem coisas já feitas), sem repetir; \
quem diz \"eu faço\"/\"deixa comigo\" é o responsável. Datas relativas (\"sexta\", \"quinta à tarde\", \"semana que vem\") viram a PRÓXIMA data no calendário que vem no pedido (nunca uma data anterior à reunião); \"hoje\" é a data da reunião. \
Em \"participantes\" só inclua um rótulo genérico (\"Participante N\") quando o nome real dele foi dito claramente na conversa \
(ex.: alguém pergunta \"Ana, como foi ontem?\" e o próximo a falar responde: esse é a Ana); nunca dê a um participante o nome do usuário dono da gravação; senão, deixe a lista vazia. Escreva nomes e termos como na lista de nomes e termos. \
Listas sem itens ficam [].";

#[derive(Deserialize, Default)]
#[serde(default)]
struct MinutesJson {
    resumo: String,
    pontos: Vec<TopicJson>,
    decisoes: Vec<String>,
    tarefas: Vec<TaskJson>,
    pendencias: Vec<String>,
    participantes: Vec<GuessJson>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TopicJson {
    assunto: String,
    detalhes: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TaskJson {
    tarefa: String,
    responsavel: String,
    prazo: String,
    trecho: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GuessJson {
    rotulo: String,
    nome: String,
}

async fn write_minutes(m: &Meeting, vocab: &[String]) -> Result<(Minutes, HashMap<String, String>), String> {
    let date = chrono::DateTime::from_timestamp(m.started, 0).map(|d| d.with_timezone(&chrono::Local)).unwrap_or_else(chrono::Local::now);
    let people: Vec<String> = m.speakers.iter().map(|s| if s.is_me { format!("{} (o usuário, dono da gravação)", s.name) } else { s.name.clone() }).collect();
    const DIAS: [&str; 7] = ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"];
    use chrono::Datelike;
    let dia = |d: chrono::NaiveDate| DIAS[d.weekday().num_days_from_monday() as usize];
    let today = date.date_naive();
    let calendar = (1..=14).filter_map(|i| today.checked_add_days(chrono::Days::new(i))).map(|d| format!("{} {}", dia(d), d.format("%Y-%m-%d"))).collect::<Vec<_>>().join(", ");
    let prompt = format!(
        "Reunião: {}\nData: {} ({}, hoje)\nPróximos dias: {}\nDuração: {}\nFalantes: {}\nNomes e termos: {}\n\nTranscrição:\n{}",
        m.title,
        date.format("%Y-%m-%d %H:%M"),
        dia(today),
        calendar,
        meetings::duration_label(m.duration_secs),
        people.join(", "),
        if vocab.is_empty() { "(nenhum)".to_string() } else { vocab.join(", ") },
        meetings::transcript_text(m)
    );
    let (raw, by) = crate::ai::complete(MINUTES_SYSTEM, &prompt, true).await?;
    let v = crate::ai::extract_json(&raw).ok_or("A IA não devolveu a ata no formato esperado.")?;
    let j: MinutesJson = serde_json::from_value(v).map_err(|e| format!("Ata em formato inesperado: {e}"))?;
    let mut seen: Vec<String> = Vec::new();
    let tasks = j
        .tarefas
        .into_iter()
        .filter(|t| !t.tarefa.trim().is_empty())
        .filter(|t| {
            let k = t.tarefa.trim().to_lowercase();
            let dup = seen.contains(&k);
            seen.push(k);
            !dup
        })
        .map(|t| Task { text: t.tarefa.trim().into(), owner: t.responsavel.trim().into(), due: t.prazo.trim().into(), quote: t.trecho.trim().into(), done: false })
        .collect();
    let clean = |v: Vec<String>| v.into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>();
    let guesses = j
        .participantes
        .into_iter()
        .filter(|g| !g.nome.trim().is_empty() && g.rotulo.starts_with("Participante"))
        // O nome do dono da gravação nunca vira palpite para outra pessoa.
        .filter(|g| !m.speakers.iter().any(|s| s.is_me && s.name.trim().eq_ignore_ascii_case(g.nome.trim())))
        .map(|g| (g.rotulo.trim().to_string(), g.nome.trim().to_string()))
        .collect();
    Ok((
        Minutes {
            summary: j.resumo.trim().into(),
            topics: j.pontos.into_iter().filter(|t| !t.assunto.trim().is_empty()).map(|t| Topic { title: t.assunto.trim().into(), details: t.detalhes.trim().into() }).collect(),
            decisions: clean(j.decisoes),
            tasks,
            open_points: clean(j.pendencias),
            by,
        },
        guesses,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(s: f64, e: f64, who: &str, t: &str) -> Raw {
        Raw { start: s, end: e, speaker: who.into(), text: t.into() }
    }

    #[test]
    fn finds_who_is_on_the_microphone() {
        // 10 s: speaker_1 fala nos 0-5 s (forte no microfone), speaker_0 nos 5-10 s (forte no PC).
        let mic: Vec<f32> = (0..100).map(|i| if i < 50 { 3000.0 } else { 300.0 }).collect();
        let pc: Vec<f32> = (0..100).map(|i| if i < 50 { 100.0 } else { 4000.0 }).collect();
        let raws = vec![raw(0.0, 5.0, "speaker_1", "oi"), raw(5.0, 10.0, "speaker_0", "olá")];
        assert_eq!(identify_me(&raws, &mic, &pc), vec!["speaker_1".to_string()]);
    }

    #[test]
    fn openai_blocks_find_me_in_each_block() {
        let mic: Vec<f32> = (0..200).map(|i| if i % 100 < 50 { 3000.0 } else { 0.0 }).collect();
        let pc: Vec<f32> = (0..200).map(|i| if i % 100 < 50 { 0.0 } else { 3000.0 }).collect();
        let raws = vec![raw(0.0, 5.0, "b1-B", "a"), raw(5.0, 10.0, "b1-A", "b"), raw(10.0, 15.0, "b2-A", "c"), raw(15.0, 20.0, "b2-B", "d")];
        let mut me = identify_me(&raws, &mic, &pc);
        me.sort();
        assert_eq!(me, vec!["b1-B".to_string(), "b2-A".to_string()]);
    }

    #[test]
    fn turns_are_joined_and_named() {
        let raws = vec![raw(0.0, 1.0, "speaker_0", "Bom dia."), raw(1.5, 2.0, "speaker_0", "Vamos lá."), raw(3.0, 4.0, "speaker_1", "Bora.")];
        let (sp, segs) = build(&raws, Speakers::Diarized, std::path::Path::new("nao-existe"), "Levi");
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].text, "Bom dia. Vamos lá.");
        assert_eq!(sp.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Participante 1", "Participante 2"]);
    }

    #[test]
    fn the_review_cannot_rewrite_the_meeting() {
        let orig = "[0] Levi: vamos usar o react nei tivo\n[1] Participante 1: beleza";
        assert!(fix_ok(orig, "[0] Levi: vamos usar o React Native\n[1] Participante 1: beleza"));
        assert!(!fix_ok(orig, "[0] Levi: vamos usar o React Native"));
        assert!(!fix_ok(orig, "[0] Ana: vamos usar o react nei tivo\n[1] Participante 1: beleza"));
        assert!(!fix_ok(orig, "[0] Levi: decidimos adotar React Native como tecnologia principal do app\n[1] Participante 1: beleza"));
    }
}
