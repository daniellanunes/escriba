//! Checa se há uma versão nova publicada no GitHub (daniellanunes/escriba).
//! Só lê a API pública de releases; não envia nenhum dado do usuário.

use serde::Serialize;

const REPO: &str = "daniellanunes/escriba";

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// Versão instalada (do Cargo.toml).
    pub current: String,
    /// Tag da última release (ex.: "v1.2.0"); vazio se não houver.
    pub latest: String,
    /// true quando `latest` é maior que `current`.
    pub has_update: bool,
    /// Página para baixar/ver a release.
    pub url: String,
    /// Notas da release (cortadas), ou um aviso curto.
    pub notes: String,
}

/// Extrai os números de uma versão: "v1.2.0-beta" => [1, 2, 0].
fn parts(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .take_while(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// true se `latest` for maior que `current` (comparação numérica por campo).
fn newer(latest: &str, current: &str) -> bool {
    let (a, b) = (parts(latest), parts(current));
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

pub async fn check() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let releases_page = format!("https://github.com/{REPO}/releases");
    let api = format!("https://api.github.com/repos/{REPO}/releases/latest");

    let resp = reqwest::Client::new()
        .get(&api)
        .header("User-Agent", "escriba-updater")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Não deu para checar agora (sem conexão?): {e}"))?;

    // Sem nenhuma release publicada ainda.
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateInfo {
            current,
            latest: String::new(),
            has_update: false,
            url: releases_page,
            notes: "Ainda não há versões publicadas no GitHub.".into(),
        });
    }
    if !resp.status().is_success() {
        return Err(format!("O GitHub respondeu {}.", resp.status()));
    }

    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let latest = v["tag_name"].as_str().unwrap_or("").trim().to_string();
    let page = v["html_url"].as_str().unwrap_or("").trim().to_string();
    let notes: String = v["body"].as_str().unwrap_or("").chars().take(600).collect();
    let has_update = newer(&latest, &current);

    Ok(UpdateInfo {
        current,
        has_update,
        url: if page.is_empty() { releases_page } else { page },
        latest,
        notes,
    })
}
