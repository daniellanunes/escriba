//! A IA que revisa a transcrição e escreve a ata: Gemini, Groq, OpenAI ou
//! Claude. Usa o escolhido nas configurações; se ele falhar, tenta os outros
//! que têm chave.

use std::time::Duration;

use serde_json::{json, Value};

use crate::settings::{self, Settings};

pub fn client(timeout_secs: u64) -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(timeout_secs)).build().unwrap_or_default()
}

/// O texto de erro de uma resposta HTTP, curto e legível.
pub async fn http_error(provider: &str, r: reqwest::Response) -> String {
    let status = r.status();
    let body = r.text().await.unwrap_or_default();
    let msg = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/detail/message"))
                .or_else(|| v.get("detail"))
                .or_else(|| v.get("message"))
                .map(|m| m.as_str().map(str::to_string).unwrap_or_else(|| m.to_string()))
        })
        .unwrap_or_else(|| body.chars().take(200).collect());
    let hint = match status.as_u16() {
        401 | 403 => " (chave inválida ou sem permissão)",
        429 => " (limite de uso atingido)",
        _ => "",
    };
    format!("{provider}: HTTP {}{hint} — {msg}", status.as_u16())
}

pub const PROVIDERS: [&str; 4] = ["gemini", "groq", "openai", "anthropic"];

pub fn provider_label(p: &str) -> &'static str {
    match p {
        "gemini" => "Gemini",
        "groq" => "Groq",
        "openai" => "OpenAI",
        "anthropic" => "Claude",
        "elevenlabs" => "ElevenLabs",
        p if crate::cli::is_cli(p) => crate::cli::label(p),
        _ => "IA",
    }
}

/// O escolhido primeiro, depois os outros com chave.
fn order(s: &Settings) -> Vec<String> {
    let mut out = vec![s.ai_provider.clone()];
    for p in PROVIDERS {
        if p != s.ai_provider && settings::secret(p).is_some() {
            out.push(p.to_string());
        }
    }
    // Contas logadas pela CLI também servem de reserva.
    for p in crate::cli::CLIS {
        if p != s.ai_provider && crate::cli::status(p).logged_in {
            out.push(p.to_string());
        }
    }
    out
}

/// Uma resposta de texto. `json` pede JSON puro ao modelo. Devolve (texto, "provedor · modelo").
pub async fn complete(system: &str, user: &str, json_out: bool) -> Result<(String, String), String> {
    let s = settings::load();
    let mut errors = Vec::new();
    for p in order(&s) {
        let model = s.ai_model(&p);
        match complete_with(&p, &model, system, user, json_out).await {
            Ok(t) if !t.trim().is_empty() => {
                let by = if crate::cli::is_cli(&p) { provider_label(&p).to_string() } else { format!("{} · {model}", provider_label(&p)) };
                return Ok((t, by));
            }
            Ok(_) => errors.push(format!("{}: resposta vazia", provider_label(&p))),
            Err(e) => {
                crate::log(format!("ia: {e}"));
                errors.push(e);
            }
        }
    }
    if errors.iter().all(|e| e.ends_with("sem chave de API")) {
        return Err(format!(
            "Falta configurar a IA da ata ({}). Em Configurações → IA da ata, entre com a sua conta (Claude, Gemini ou ChatGPT) ou cole uma chave de API, e clique em “Tentar de novo”.",
            provider_label(&s.ai_provider)
        ));
    }
    Err(errors.join(" | "))
}

