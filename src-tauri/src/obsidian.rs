//! Memória no Obsidian: acha o cofre registrado no Obsidian e, dentro dele, a
//! pasta de memória (a que tem um `index.md`, de preferência `cerebro`). Cada ata
//! pronta vira uma nota em `<memória>/reunioes/` e ganha um link no `index.md`,
//! para entrar no grafo.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::meetings::{self, Meeting};

/// Subpasta da memória onde as atas ficam (no mesmo estilo de `projetos/`, `decisoes/`).
const FOLDER: &str = "reunioes";
/// Seção do `index.md` que lista as atas.
const SECTION: &str = "## Reuniões";

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStatus {
    /// Obsidian instalado (tem a configuração dele no PC).
    pub installed: bool,
    /// Cofre onde a memória foi achada.
    pub vault: String,
    /// Pasta da memória (a que tem o index.md). Vazio se não achou.
    pub memory: String,
}

/// Onde o Obsidian guarda a configuração: `%APPDATA%` no Windows,
/// `~/Library/Application Support` no macOS.
fn config_root() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    return std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library").join("Application Support"));
    #[cfg(not(target_os = "macos"))]
    return std::env::var_os("APPDATA").map(PathBuf::from);
}

/// Cofres registrados no Obsidian (`obsidian/obsidian.json` na pasta de configuração), o aberto primeiro.
fn vaults() -> (bool, Vec<PathBuf>) {
    let Some(root) = config_root() else { return (false, Vec::new()) };
    let cfg = root.join("obsidian").join("obsidian.json");
    let Ok(text) = std::fs::read_to_string(&cfg) else { return (false, Vec::new()) };
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let mut list: Vec<(bool, i64, PathBuf)> = v["vaults"]
        .as_object()
        .map(|o| {
            o.values()
                .filter_map(|x| {
                    let p = PathBuf::from(x["path"].as_str()?);
                    p.is_dir().then(|| (x["open"].as_bool().unwrap_or(false), x["ts"].as_i64().unwrap_or(0), p))
                })
                .collect()
        })
        .unwrap_or_default();
    // Aberto primeiro, depois o mais recente.
    list.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    (true, list.into_iter().map(|(_, _, p)| p).collect())
}

/// A pasta de memória de um cofre: `cerebro/` se tiver index.md, senão a primeira
/// subpasta com index.md, senão a raiz do cofre se ela tiver index.md.
fn memory_in(vault: &Path) -> Option<PathBuf> {
    let preferred = vault.join("cerebro");
    if preferred.join("index.md").is_file() {
        return Some(preferred);
    }
    let mut subs: Vec<PathBuf> = std::fs::read_dir(vault)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .filter(|p| p.join("index.md").is_file())
        .collect();
    subs.sort();
    if let Some(p) = subs.into_iter().next() {
        return Some(p);
    }
    vault.join("index.md").is_file().then(|| vault.to_path_buf())
}

pub fn status() -> MemoryStatus {
    let (installed, list) = vaults();
    for v in &list {
        if let Some(mem) = memory_in(v) {
            return MemoryStatus { installed, vault: v.to_string_lossy().into(), memory: mem.to_string_lossy().into() };
        }
    }
    MemoryStatus { installed, ..Default::default() }
}

/// Grava a ata na memória e liga no index.md. Reaproveita `existing` (o arquivo
/// já criado para essa reunião), para não duplicar ao refazer a ata.
pub fn save(m: &Meeting, md: &str, existing: &str) -> Result<PathBuf, String> {
    let st = status();
    if st.memory.is_empty() {
        return Err("nenhum cofre do Obsidian com memória (index.md) encontrado".into());
    }
    let mem = PathBuf::from(&st.memory);
    let path = if !existing.is_empty() && Path::new(existing).starts_with(&mem) {
        PathBuf::from(existing)
    } else {
        mem.join(FOLDER).join(meetings::file_name(m))
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, md).map_err(|e| e.to_string())?;
    link_in_index(&mem, &path, m)?;
    Ok(path)
}

/// Põe `- [[reunioes/<nota>]] — <título>` na seção "## Reuniões" do index.md
/// (a mais nova em cima). Não repete se o link já estiver lá.
fn link_in_index(mem: &Path, note: &Path, m: &Meeting) -> Result<(), String> {
    let index = mem.join("index.md");
    let text = std::fs::read_to_string(&index).map_err(|e| e.to_string())?;
    let rel = note.strip_prefix(mem).unwrap_or(note).with_extension("");
    let target = rel.to_string_lossy().replace('\\', "/");
    let link = format!("[[{target}]]");
    if text.contains(&link) {
        return Ok(());
    }
    let line = format!("- {link} — {}", m.title.trim());
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let out = match text.find(SECTION) {
        Some(i) => {
            // Logo depois da linha do título da seção.
            let after = text[i..].find('\n').map(|j| i + j + 1).unwrap_or(text.len());
            format!("{}{line}{nl}{}", &text[..after], &text[after..])
        }
        None => {
            let sep = if text.ends_with('\n') { "" } else { nl };
            format!("{text}{sep}{nl}{SECTION}{nl}{line}{nl}")
        }
    };
    std::fs::write(&index, out).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("escriba-obsidian-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn index_gets_section_and_no_duplicates() {
        let mem = tmp("idx");
        std::fs::write(mem.join("index.md"), "# Index\n\n## Projetos\n- [[projetos/x]]\n").unwrap();
        let m = Meeting { title: "Daily".into(), ..Default::default() };
        let note = mem.join(FOLDER).join("2026-12-14 10h00 Daily.md");
        link_in_index(&mem, &note, &m).unwrap();
        link_in_index(&mem, &note, &m).unwrap();
        let text = std::fs::read_to_string(mem.join("index.md")).unwrap();
        assert!(text.contains("## Reuniões\n- [[reunioes/2026-12-14 10h00 Daily]] — Daily\n"));
        assert_eq!(text.matches("[[reunioes/2026-12-14 10h00 Daily]]").count(), 1);
        assert!(text.starts_with("# Index\n\n## Projetos\n- [[projetos/x]]\n"));
    }

    #[test]
    fn newest_goes_on_top_of_existing_section() {
        let mem = tmp("top");
        std::fs::write(mem.join("index.md"), "# Index\n\n## Reuniões\n- [[reunioes/a]] — A\n\n## Pessoas\n").unwrap();
        let m = Meeting { title: "B".into(), ..Default::default() };
        link_in_index(&mem, &mem.join(FOLDER).join("b.md"), &m).unwrap();
        let text = std::fs::read_to_string(mem.join("index.md")).unwrap();
        assert!(text.contains("## Reuniões\n- [[reunioes/b]] — B\n- [[reunioes/a]] — A\n\n## Pessoas\n"));
    }

    #[test]
    fn prefers_cerebro_folder() {
        let v = tmp("vault");
        std::fs::create_dir_all(v.join("aaa")).unwrap();
        std::fs::write(v.join("aaa").join("index.md"), "x").unwrap();
        std::fs::create_dir_all(v.join("cerebro")).unwrap();
        std::fs::write(v.join("cerebro").join("index.md"), "x").unwrap();
        assert_eq!(memory_in(&v), Some(v.join("cerebro")));
    }
}
