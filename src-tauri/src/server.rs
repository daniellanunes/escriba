//! API local (só 127.0.0.1) para outros programas — o Jarvis, scripts, um
//! atalho do Stream Deck… Toda chamada leva `Authorization: Bearer <token>`
//! (o token fica em Configurações → Integrações).
//!
//!   GET  /status                       estado da gravação
//!   POST /record/start  {title?}       começa a gravar
//!   POST /record/pause | /record/resume
//!   POST /record/stop   {title?, keepAudio?}   para (com título já processa)
//!   GET  /meetings                     lista (sem transcrição)
//!   GET  /meetings/<id>                reunião completa (JSON)
//!   GET  /meetings/<id>/markdown       a ata em Markdown

use std::io::Read;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::{meetings, recorder, settings};

static SERVER: Mutex<Option<Arc<Server>>> = Mutex::new(None);

pub fn restart() {
    if let Some(old) = SERVER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        old.unblock();
    }
    let s = settings::load();
    if !s.api_enabled {
        return;
    }
    match Server::http(("127.0.0.1", s.api_port)) {
        Ok(server) => {
            let server = Arc::new(server);
            *SERVER.lock().unwrap_or_else(|e| e.into_inner()) = Some(server.clone());
            std::thread::Builder::new()
                .name("escriba-api".into())
                .spawn(move || {
                    for req in server.incoming_requests() {
                        handle(req);
                    }
                })
                .ok();
            crate::log(format!("API local em http://127.0.0.1:{}", s.api_port));
        }
        Err(e) => crate::log(format!("API local: porta {} indisponível: {e}", s.api_port)),
    }
}

fn reply(req: Request, code: u16, body: Value) {
    let ct = Header::from_bytes("Content-Type", "application/json; charset=utf-8").expect("header");
    let _ = req.respond(Response::from_string(body.to_string()).with_status_code(code).with_header(ct));
}

fn handle(mut req: Request) {
    let token = settings::load().api_token;
    let auth = req.headers().iter().find(|h| h.field.equiv("Authorization")).map(|h| h.value.as_str().to_string()).unwrap_or_default();
    if token.is_empty() || auth.trim() != format!("Bearer {token}") {
        return reply(req, 401, json!({ "error": "token inválido" }));
    }
    let mut body = String::new();
    let _ = req.as_reader().take(1_000_000).read_to_string(&mut body);
    let input: Value = serde_json::from_str(&body).unwrap_or(json!({}));
    let path = req.url().split('?').next().unwrap_or("").trim_end_matches('/').to_string();
    let method = req.method().clone();
    let str_of = |k: &str| input.get(k).and_then(Value::as_str).map(str::to_string);

    let result: Result<Value, String> = match (method, path.as_str()) {
        (Method::Get, "/status" | "") => Ok(json!(recorder::state())),
        (Method::Post, "/record/start") => recorder::start(Some("api".into()), str_of("title"), false).map(|m| json!({ "id": m.id })),
        (Method::Post, "/record/pause") => recorder::set_paused(true).map(|_| json!({ "ok": true })),
        (Method::Post, "/record/resume") => recorder::set_paused(false).map(|_| json!({ "ok": true })),
        (Method::Post, "/record/stop") => recorder::stop().and_then(|m| {
            let title = str_of("title").or_else(|| (!m.title_hint.is_empty()).then(|| m.title_hint.clone()));
            match title {
                Some(t) => {
                    let keep = input.get("keepAudio").and_then(Value::as_bool).unwrap_or(m.keep_audio);
                    recorder::finalize(&m.id, &t, keep).map(|m| json!({ "id": m.id, "status": m.status }))
                }
                None => {
                    crate::show_pill();
                    Ok(json!({ "id": m.id, "status": "naming" }))
                }
            }
        }),
        (Method::Get, "/meetings") => Ok(json!(meetings::list().iter().map(meetings::summary_of).collect::<Vec<_>>())),
        (Method::Get, p) if p.starts_with("/meetings/") => {
            let rest = &p["/meetings/".len()..];
            let (id, md) = match rest.strip_suffix("/markdown") {
                Some(id) => (id, true),
                None => (rest, false),
            };
            match meetings::load(id) {
                Some(m) if md => {
                    let ct = Header::from_bytes("Content-Type", "text/markdown; charset=utf-8").expect("header");
                    let _ = req.respond(Response::from_string(meetings::markdown(&m)).with_header(ct));
                    return;
                }
                Some(m) => Ok(json!(m)),
                None => return reply(req, 404, json!({ "error": "reunião não encontrada" })),
            }
        }
        _ => return reply(req, 404, json!({ "error": "rota desconhecida" })),
    };
    match result {
        Ok(v) => reply(req, 200, v),
        Err(e) => reply(req, 409, json!({ "error": e })),
    }
}