pub async fn complete_with(provider: &str, model: &str, system: &str, user: &str, json_out: bool) -> Result<String, String> {
    if crate::cli::is_cli(provider) {
        let _ = json_out;
        return crate::cli::complete_model(provider, model, system, user).await;
    }
    let key = settings::secret(provider).ok_or_else(|| format!("{}: sem chave de API", provider_label(provider)))?;
    let c = client(300);
    match provider {
        "gemini" => {
            let mut cfg = json!({ "temperature": 0.1 });
            if json_out {
                cfg["responseMimeType"] = json!("application/json");
            }
            let body = json!({
                "system_instruction": { "parts": [{ "text": system }] },
                "contents": [{ "role": "user", "parts": [{ "text": user }] }],
                "generationConfig": cfg,
            });
            let r = c
                .post(format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"))
                .header("x-goog-api-key", key)
                .json(&body)
                .send()
                .await
                .map_err(|e| format!("Gemini: {e}"))?;
            if !r.status().is_success() {
                return Err(http_error("Gemini", r).await);
            }
            let v: Value = r.json().await.map_err(|e| format!("Gemini: {e}"))?;
            Ok(gemini_text(&v))
        }
        "groq" | "openai" => {
            let url = if provider == "groq" { "https://api.groq.com/openai/v1/chat/completions" } else { "https://api.openai.com/v1/chat/completions" };
            let mut body = json!({
                "model": model,
                "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user }],
            });
            if provider == "groq" {
                body["temperature"] = json!(0.1);
            }
            if json_out {
                body["response_format"] = json!({ "type": "json_object" });
            }
            let r = c.post(url).bearer_auth(key).json(&body).send().await.map_err(|e| format!("{}: {e}", provider_label(provider)))?;
            if !r.status().is_success() {
                return Err(http_error(provider_label(provider), r).await);
            }
            let v: Value = r.json().await.map_err(|e| e.to_string())?;
            Ok(v.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or("").to_string())
        }
        "anthropic" => {
            let body = json!({
                "model": model,
                "max_tokens": 16000,
                "system": system,
                "messages": [{ "role": "user", "content": user }],
            });
            let r = c
                .post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&body)
                .send()
                .await
                .map_err(|e| format!("Claude: {e}"))?;
            if !r.status().is_success() {
                return Err(http_error("Claude", r).await);
            }
            let v: Value = r.json().await.map_err(|e| e.to_string())?;
            Ok(v.get("content")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|b| b.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join(""))
                .unwrap_or_default())
        }
        _ => Err("Provedor de IA desconhecido.".into()),
    }
}

pub fn gemini_text(v: &Value) -> String {
    v.pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .map(|parts| parts.iter().filter(|p| !p.get("thought").and_then(Value::as_bool).unwrap_or(false)).filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join(""))
        .unwrap_or_default()
}

/// O primeiro objeto/array JSON de uma resposta (pode vir entre ``` ou com texto em volta).
pub fn extract_json(raw: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str::<Value>(raw.trim()) {
        return Some(v);
    }
    let (open, close) = match (raw.find('{'), raw.find('[')) {
        (Some(a), Some(b)) if b < a => ('[', ']'),
        (None, Some(_)) => ('[', ']'),
        _ => ('{', '}'),
    };
    let start = raw.find(open)?;
    let end = raw.rfind(close)?;
    serde_json::from_str(raw.get(start..=end)?).ok()
}

/// Testa uma chave com uma chamada mínima.
pub async fn test_key(provider: &str) -> Result<String, String> {
    let s = settings::load();
    match provider {
        "elevenlabs" => {
            let key = settings::secret("elevenlabs").ok_or("Sem chave.")?;
            let r = client(20).get("https://api.elevenlabs.io/v1/user").header("xi-api-key", key).send().await.map_err(|e| e.to_string())?;
            if r.status().is_success() {
                Ok("Chave da ElevenLabs funcionando.".into())
            } else if r.status().as_u16() == 401 {
                // Chaves com permissão só de speech-to-text não leem /user: testa o STT.
                Err(http_error("ElevenLabs", r).await)
            } else {
                Err(http_error("ElevenLabs", r).await)
            }
        }
        p if crate::cli::is_cli(p) => {
            let out = crate::cli::complete(p, "Responda só com a palavra: ok", "ok?").await?;
            Ok(format!("{} respondeu: {}", provider_label(p), out.trim().chars().take(40).collect::<String>()))
        }
        p => {
            let model = s.ai_model(p);
            let out = complete_with(p, &model, "Responda só com a palavra: ok", "ok?", false).await?;
            Ok(format!("{} respondeu ({model}): {}", provider_label(p), out.trim().chars().take(40).collect::<String>()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_inside_text() {
        assert_eq!(extract_json("```json\n{\"a\":1}\n```").unwrap()["a"], 1);
        assert_eq!(extract_json("aqui: [{\"a\":2}] fim").unwrap()[0]["a"], 2);
        assert!(extract_json("nada").is_none());
    }
}
