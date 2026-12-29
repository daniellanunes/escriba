import "./styles/main.css";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  api,
  clock,
  duration,
  esc,
  IS_MAC,
  on,
  OS,
  platform,
  STATUS_LABEL,
  type Meeting,
  type Minutes,
  type RecState,
  type CliStatus,
  type Settings,
  type UpdateInfo,
  type MemoryStatus,
  type LiveState,
  type Card,
} from "./api";

// ── Estado ───────────────────────────────────────────────────────────────────

type Route = "meetings" | "answers" | "settings";

const S = {
  route: "meetings" as Route,
  meetings: [] as Meeting[],
  current: null as Meeting | null,
  selected: "" as string,
  tab: "ata" as "ata" | "transcricao",
  query: "",
  rec: null as RecState | null,
  live: null as LiveState | null,
  settings: null as Settings | null,
  keys: {} as Record<string, boolean>,
  clis: [] as CliStatus[],
  update: null as UpdateInfo | null,
  memory: null as MemoryStatus | null,
  checkingUpdate: false,
  installingUpdate: false,
  diagRunning: false,
  editing: false,
  showOriginal: false,
  audioSrc: "",
};

const app = document.getElementById("app")!;
document.documentElement.classList.toggle("mac-os", IS_MAC);
const win = getCurrentWindow();

const I = {
  rec: `<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="5" fill="currentColor"/></svg>`,
  stop: `<svg viewBox="0 0 16 16"><rect x="3.5" y="3.5" width="9" height="9" rx="2" fill="currentColor"/></svg>`,
  list: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M4 5.5h12M4 10h12M4 14.5h8"/></svg>`,
  chat: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M4.5 3.5h11a1.5 1.5 0 0 1 1.5 1.5v7a1.5 1.5 0 0 1-1.5 1.5H9L5.5 16.5v-3h-1A1.5 1.5 0 0 1 3 12V5a1.5 1.5 0 0 1 1.5-1.5z"/><path d="M6.5 7h7M6.5 10h4.5" stroke-linecap="round"/></svg>`,
  gear: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="10" cy="10" r="2.6"/><path d="M10 2.5v2M10 15.5v2M2.5 10h2M15.5 10h2M4.7 4.7l1.4 1.4M13.9 13.9l1.4 1.4M4.7 15.3l1.4-1.4M13.9 6.1l1.4-1.4" stroke-linecap="round"/></svg>`,
  search: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="9" cy="9" r="5.5"/><path d="m13.5 13.5 3.5 3.5" stroke-linecap="round"/></svg>`,
  copy: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6"><rect x="7" y="7" width="10" height="10" rx="2"/><path d="M13 7V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h2"/></svg>`,
  file: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M11.5 2.5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V7z"/><path d="M11.5 2.5V7H16"/></svg>`,
  redo: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M15.5 8A6 6 0 1 0 16 12"/><path d="M16 3.5V8h-4.5"/></svg>`,
  edit: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6"><path d="m12.5 4.5 3 3L7 16H4v-3z"/></svg>`,
  trash: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M4 6h12M8 6V4h4v2M6 6l1 10h6l1-10"/></svg>`,
  x: `<svg viewBox="0 0 16 16" width="12" height="12"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>`,
  min: `<svg viewBox="0 0 12 12"><path d="M1 6h10" stroke="currentColor" stroke-width="1.2"/></svg>`,
  max: `<svg viewBox="0 0 12 12" fill="none"><rect x="1.5" y="1.5" width="9" height="9" stroke="currentColor" stroke-width="1.2"/></svg>`,
  close: `<svg viewBox="0 0 12 12"><path d="M1.5 1.5l9 9M10.5 1.5l-9 9" stroke="currentColor" stroke-width="1.2"/></svg>`,
};

const SPEAKER_COLORS = ["#e5482d", "#3b5bdb", "#2f8a5b", "#b4691f", "#8e44ad", "#0f8b8d", "#c2185b", "#5d6d7e"];

// ── Utilidades ───────────────────────────────────────────────────────────────

function toast(text: string) {
  let el = document.querySelector<HTMLElement>(".saved");
  if (!el) {
    el = document.createElement("div");
    el.className = "saved";
    document.body.appendChild(el);
  }
  el.textContent = text;
  el.classList.add("show");
  clearTimeout(Number(el.dataset.t));
  el.dataset.t = String(setTimeout(() => el!.classList.remove("show"), 2200));
}

function modal(opts: { title: string; text?: string; input?: string; ok?: string; danger?: boolean }): Promise<string | null> {
  return new Promise((resolve) => {
    const bg = document.createElement("div");
    bg.className = "modal-bg";
    bg.innerHTML = `<form class="modal"><h4>${esc(opts.title)}</h4>${opts.text ? `<p>${esc(opts.text)}</p>` : ""}
      ${opts.input !== undefined ? `<input class="inp" name="v" value="${esc(opts.input)}" />` : ""}
      <div class="row"><button type="button" class="b" data-c>Cancelar</button>
      <button class="b ${opts.danger ? "wax" : "primary"}">${esc(opts.ok ?? "OK")}</button></div></form>`;
    document.body.appendChild(bg);
    const form = bg.querySelector("form")!;
    const input = form.querySelector<HTMLInputElement>("input");
    setTimeout(() => (input ? (input.focus(), input.select()) : form.querySelector<HTMLButtonElement>("button:last-child")!.focus()), 30);
    const done = (v: string | null) => {
      bg.remove();
      resolve(v);
    };
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      done(input ? input.value : "ok");
    });
    form.querySelector("[data-c]")!.addEventListener("click", () => done(null));
    bg.addEventListener("mousedown", (e) => e.target === bg && done(null));
    bg.addEventListener("keydown", (e) => e.key === "Escape" && done(null));
  });
}

function dayLabel(ts: number): string {
  const d = new Date(ts * 1000);
  const today = new Date();
  const y = new Date();
  y.setDate(today.getDate() - 1);
  const same = (a: Date, b: Date) => a.toDateString() === b.toDateString();
  if (same(d, today)) return "Hoje";
  if (same(d, y)) return "Ontem";
  return d.toLocaleDateString("pt-BR", { weekday: "long", day: "numeric", month: "long", year: d.getFullYear() === today.getFullYear() ? undefined : "numeric" });
}

function hour(ts: number) {
  return new Date(ts * 1000).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
}

function badge(m: Meeting): string {
  if (m.status === "done") return "";
  if (m.status === "error") return `<span class="badge err">Erro</span>`;
  if (m.status === "recording") return `<span class="badge rec">Gravando</span>`;
  if (m.status === "naming") return `<span class="badge">Dar nome</span>`;
  return `<span class="badge"><span class="mini"></span>${STATUS_LABEL[m.status] ?? ""}</span>`;
}

function initials(name: string) {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join("");
}

function speakerColor(m: Meeting, id: string) {
  const i = m.speakers.findIndex((s) => s.id === id);
  const s = m.speakers[i];
  if (s?.isMe) return "#12162b";
  return SPEAKER_COLORS[(i < 0 ? 0 : i) % SPEAKER_COLORS.length];
}

function speakerName(m: Meeting, id: string) {
  return m.speakers.find((s) => s.id === id)?.name ?? id;
}

// ── Lateral ──────────────────────────────────────────────────────────────────

/// Gravar para gerar ata: fica dentro de Reuniões.
function recBox(): string {
  const r = S.rec;
  const st = S.settings;
  let box = "";
  if (r && (r.status === "recording" || r.status === "paused")) {
    box = `<div class="status"><span class="live rec"></span><b>${r.status === "paused" ? "Pausado" : "Gravando"}</b> · <span id="side-time">${clock(r.elapsedSecs)}</span></div>
      <button class="bigbtn" data-act="stop">${I.stop} Parar e nomear</button>`;
  } else if (r?.status === "naming") {
    box = `<div class="status"><span class="live" style="--c:#e0a43a"></span><b>Falta o título</b></div>
      <button class="bigbtn ghost" data-act="pill">Dar nome</button>`;
  } else if (r?.status === "detected") {
    box = `<div class="status"><span class="live" style="--c:${platform(r.platform).color}"></span><b>${esc(r.label)}</b> detectado</div>
      <button class="bigbtn" data-act="start">${I.rec} Gravar reunião</button>`;
  } else {
    const mode = st?.detectMode;
    box = `<div class="status"><span class="live" style="--c:${mode === "off" ? "#7a7f96" : "#3fb47a"}"></span>${
      mode === "off" ? "Detecção desligada" : mode === "auto" ? "<b>Gravo sozinho</b> quando a reunião começar" : "<b>De olho</b> nas reuniões"
    }</div><button class="bigbtn" data-act="start">${I.rec} Gravar agora</button>`;
  }
  return `<div class="recbox">${box}</div>`;
}

function sidebar(): string {
  const pending = S.meetings.filter((m) => m.status !== "done").length;
  const rec = S.rec?.status === "recording" || S.rec?.status === "paused";
  return `<aside class="side">
    <div class="brand" data-tauri-drag-region><img src="/logo.png" alt="" /><span>Escriba</span></div>
    <nav class="nav">
      <button data-route="meetings" class="${S.route === "meetings" ? "on" : ""}">${I.list} Reuniões ${rec ? `<span class="live rec" title="Gravando"></span>` : pending ? `<span class="count">${pending}</span>` : ""}</button>
      <button data-route="answers" class="${S.route === "answers" ? "on" : ""}">${I.chat} Respostas ${S.live?.running ? `<span class="live" title="Escutando"></span>` : ""}</button>
      <button data-route="settings" class="${S.route === "settings" ? "on" : ""}">${I.gear} Configurações</button>
    </nav>
  </aside>`;
}

// ── Reuniões ─────────────────────────────────────────────────────────────────

function listView(): string {
  const q = S.query.trim().toLowerCase();
  const items = S.meetings.filter((m) => !q || (m.title || m.titleHint).toLowerCase().includes(q));
  let html = "";
  let lastDay = "";
  for (const m of items) {
    const day = dayLabel(m.started);
    if (day !== lastDay) {
      html += `<div class="day">${esc(day)}</div>`;
      lastDay = day;
    }
    const p = platform(m.platform);
    html += `<button class="item ${m.id === S.selected ? "on" : ""}" data-open="${m.id}">
      <span class="hour">${hour(m.started)}</span>
      <span class="t ${m.title ? "" : "untitled"}">${esc(m.title || (m.status === "recording" ? "Gravando…" : "Sem título"))}</span>
      <span class="meta"><span class="pdot" style="--c:${p.color}"></span>${esc(p.label)} · ${duration(m.durationSecs)} ${badge(m)}</span>
    </button>`;
  }
  if (!items.length) html = `<div class="empty">${q ? "Nada encontrado." : "Suas atas vão aparecer aqui."}</div>`;
  return `<section class="list">
    <header><h2>Reuniões</h2>
      ${recBox()}
      <div class="search">${I.search}<input id="q" placeholder="Buscar por título" value="${esc(S.query)}" /></div>
    </header>
    <div class="scroll">${html}</div>
  </section>`;
}

function missingKeys(): string {
  const st = S.settings;
  if (!st) return "";
  const need: string[] = [];
  if (!S.keys[st.sttProvider]) need.push(`transcrição (${providerLabel(st.sttProvider)})`);
  const aiOk = S.keys[st.aiProvider] || Object.entries(S.keys).some(([k, v]) => v && k !== "elevenlabs") || S.clis.some((c) => c.loggedIn);
  if (!aiOk) need.push(`ata (${providerLabel(st.aiProvider)})`);
  if (!need.length) return "";
  return `<div class="alert info"><span>Falta configurar a chave de API da ${need.join(" e da ")}.</span><button class="b sm" data-route="settings">Configurar</button></div>`;
}

function memoryNote(): string {
  const m = S.memory;
  if (!m) return "Cada ata pronta vira uma nota na memória do Obsidian, com link no index.md.";
  if (m.memory) return `Cada ata pronta vai para <span class="mono">${esc(m.memory)}\\reunioes</span> e ganha um link no index.md.`;
  if (m.installed) return "Achei o Obsidian, mas nenhum cofre com uma pasta de memória (com index.md).";
  return "Obsidian não encontrado neste PC.";
}

function updateNote(): string {
  const u = S.update;
  if (!u) return "Veja se há uma versão nova no GitHub.";
  if (u.hasUpdate) return `Nova versão ${esc(u.latest)} disponível. Você tem a ${esc(u.current)}.`;
  if (u.latest) return `Você está na versão mais recente (${esc(u.current)}).`;
  return `Você tem a versão ${esc(u.current)}. ${esc(u.notes)}`;
}

function updateAlert(): string {
  const u = S.update;
  if (!u?.hasUpdate) return "";
  return `<div class="alert info"><span>Nova versão disponível: <b>${esc(u.latest)}</b> (você tem a ${esc(u.current)}).</span>
    ${updateButton()}</div>`;
}

function updateButton(): string {
  const u = S.update;
  if (!u?.hasUpdate) return "";
  if (!u.asset) return `<button class="b sm" data-url="${esc(u.url)}">Abrir a página da ${esc(u.latest)}</button>`;
  return `<button class="b sm" data-act="install-update" ${S.installingUpdate ? "disabled" : ""}>${S.installingUpdate ? "Baixando…" : `Baixar e instalar ${esc(u.latest)}`}</button>`;
}

function heroView(): string {
  return `<div class="hero"><div class="in">
    <img class="art" src="/logo.png" alt="" />
    <h3>Nenhuma reunião escolhida</h3>
    <p>Quando uma reunião começar no Meet, Teams, Zoom ou WhatsApp, eu aviso. Você também pode gravar agora mesmo ou usar o atalho <b>${esc(S.settings?.shortcut ?? "")}</b>.</p>
    ${missingKeys()}
  </div></div>`;
}

function stepsView(m: Meeting): string {
  const order = ["transcribing", "reviewing", "writing"];
  const labels = ["Transcrevendo", "Revisando termos", "Escrevendo a ata"];
  const now = order.indexOf(m.status);
  return `<div class="progress"><div class="steps">${labels
    .map((l, i) => `<div class="step ${i < now ? "done" : i === now ? "now" : ""}"><div class="bar"></div>${l}</div>`)
    .join("")}</div><p>${esc(m.progress || "Trabalhando…")}</p></div>`;
}

function minutesView(m: Meeting): string {
  const a = m.minutes;
  if (!a) return `<div class="empty">A ata ainda não foi escrita.</div>`;
  const ed = S.editing;
  const ce = (path: string, text: string, tag = "span", cls = "") =>
    `<${tag} class="${cls}" data-path="${path}" ${ed ? 'contenteditable="true"' : ""}>${esc(text)}</${tag}>`;
  const rm = (path: string) => `<button class="x-item" data-rm="${path}" title="Remover">${I.x}</button>`;
  const sec = (title: string, n: number, body: string, key: string) =>
    n || ed ? `<div class="sec"><h3>${title} ${n ? `<span class="c">${n}</span>` : ""} ${ed && key ? `<button class="b sm" data-add="${key}" style="margin-left:auto">+ Adicionar</button>` : ""}</h3>${body}</div>` : "";
  return `<div class="sheet ${ed ? "editing" : ""}">
    <div class="sec"><h3>Resumo</h3>${ce("summary", a.summary || "", "p", "summary")}</div>
    ${sec("Pontos discutidos", a.topics.length, `<ul>${a.topics.map((t, i) => `<li class="topic"><span class="bullet"></span><div style="flex:1">${ce(`topics.${i}.title`, t.title, "b")} — ${ce(`topics.${i}.details`, t.details)}</div>${rm(`topics.${i}`)}</li>`).join("")}</ul>`, "topics")}
    ${sec("Decisões", a.decisions.length, `<ul>${a.decisions.map((d, i) => `<li><span class="bullet" style="background:var(--ok)"></span><div style="flex:1">${ce(`decisions.${i}`, d)}</div>${rm(`decisions.${i}`)}</li>`).join("")}</ul>`, "decisions")}
    ${sec("Tarefas", a.tasks.length, `<ul>${a.tasks
      .map(
        (t, i) => `<li class="task ${t.done ? "done" : ""}"><input type="checkbox" data-task="${i}" ${t.done ? "checked" : ""} />
        <div class="body">${ce(`tasks.${i}.text`, t.text, "div", "tt")}
          <div class="tags">${t.owner || ed ? `<span class="tag">👤 ${ce(`tasks.${i}.owner`, t.owner)}</span>` : ""}${t.due || ed ? `<span class="tag due">📅 ${ce(`tasks.${i}.due`, t.due ? (ed ? t.due : new Date(t.due + "T12:00").toLocaleDateString("pt-BR")) : "")}</span>` : ""}</div>
          ${t.quote && !ed ? `<div class="quote">“${esc(t.quote)}”</div>` : ""}</div>${rm(`tasks.${i}`)}</li>`,
      )
      .join("")}</ul>`, "tasks")}
    ${sec("Em aberto", a.openPoints.length, `<ul>${a.openPoints.map((d, i) => `<li><span class="bullet" style="background:var(--warn)"></span><div style="flex:1">${ce(`openPoints.${i}`, d)}</div>${rm(`openPoints.${i}`)}</li>`).join("")}</ul>`, "openPoints")}
    <div class="byline"><span>Ata: ${esc(a.by)}</span><span>·</span><span>Transcrição: ${esc(m.stt)}</span>${m.fixed ? `<span>·</span><span>${m.fixed} trechos revisados</span>` : ""}</div>
  </div>`;
}

function transcriptView(m: Meeting): string {
  const raw = m.segmentsRaw;
  const spk = m.speakers
    .map((s) => `<button class="spk" data-spk="${s.id}" title="Renomear"><span class="avatar" style="--c:${speakerColor(m, s.id)}">${esc(initials(s.name))}</span>${esc(s.name)}</button>
      ${s.guess ? `<span class="guess">É ${esc(s.guess)}? <button data-guess="${s.id}">Sim</button></span>` : ""}`)
    .join("");
  const segs = m.segments
    .map((s, i) => {
      const before = raw[i]?.text;
      const changed = S.showOriginal && before && before !== s.text;
      return `<div class="seg" data-seg="${i}" data-start="${s.start}">
        <button class="ts ${m.hasAudio ? "can" : ""}" data-seek="${s.start}">${clock(s.start)}</button>
        <div class="who" style="--c:${speakerColor(m, s.speaker)}">${esc(speakerName(m, s.speaker))}</div>
        <div class="txt" data-edit-seg="${i}" title="Clique duas vezes para corrigir">${esc(s.text)}</div>
        ${changed ? `<div class="orig">${esc(before!)}</div>` : ""}
      </div>`;
    })
    .join("");
  return `<div class="speakers">${spk}</div>
    ${raw.length ? `<div class="fixnote">A IA corrigiu ${m.fixed} ${m.fixed === 1 ? "trecho" : "trechos"} (nomes e termos). <label><input type="checkbox" id="orig" ${S.showOriginal ? "checked" : ""}/> mostrar o original</label></div>` : ""}
    <div>${segs || `<div class="empty">Sem transcrição.</div>`}</div>`;
}

function detailView(): string {
  const m = S.current;
  if (!m) return heroView();
  const p = platform(m.platform);
  const d = new Date(m.started * 1000);
  const kicker = `<div class="kicker"><span class="pdot" style="--c:${p.color}"></span>${esc(p.label)}<span class="sep">·</span>
    ${d.toLocaleDateString("pt-BR", { weekday: "long", day: "numeric", month: "long" })}, ${hour(m.started)}<span class="sep">·</span>${duration(m.durationSecs)}
    ${m.speakers.length ? `<span class="sep">·</span>${m.speakers.length} ${m.speakers.length === 1 ? "pessoa" : "pessoas"}` : ""}</div>`;

  let body = "";
  if (m.status === "recording") {
    body = `<div class="progress"><p>Gravando agora. Quando parar, você dá o título e a ata é escrita.</p></div>`;
  } else if (m.status === "naming") {
    body = `<div class="progress"><p>Essa gravação (${duration(m.durationSecs)}) está esperando um título para ser transcrita.</p>
      <div class="actions" style="margin:0"><button class="b wax" data-act="name">Dar nome e gerar a ata</button><button class="b danger" data-act="discard">Descartar</button></div></div>`;
  } else if (["transcribing", "reviewing", "writing"].includes(m.status)) {
    body = stepsView(m) + (m.segments.length ? `<div style="margin-top:28px">${transcriptView(m)}</div>` : "");
  } else {
    const err = m.status === "error" ? `<div class="alert" style="margin-bottom:20px"><span>${esc(m.error)}</span><button class="b sm" data-act="retry">Tentar de novo</button></div>` : "";
    const tabs = `<div class="tabs"><button data-tab="ata" class="${S.tab === "ata" ? "on" : ""}">Ata</button>
      <button data-tab="transcricao" class="${S.tab === "transcricao" ? "on" : ""}">Transcrição<span class="n">${m.segments.length}</span></button></div>`;
    body = err + (m.segments.length || m.minutes ? tabs + (S.tab === "ata" ? minutesView(m) : transcriptView(m)) : "");
  }

  const done = m.status === "done" || (m.status === "error" && m.segments.length > 0);
  const actions = done
    ? `<div class="actions">
        ${S.editing ? `<button class="b primary" data-act="save-edit">Salvar alterações</button><button class="b" data-act="cancel-edit">Cancelar</button>` : `
        <button class="b primary" data-act="copy">${I.copy} Copiar ata</button>
        <button class="b" data-act="export">${I.file} Salvar .md</button>
        ${m.minutes && S.tab === "ata" ? `<button class="b" data-act="edit">${I.edit} Editar</button>` : ""}
        <button class="b" data-act="regen" title="Escreve a ata de novo a partir da transcrição (use depois de corrigir nomes)">${I.redo} Refazer ata</button>
        ${m.hasAudio ? `<button class="b" data-act="retranscribe" title="Transcreve o áudio guardado de novo, com o motor escolhido agora">Transcrever de novo</button>` : ""}
        <button class="b danger" data-act="delete" style="margin-left:auto">${I.trash}</button>`}
      </div>`
    : "";

  const player = m.hasAudio && S.audioSrc ? `<div class="player"><audio id="audio" controls preload="metadata" src="${S.audioSrc}"></audio><button class="b sm" data-act="del-audio" title="Apagar o áudio e manter a ata">Apagar áudio</button></div>` : "";
  return `<div class="doc" id="doc"><div class="doc-in">${kicker}
    <h1 class="title" id="title" contenteditable="${m.title ? "plaintext-only" : "false"}" spellcheck="false">${esc(m.title || "Sem título")}</h1>
    ${actions}${body}${player}</div></div>`;
}

// ── Configurações ────────────────────────────────────────────────────────────

const STT: Record<string, { name: string; desc: string; models: string; url: string }> = {
  elevenlabs: { name: "ElevenLabs Scribe", desc: "O mais preciso em português. Separa cada pessoa e usa o seu glossário.", models: "scribe_v2", url: "https://elevenlabs.io/app/settings/api-keys" },
  gemini: { name: "Gemini", desc: "Bom e barato. Separa as pessoas e segue o glossário. Horários aproximados.", models: "gemini-flash-latest", url: "https://aistudio.google.com/apikey" },
  openai: { name: "OpenAI", desc: "gpt-4o-transcribe-diarize: preciso e separa as pessoas (a cada bloco de 10 min).", models: "gpt-4o-transcribe-diarize", url: "https://platform.openai.com/api-keys" },
  groq: { name: "Groq Whisper", desc: "Grátis e rápido. Separa só “você” (microfone) e “outros” (som do PC).", models: "whisper-large-v3", url: "https://console.groq.com/keys" },
};

const AI: Record<string, { name: string; desc: string }> = {
  gemini: { name: "Gemini", desc: "Rápido, barato e ótimo em português." },
  anthropic: { name: "Claude", desc: "O melhor texto de ata e o mais fiel ao que foi dito." },
  openai: { name: "OpenAI", desc: "GPT, equilibrado." },
  groq: { name: "Groq", desc: "Grátis (com limites), modelos abertos." },
};

const KEYS: Record<string, { name: string; url: string }> = {
  elevenlabs: { name: "ElevenLabs", url: "https://elevenlabs.io/app/settings/api-keys" },
  gemini: { name: "Gemini", url: "https://aistudio.google.com/apikey" },
  openai: { name: "OpenAI", url: "https://platform.openai.com/api-keys" },
  groq: { name: "Groq", url: "https://console.groq.com/keys" },
  anthropic: { name: "Claude", url: "https://console.anthropic.com/settings/keys" },
};

const CLI_INFO: Record<string, { name: string; desc: string }> = {
  "claude-cli": { name: "Claude", desc: "Usa o seu plano Claude (Pro/Max) pelo Claude Code." },
  "gemini-cli": { name: "Gemini", desc: "Usa a sua conta Google pelo Antigravity (Gemini 4 Neon)." },
  "codex-cli": { name: "ChatGPT", desc: "Usa o seu plano ChatGPT (Plus/Pro) pelo Codex." },
};

function providerLabel(p: string) {
  return KEYS[p]?.name ?? CLI_INFO[p]?.name ?? p;
}

let devices: string[] = [];

function segCtl(key: string, value: string, opts: [string, string][]) {
  return `<div class="seg-ctl">${opts.map(([v, l]) => `<button data-set="${key}" data-val="${v}" class="${v === value ? "on" : ""}">${l}</button>`).join("")}</div>`;
}

const sw = (key: string, on: boolean) => `<label class="switch"><input type="checkbox" data-sw="${key}" ${on ? "checked" : ""}/><span></span></label>`;

// ── Respostas ao vivo ────────────────────────────────────────────────────────

function cardsHtml(): string {
  const cards = [...(S.live?.cards ?? [])].reverse();
  if (!cards.length) return `<p class="hint">As perguntas feitas a você e as respostas aparecem aqui durante a reunião. Nada é gravado.</p>`;
  return cards
    .map((c) => `<article class="qa"><small>${esc(c.question)}</small><b>${esc(c.answer)}</b>${c.topics.length ? `<ul>${c.topics.map((t) => `<li>${esc(t)}</li>`).join("")}</ul>` : ""}${c.done ? `<span class="by">${esc(c.by)} · ${(c.ms / 1000).toFixed(1).replace(".", ",")} s</span>` : ""}</article>`)
    .join("");
}

/// O que falta para as respostas funcionarem.
function liveMissing(s: Settings): string {
  const need: string[] = [];
  if (!["gemini", "groq", "openai"].some((k) => S.keys[k])) need.push("uma chave do Gemini, Groq ou OpenAI para transcrever");
  const cli = S.clis.find((c) => c.id === s.liveAi);
  if (cli ? !cli.loggedIn : !S.keys[s.liveAi]) need.push(`a IA das respostas (${providerLabel(s.liveAi)})`);
  return need.length ? `<div class="alert info"><span>Falta configurar ${need.join(" e ")}.</span><button class="b sm" data-route="settings">Configurar</button></div>` : "";
}

function answersView(): string {
  const s = S.settings;
  if (!s) return "";
  const on = S.live?.running;
  return `<div class="page"><div class="page-in">
    <h2>Respostas</h2><p class="lead">Na reunião, quando perguntarem algo a você, a janelinha mostra o que responder.</p>
    ${liveMissing(s)}
    <div class="card"><h3>${on ? `Escutando${S.live!.platform === "manual" ? "" : ` · ${esc(S.live!.label)}`}` : "Na reunião"}</h3>
      <p class="hint">Escuta só o que os outros falam. Arraste a janelinha para perto da webcam, em qualquer monitor: ela lembra o lugar${IS_MAC ? "" : " e não aparece quando você compartilha a tela"}.</p>
      <div class="inline">${on ? `<button class="b" data-act="live-stop">Parar</button>` : `<button class="b primary" data-act="live-start">Começar agora</button>`}
        <button class="b" data-act="live-show">Mostrar janelinha</button></div>
      <div id="live-error" class="msg err">${esc(S.live?.error ?? "")}</div>
      <div class="field"><label>Abrir sozinha<small>Quando o Escriba perceber que você entrou numa reunião.</small></label>${sw("liveEnabled", s.liveEnabled)}</div>
      <div class="field"><label>Tipo de conversa<small>${s.liveMode === "interview" ? "As perguntas são para você, mesmo sem dizerem seu nome." : "Só responde quando a pergunta é claramente para você."}</small></label><div>${segCtl("liveMode", s.liveMode, [["interview", "Entrevista"], ["group", "Reunião em grupo"]])}</div></div>
    </div>
    <div class="card"><h3>Sobre você</h3><p class="hint">É daqui que saem os fatos das respostas. O que não estiver aqui, a IA não pode inventar.</p>
      <div class="field"><label>Como chamam você<small>Separe por vírgula.</small></label><input class="inp" data-text="liveNames" value="${esc(s.liveNames)}" placeholder="Ana, Aninha" style="max-width:320px" /></div>
      <div class="field"><label>Seu perfil<small>Currículo, projetos, resultados, objetivos e a vaga. Quanto mais fatos, mais precisa a resposta.</small></label>
        <textarea class="inp" data-text="liveProfile" style="min-height:190px" placeholder="Cole aqui o seu currículo e conte seus projetos com suas palavras.">${esc(s.liveProfile)}</textarea></div>
    </div>
    <div class="card"><h3>Perguntas desta reunião</h3><div id="cards">${cardsHtml()}</div></div>
  </div></div>`;
}

function settingsView(): string {
  const s = S.settings;
  if (!s) return "";
  const appChips = Object.entries(s.detectApps)
    .map(([k, v]) => `<button class="toggle-chip ${v ? "on" : ""}" data-app="${k}" style="--c:${platform(k).color}"><span class="pdot" style="--c:${platform(k).color}"></span>${platform(k).label}</button>`)
    .join("");
  const sttCards = Object.entries(STT)
    .map(([k, v]) => `<button class="prov ${s.sttProvider === k ? "on" : ""}" data-set="sttProvider" data-val="${k}"><b><span class="keydot ${S.keys[k] ? "" : "no"}"></span>${v.name}${k === "elevenlabs" ? `<span class="pill-tag">Mais preciso</span>` : ""}</b><small>${v.desc}</small></button>`)
    .join("");
  const cliCards = S.clis
    .map((c) => {
      const info = CLI_INFO[c.id] ?? { name: c.name, desc: "" };
      const state = c.loggedIn ? `Conectado${c.account ? " · " + esc(c.account) : ""}` : c.installed ? "Instalado, falta entrar" : "Não instalado";
      const btn = c.loggedIn ? "" : `<span class="b sm" role="button" data-cli-login="${c.id}" style="margin-top:6px;width:fit-content">${c.installed ? "Entrar" : "Instalar e entrar"}</span>`;
      return `<button class="prov ${s.aiProvider === c.id ? "on" : ""}" data-set="aiProvider" data-val="${c.id}"><b><span class="keydot ${c.loggedIn ? "" : "no"}"></span>${info.name}<span class="pill-tag" style="${c.loggedIn ? "" : "color:var(--text-3);background:var(--paper-2)"}">Conta</span></b><small>${info.desc}</small><small style="font-weight:650;color:${c.loggedIn ? "var(--ok)" : "var(--text-3)"}">${state}</small>${btn}</button>`;
    })
    .join("");
  const aiCards = Object.entries(AI)
    .map(([k, v]) => `<button class="prov ${s.aiProvider === k ? "on" : ""}" data-set="aiProvider" data-val="${k}"><b><span class="keydot ${S.keys[k] ? "" : "no"}"></span>${v.name}</b><small>${v.desc}</small></button>`)
    .join("");
  const keyRows = Object.entries(KEYS)
    .map(([k, v]) => `<div class="keyrow"><b><span class="keydot ${S.keys[k] ? "" : "no"}"></span>${v.name}</b>
      <input class="inp" type="password" data-key="${k}" placeholder="${S.keys[k] ? "•••••••• (salva no ${OS})" : "Cole a chave aqui"}" autocomplete="off" />
      <button class="b sm" data-test="${k}" ${S.keys[k] ? "" : "disabled"}>Testar</button>
      <a href="${v.url}" target="_blank">obter</a></div><div class="msg" id="msg-${k}"></div>`)
    .join("");
  const port = s.apiPort;
  return `<div class="page"><div class="page-in">
    <h2>Configurações</h2><p class="lead">Tudo é salvo na hora. As chaves de API ficam ${IS_MAC ? "nas Chaves (Keychain) do Mac" : "no Gerenciador de Credenciais do Windows"}.</p>

    <div class="card"><h3>Gravação</h3><p class="hint">Como o Escriba percebe as reuniões.</p>
      <div class="field"><label>Quando uma reunião começar<small>Ele percebe pelo microfone em uso + a janela da chamada.</small></label>
        <div>${segCtl("detectMode", s.detectMode, [["auto", "Gravar sozinho"], ["ask", "Perguntar antes"], ["off", "Não detectar"]])}</div></div>
      <div class="field"><label>Onde procurar<small>Navegador (Meet, Teams, Zoom web) e apps instalados.</small></label><div class="toggles">${appChips}</div></div>
      <div class="field"><label>Quando a chamada terminar</label><div>${segCtl("onMeetingEnd", s.onMeetingEnd, [["stop", "Parar sozinho"], ["ask", "Perguntar"]])}</div></div>
      <div class="field"><label>Atalho global<small>Grava / para de qualquer lugar.</small></label><input class="inp" data-text="shortcut" value="${esc(s.shortcut)}" placeholder="Ctrl+Alt+R" style="max-width:220px" /></div>
      <div class="field"><label>Microfone</label><select class="inp" data-text="micDevice" style="max-width:420px"><option value="">Padrão do ${OS}</option>${devices.map((d) => `<option ${d === s.micDevice ? "selected" : ""}>${esc(d)}</option>`).join("")}</select></div>
      <div class="field"><label>Guardar o áudio<small>Vem marcado ao dar o título. Dá para ouvir e transcrever de novo. ~115 MB por hora.</small></label>${sw("keepAudio", s.keepAudio)}</div>
      <div class="field"><label>Posição da pílula</label><div>${segCtl("pillPosition", s.pillPosition, [["top", "Topo"], ["top-right", "Canto superior"], ["bottom-right", "Canto inferior"]])}</div></div>
    </div>

    <div class="card"><h3>Transcrição</h3><p class="hint">Quem transforma o áudio em texto. Isso define a precisão.</p>
      <div class="providers">${sttCards}</div>
      <div class="field" style="margin-top:12px"><label>Modelo<small>Deixe vazio para o padrão (${STT[s.sttProvider].models}).</small></label>
        <input class="inp" data-text="sttModels.${s.sttProvider}" value="${esc(s.sttModels[s.sttProvider])}" placeholder="${STT[s.sttProvider].models}" style="max-width:320px" /></div>
      ${s.sttProvider === "elevenlabs" ? `<div class="field"><label>Usar o glossário (keyterms)<small>Acerta nomes e termos do glossário. Custa um pouco mais por minuto.</small></label>${sw("elevenlabsKeyterms", s.elevenlabsKeyterms)}</div>` : ""}
    </div>

    <div class="card"><h3>Precisão</h3><p class="hint">O que ajuda a IA a não salvar palavras erradas na ata.</p>
      <div class="field"><label>Glossário<small>Nomes de pessoas, empresas, siglas, produtos e termos técnicos, um por linha. Entram na transcrição e na revisão.</small></label>
        <textarea class="inp" data-text="vocabulary" placeholder="Ex.:&#10;Mariana&#10;Supabase&#10;React Native&#10;OKR">${esc(s.vocabulary)}</textarea></div>
      <div class="field"><label>Revisar a transcrição<small>A IA corrige só palavras mal ouvidas, nomes e termos, sem reescrever. Trechos mudados demais são descartados e você pode ver o original.</small></label>${sw("fixTranscript", s.fixTranscript)}</div>
      <div class="field"><label>Seu nome<small>Como você aparece na transcrição (a voz do seu microfone).</small></label><input class="inp" data-text="myName" value="${esc(s.myName)}" style="max-width:260px" /></div>
    </div>

    <div class="card"><h3>IA da ata</h3><p class="hint">Quem revisa a transcrição e escreve resumo, decisões e tarefas. Se falhar, tenta as outras configuradas.</p>
      <div class="sub">Com a sua conta <small>sem chave, usa a sua assinatura</small></div>
      <div class="providers">${cliCards}</div>
      <div class="sub">Com chave de API</div>
      <div class="providers">${aiCards}</div>
      ${s.aiProvider in AI || s.aiProvider === "gemini-cli" ? `<div class="field" style="margin-top:12px"><label>Modelo<small>${s.aiProvider === "gemini-cli" ? "Ex.: gemini-4-neon-medium, gemini-4-neon-high." : s.aiProvider === "gemini" ? "Ex.: gemini-flash-latest. O gemini-4-neon só funciona no plano pago da API." : "Vazio = padrão."}</small></label>
        <input class="inp" data-text="aiModels.${s.aiProvider}" value="${esc((s.aiModels as Record<string, string>)[s.aiProvider] ?? "")}" style="max-width:320px" /></div>` : ""}
    </div>

    <div class="card"><h3>Respostas ao vivo</h3><p class="hint">As IAs usadas em Respostas. Não mudam a ata.</p>
      <div class="field"><label>Quem escuta<small>Transforma a fala em texto. O Claude não transcreve áudio.</small></label>
        <div>${segCtl("liveStt", s.liveStt, [["gemini", "Gemini"], ["groq", "Groq"], ["openai", "OpenAI"]])}</div></div>
      <div class="field"><label>Quem responde<small>O Claude foi o mais preciso nos testes. “Sua conta” usa a assinatura, sem chave.</small></label>
        <select class="inp" data-text="liveAi" style="max-width:320px">${["claude-cli", "anthropic", "gemini", "groq", "openai", "gemini-cli", "codex-cli"].map((k) => `<option value="${k}" ${k === s.liveAi ? "selected" : ""}>${esc(providerLabel(k))} (${k in CLI_INFO ? "sua conta" : "chave"})</option>`).join("")}</select></div>
      <div class="field"><label>Modelo da resposta<small>Vazio = o recomendado.</small></label><input class="inp" data-text="liveModel" value="${esc(s.liveModel)}" placeholder="Recomendado" style="max-width:320px" /></div>
      <div class="field"><label>Idioma da conversa</label><div>${segCtl("liveLanguage", s.liveLanguage, [["pt-BR", "Português"], ["en-US", "Inglês"], ["", "Automático"]])}</div></div>
    </div>

    <div class="card"><h3>Chaves de API</h3><p class="hint">Uma chave serve para a transcrição e para a ata do mesmo provedor.</p>${keyRows}</div>

    <div class="card"><h3>Integrações</h3><p class="hint">Para o Jarvis e outros programas conversarem com o Escriba.</p>
      <div class="field"><label>Memória do Obsidian<small>${memoryNote()}</small></label>${sw("obsidianMemory", s.obsidianMemory)}</div>
      <div class="field"><label>Pasta das atas (.md)<small>Cada ata pronta vira um arquivo Markdown aqui. Ótimo apontar para o cofre do Obsidian.</small></label>
        <input class="inp" data-text="markdownDir" value="${esc(s.markdownDir)}" placeholder="C:\\Users\\voce\\Documents\\Obsidian Vault\\Atas" /></div>
      <div class="field"><label>Webhooks<small>Uma URL por linha. Recebem um POST com a ata (JSON + Markdown) quando ela fica pronta.</small></label>
        <textarea class="inp" data-text="webhooks" placeholder="https://…" style="min-height:70px">${esc(s.webhooks.join("\n"))}</textarea></div>
      <div class="field"><label>API local<small>Controle a gravação e leia as atas por HTTP (só neste PC).</small></label>
        <div>${sw("apiEnabled", s.apiEnabled)}
        ${s.apiEnabled ? `<div class="inline" style="margin-top:10px"><span class="mono">http://127.0.0.1:</span><input class="inp" data-text="apiPort" value="${port}" style="width:90px" /></div>
        <div class="inline" style="margin-top:8px"><input class="inp mono" readonly value="${esc(s.apiToken)}" /><button class="b sm" data-act="copy-token">Copiar</button><button class="b sm" data-act="new-token">Gerar outro</button></div>
        <pre class="code">curl -X POST http://127.0.0.1:${port}/record/start -H "Authorization: Bearer &lt;token&gt;"
curl -X POST http://127.0.0.1:${port}/record/stop  -H "Authorization: Bearer &lt;token&gt;" -d "{\\"title\\":\\"Daily\\"}"
curl http://127.0.0.1:${port}/meetings -H "Authorization: Bearer &lt;token&gt;"
curl http://127.0.0.1:${port}/meetings/&lt;id&gt;/markdown -H "Authorization: Bearer &lt;token&gt;"</pre>` : ""}</div></div>
    </div>

    <div class="card"><h3>Sistema</h3>
      <div class="field"><label>Tema<small>“Sistema” segue o claro/escuro do ${OS}.</small></label><div>${segCtl("theme", s.theme, [["system", "Sistema"], ["light", "Claro"], ["dark", "Escuro"]])}</div></div>
      <div class="field"><label>${IS_MAC ? "Abrir ao iniciar a sessão" : "Iniciar com o Windows"}<small>Necessário para perceber as reuniões sozinho.</small></label>${sw("autostart", s.autostart)}</div>
      <div class="field"><label>Dados<small>Reuniões, áudios e o log.</small></label><div><button class="b sm" data-act="data-dir">Abrir a pasta</button></div></div>
      <div class="field"><label>Atualização<small>${updateNote()}</small></label>
        <div class="inline"><button class="b sm" data-act="check-update" ${S.checkingUpdate ? "disabled" : ""}>${S.checkingUpdate ? "Verificando…" : "Verificar atualização"}</button>
        ${updateButton()}</div></div>
      ${IS_MAC ? "" : `<div class="field"><label>Diagnóstico de participantes<small>Numa reunião de verdade, registra por 2 minutos o que o Meet/Teams mostra na tela (nomes e quem fala). Fica só neste PC.</small></label>
        <div><button class="b sm" data-act="diag" ${S.diagRunning ? "disabled" : ""}>${S.diagRunning ? "Capturando… fale e deixe os outros falarem" : "Capturar 2 minutos"}</button></div></div>`}
    </div>
  </div></div>`;
}

// ── Tema ─────────────────────────────────────────────────────────────────────

const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");

function applyTheme() {
  const t = S.settings?.theme ?? "system";
  const dark = t === "dark" || (t === "system" && darkQuery.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

darkQuery.addEventListener("change", applyTheme);

// ── Render ───────────────────────────────────────────────────────────────────

/** A faixa de cima da janela: botões próprios no Windows; no Mac só a área de
 * arrastar, porque os botões (semáforo) são os nativos. */
function winbar() {
  if (IS_MAC) return `<div class="winbar mac" data-tauri-drag-region></div>`;
  return `<div class="winbar"><div class="drag" data-tauri-drag-region></div>
      <button data-win="min" title="Minimizar">${I.min}</button><button data-win="max" title="Maximizar">${I.max}</button><button class="x" data-win="close" title="Fechar (continua na bandeja)">${I.close}</button></div>`;
}

function render() {
  applyTheme();
  const keepScroll = document.querySelector(".page, .doc")?.scrollTop ?? 0;
  const listScroll = document.querySelector(".list .scroll")?.scrollTop ?? 0;
  const focused = document.activeElement as HTMLElement | null;
  const focusKey = focused?.id === "q" ? "q" : "";
  const content = S.route === "settings" ? settingsView() : S.route === "answers" ? answersView() : `<div class="split">${listView()}${detailView()}</div>`;
  app.innerHTML = `<div class="shell">${sidebar()}<main class="content">${updateAlert()}${content}</main></div>
    ${winbar()}`;
  const sc = document.querySelector(".page, .doc");
  if (sc) sc.scrollTop = keepScroll;
  const ls = document.querySelector(".list .scroll");
  if (ls) ls.scrollTop = listScroll;
  if (focusKey === "q") {
    const q = document.getElementById("q") as HTMLInputElement;
    q.focus();
    q.setSelectionRange(q.value.length, q.value.length);
  }
  bindAudio();
}

function renderSoft() {
  // Não atrapalha quem está digitando ou editando.
  const a = document.activeElement as HTMLElement | null;
  if (a && (a.isContentEditable || (a.tagName === "INPUT" && a.id !== "q") || a.tagName === "TEXTAREA" || a.tagName === "SELECT")) return;
  if (S.editing) return;
  const audio = document.getElementById("audio") as HTMLAudioElement | null;
  if (audio && !audio.paused) return;
  render();
}

function bindAudio() {
  const audio = document.getElementById("audio") as HTMLAudioElement | null;
  if (!audio) return;
  audio.ontimeupdate = () => {
    const t = audio.currentTime;
    let cur: Element | null = null;
    document.querySelectorAll<HTMLElement>(".seg").forEach((el) => {
      el.classList.remove("playing");
      if (Number(el.dataset.start) <= t) cur = el;
    });
    (cur as HTMLElement | null)?.classList.add("playing");
  };
}

// ── Dados ────────────────────────────────────────────────────────────────────

async function loadList() {
  S.meetings = await api.list();
}

async function open(id: string) {
  S.selected = id;
  S.route = "meetings";
  S.editing = false;
  S.showOriginal = false;
  try {
    S.current = await api.get(id);
    S.audioSrc = S.current.hasAudio ? convertFileSrc(await api.audioFile(id)) : "";
    if (!S.current.minutes && S.current.segments.length) S.tab = "transcricao";
  } catch {
    S.current = null;
  }
  render();
}

async function refreshCurrent() {
  if (!S.selected) return;
  try {
    const m = await api.get(S.selected);
    const hadAudio = S.current?.hasAudio;
    S.current = m;
    if (m.hasAudio && !hadAudio) S.audioSrc = convertFileSrc(await api.audioFile(m.id));
    if (!m.hasAudio) S.audioSrc = "";
  } catch {
    S.current = null;
    S.selected = "";
  }
}

let saveTimer = 0;
function saveSettings(immediate = false) {
  clearTimeout(saveTimer);
  const go = async () => {
    if (!S.settings) return;
    try {
      S.settings = await api.saveSettings(S.settings);
      toast("Salvo");
    } catch (e) {
      toast(String(e));
    }
  };
  if (immediate) void go().then(render);
  else saveTimer = window.setTimeout(go, 500);
}

function setPath(obj: Record<string, unknown>, path: string, value: unknown) {
  const parts = path.split(".");
  let o = obj as Record<string, unknown>;
  for (const p of parts.slice(0, -1)) o = o[p] as Record<string, unknown>;
  o[parts[parts.length - 1]!] = value;
}

/// Lê a ata editada (os campos contenteditable) de volta para o objeto.
function collectMinutes(): Minutes | null {
  const m = S.current;
  if (!m?.minutes) return null;
  const a: Minutes = JSON.parse(JSON.stringify(m.minutes));
  document.querySelectorAll<HTMLElement>("[data-path]").forEach((el) => {
    let v = (el.innerText || "").trim();
    const path = el.dataset.path!;
    if (path.endsWith(".due") && v && /^\d{2}\/\d{2}\/\d{4}$/.test(v)) {
      const [d, mo, y] = v.split("/");
      v = `${y}-${mo}-${d}`;
    }
    setPath(a as unknown as Record<string, unknown>, path, v);
  });
  a.topics = a.topics.filter((t) => t.title || t.details);
  a.decisions = a.decisions.filter(Boolean);
  a.tasks = a.tasks.filter((t) => t.text);
  a.openPoints = a.openPoints.filter(Boolean);
  return a;
}

// ── Eventos ──────────────────────────────────────────────────────────────────

app.addEventListener("click", async (e) => {
  const t = e.target as HTMLElement;
  // Links externos: o webview não abre target="_blank", então vão para o navegador padrão.
  const ext = t.closest<HTMLElement>('a[target="_blank"], [data-url]');
  if (ext) {
    e.preventDefault();
    e.stopPropagation();
    const url = ext.dataset.url ?? (ext as HTMLAnchorElement).href;
    try {
      await api.openUrl(url);
    } catch (err) {
      toast(String(err));
    }
    return;
  }
  const login = t.closest<HTMLElement>("[data-cli-login]");
  if (login) {
    e.stopPropagation();
    try {
      toast(await api.cliLogin(login.dataset.cliLogin!));
    } catch (err) {
      toast(String(err));
    }
    return;
  }
  const el = t.closest<HTMLElement>("[data-act],[data-route],[data-open],[data-tab],[data-win],[data-set],[data-app],[data-spk],[data-guess],[data-seek],[data-test],[data-task],[data-rm],[data-add]");
  if (!el) return;
  const d = el.dataset;
  try {
    if (d.win) {
      if (d.win === "min") await win.minimize();
      else if (d.win === "max") await win.toggleMaximize();
      else await win.close(); // o Rust intercepta: esconde e continua na bandeja
      return;
    }
    if (d.route) {
      S.route = d.route as Route;
      if (S.route === "answers") {
        [S.keys, S.clis, S.live] = await Promise.all([api.keyStatus(), api.cliStatus(), api.liveState()]);
      }
      if (S.route === "settings") {
        S.keys = await api.keyStatus();
        S.clis = await api.cliStatus();
        S.memory = await api.obsidianStatus();
        devices = (await api.devices()).inputs;
      }
      render();
      return;
    }
    if (d.open) return void (await open(d.open));
    if (d.tab) {
      S.tab = d.tab as typeof S.tab;
      S.editing = false;
      return render();
    }
    if (d.set && S.settings) {
      setPath(S.settings as unknown as Record<string, unknown>, d.set, d.val);
      saveSettings(true);
      return;
    }
    if (d.app && S.settings) {
      const apps = S.settings.detectApps as Record<string, boolean>;
      apps[d.app] = !apps[d.app];
      saveSettings(true);
      return;
    }
    if (d.spk && S.current) {
      const sp = S.current.speakers.find((s) => s.id === d.spk)!;
      const name = await modal({ title: "Quem é essa pessoa?", text: "O nome muda em toda a transcrição. Depois use “Refazer ata” para a ata usar o nome.", input: sp.name, ok: "Renomear" });
      if (name?.trim()) {
        S.current = await api.renameSpeaker(S.current.id, sp.id, name);
        render();
      }
      return;
    }
    if (d.guess && S.current) {
      const sp = S.current.speakers.find((s) => s.id === d.guess)!;
      S.current = await api.renameSpeaker(S.current.id, sp.id, sp.guess);
      toast(`Agora é ${sp.guess}`);
      return render();
    }
    if (d.seek) {
      const audio = document.getElementById("audio") as HTMLAudioElement | null;
      if (audio) {
        audio.currentTime = Number(d.seek);
        void audio.play();
      }
      return;
    }
    if (d.test) {
      const msg = document.getElementById(`msg-${d.test}`)!;
      msg.className = "msg";
      msg.textContent = "Testando…";
      try {
        msg.textContent = await api.testKey(d.test);
        msg.className = "msg ok";
      } catch (err) {
        msg.textContent = String(err);
        msg.className = "msg err";
      }
      return;
    }
    if (d.task !== undefined && S.current?.minutes && !S.editing) {
      const a = S.current.minutes;
      a.tasks[Number(d.task)]!.done = (el as HTMLInputElement).checked;
      S.current = await api.saveMinutes(S.current.id, a);
      return render();
    }
    if (d.rm && S.current?.minutes) {
      const a = collectMinutes()!;
      const [key, idx] = d.rm.split(".");
      (a[key as "decisions"] as unknown[]).splice(Number(idx), 1);
      S.current.minutes = a;
      return render();
    }
    if (d.add && S.current?.minutes) {
      const a = collectMinutes()!;
      if (d.add === "topics") a.topics.push({ title: "Assunto", details: "" });
      if (d.add === "decisions") a.decisions.push("Nova decisão");
      if (d.add === "tasks") a.tasks.push({ text: "Nova tarefa", owner: "", due: "", quote: "", done: false });
      if (d.add === "openPoints") a.openPoints.push("Ponto em aberto");
      S.current.minutes = a;
      return render();
    }
    await action(d.act!);
  } catch (err) {
    toast(String(err));
  }
});

async function action(act: string) {
  const m = S.current;
  switch (act) {
    case "start":
      await api.start(S.rec?.status === "detected" ? S.rec.platform : undefined);
      break;
    case "live-start":
      await api.liveStart();
      break;
    case "live-stop":
      await api.liveStop();
      break;
    case "live-show":
      await api.liveShow();
      break;
    case "stop":
      await api.stop();
      break;
    case "pill":
      if (S.rec?.id) {
        await open(S.rec.id);
        await action("name");
      }
      break;
    case "copy":
      if (m) {
        await navigator.clipboard.writeText(await api.markdown(m.id));
        toast("Ata copiada (Markdown)");
      }
      break;
    case "export":
      if (m) {
        const p = await api.saveMarkdown(m.id);
        toast("Salvo");
        await api.reveal(p);
      }
      break;
    case "edit":
      S.editing = true;
      render();
      break;
    case "cancel-edit":
      S.editing = false;
      await refreshCurrent();
      render();
      break;
    case "save-edit":
      if (m) {
        const a = collectMinutes();
        if (a) S.current = await api.saveMinutes(m.id, a);
        S.editing = false;
        toast("Ata salva");
        render();
      }
      break;
    case "regen":
      if (m && (await modal({ title: "Refazer a ata?", text: "A ata é escrita de novo a partir da transcrição atual (com os nomes e correções que você fez). Edições manuais na ata se perdem.", ok: "Refazer" }))) {
        await api.regenerate(m.id);
      }
      break;
    case "retranscribe":
      if (m && (await modal({ title: "Transcrever de novo?", text: "Usa o áudio guardado e o motor de transcrição escolhido agora. A transcrição e a ata atuais são substituídas.", ok: "Transcrever" }))) {
        await api.retranscribe(m.id);
      }
      break;
    case "retry":
      if (m) {
        if (m.segments.length) await api.regenerate(m.id);
        else await api.retranscribe(m.id);
      }
      break;
    case "delete":
      if (m && (await modal({ title: "Apagar essa reunião?", text: `“${m.title}” e a transcrição serão apagadas. Não dá para desfazer.`, ok: "Apagar", danger: true }))) {
        await api.remove(m.id);
        S.current = null;
        S.selected = "";
        await loadList();
        render();
      }
      break;
    case "del-audio":
      if (m && (await modal({ title: "Apagar o áudio?", text: "A ata e a transcrição continuam. Só não dá mais para ouvir nem transcrever de novo.", ok: "Apagar áudio", danger: true }))) {
        S.current = await api.deleteAudio(m.id);
        S.audioSrc = "";
        render();
      }
      break;
    case "name":
      if (m) {
        const title = await modal({ title: "Como chamar essa reunião?", input: m.titleHint, ok: "Gerar ata" });
        if (title?.trim()) await api.finalize(m.id, title, S.settings?.keepAudio ?? false);
      }
      break;
    case "discard":
      if (m && (await modal({ title: "Descartar a gravação?", text: "O áudio será apagado.", ok: "Descartar", danger: true }))) {
        await api.discard(m.id);
        S.current = null;
        S.selected = "";
      }
      break;
    case "copy-token":
      if (S.settings) {
        await navigator.clipboard.writeText(S.settings.apiToken);
        toast("Token copiado");
      }
      break;
    case "new-token":
      if (await modal({ title: "Gerar outro token?", text: "Os programas que usam o token atual (ex.: o Jarvis) vão precisar do novo.", ok: "Gerar" })) {
        S.settings = await api.newToken();
        render();
      }
      break;
    case "data-dir":
      await api.reveal(await api.dataDir());
      break;
    case "install-update": {
      const v = S.update?.latest ?? "";
      if (!(await modal({ title: `Instalar a ${v}?`, text: IS_MAC
            ? "O Escriba baixa a versão nova, abre o .dmg e fecha. Arraste o Escriba para Aplicativos, substituindo o antigo, e abra de novo."
            : "O Escriba baixa o instalador, abre ele e fecha para poder atualizar. Depois é só seguir o instalador.", ok: "Baixar e instalar" }))) break;
      S.installingUpdate = true;
      render();
      try {
        await api.installUpdate(); // se der certo, o app fecha aqui
      } catch (err) {
        toast(String(err));
      } finally {
        S.installingUpdate = false;
        renderSoft();
      }
      break;
    }
    case "check-update":
      S.checkingUpdate = true;
      renderSoft();
      try {
        S.update = await api.checkUpdate();
        toast(S.update.hasUpdate ? `Nova versão ${S.update.latest} disponível.` : "Você já está na versão mais recente.");
      } catch (err) {
        toast(String(err));
      } finally {
        S.checkingUpdate = false;
        render();
      }
      break;
    case "diag": {
      const wins = await api.diagWindows();
      if (!wins.length) {
        toast("Não achei janela de reunião aberta. Entre na reunião (Meet, Teams, Zoom ou WhatsApp) e tente de novo.");
        break;
      }
      S.diagRunning = true;
      renderSoft();
      toast(`Capturando por 2 minutos: ${wins.join(" · ")}`);
      try {
        const dir = await api.diagCapture(120);
        toast("Diagnóstico pronto. Abrindo a pasta.");
        await api.reveal(dir);
      } catch (err) {
        toast(String(err));
      } finally {
        S.diagRunning = false;
        renderSoft();
      }
      break;
    }
  }
}

app.addEventListener("input", (e) => {
  const t = e.target as HTMLInputElement;
  if (t.id === "q") {
    S.query = t.value;
    const list = document.querySelector(".list");
    if (list) {
      const tmp = document.createElement("div");
      tmp.innerHTML = listView();
      list.querySelector(".scroll")!.replaceWith(tmp.querySelector(".scroll")!);
    }
    return;
  }
  if (t.dataset.text && S.settings) {
    let v: unknown = t.value;
    if (t.dataset.text === "webhooks") v = t.value.split("\n").map((x) => x.trim()).filter(Boolean);
    if (t.dataset.text === "apiPort") v = Number(t.value) || 47821;
    // Outra IA: o modelo escolhido para a anterior não serve.
    if (t.dataset.text === "liveAi") S.settings.liveModel = "";
    setPath(S.settings as unknown as Record<string, unknown>, t.dataset.text, v);
    saveSettings();
  }
});

app.addEventListener("change", async (e) => {
  const t = e.target as HTMLInputElement;
  if (t.dataset.sw && S.settings) {
    setPath(S.settings as unknown as Record<string, unknown>, t.dataset.sw, t.checked);
    saveSettings(true);
  }
  if (t.tagName === "SELECT" && t.dataset.text) saveSettings(true);
  if (t.id === "orig") {
    S.showOriginal = t.checked;
    render();
  }
  if (t.dataset.key) {
    const name = t.dataset.key;
    try {
      await api.setKey(name, t.value);
      S.keys = await api.keyStatus();
      toast(t.value ? "Chave salva" : "Chave removida");
      render();
      if (t.value) document.querySelector<HTMLButtonElement>(`[data-test="${name}"]`)?.click();
    } catch (err) {
      toast(String(err));
    }
  }
});

// Título: Enter salva, Esc cancela.
app.addEventListener("keydown", async (e) => {
  const t = e.target as HTMLElement;
  if (t.id === "title" && S.current) {
    if (e.key === "Enter") {
      e.preventDefault();
      t.blur();
    } else if (e.key === "Escape") {
      t.textContent = S.current.title;
      t.blur();
    }
  }
  if (t.dataset.editSeg !== undefined && t.isContentEditable) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      t.blur();
    } else if (e.key === "Escape") {
      t.textContent = S.current?.segments[Number(t.dataset.editSeg)]?.text ?? t.textContent;
      t.blur();
    }
  }
});

app.addEventListener("focusout", async (e) => {
  const t = e.target as HTMLElement;
  if (t.id === "title" && S.current) {
    const v = (t.textContent ?? "").trim();
    if (v && v !== S.current.title) {
      try {
        S.current = await api.rename(S.current.id, v);
        await loadList();
        render();
      } catch (err) {
        toast(String(err));
      }
    }
  }
  if (t.dataset.editSeg !== undefined && S.current) {
    t.contentEditable = "false";
    const i = Number(t.dataset.editSeg);
    const v = (t.textContent ?? "").trim();
    if (v && v !== S.current.segments[i]?.text) {
      S.current = await api.editSegment(S.current.id, i, v);
      toast("Trecho corrigido");
    }
  }
});

app.addEventListener("dblclick", (e) => {
  const t = (e.target as HTMLElement).closest<HTMLElement>("[data-edit-seg]");
  if (!t) return;
  t.contentEditable = "plaintext-only";
  t.focus();
});

// ── Eventos do backend ───────────────────────────────────────────────────────

let sideTimer = 0;
void on<RecState>("rec-state", async (r) => {
  S.rec = r;
  clearInterval(sideTimer);
  if (r.status === "recording") {
    const base = Date.now() - r.elapsedSecs * 1000;
    sideTimer = window.setInterval(() => {
      const el = document.getElementById("side-time");
      if (el) el.textContent = clock((Date.now() - base) / 1000);
    }, 1000);
  }
  await loadList();
  renderSoft();
});

void on<LiveState>("live-state", (l) => {
  S.live = l;
  const err = document.getElementById("live-error");
  if (err) err.textContent = l.error;
  renderSoft();
});

void on<Card>("live-card", (c) => {
  if (!S.live) return;
  const i = S.live.cards.findIndex((x) => x.seq === c.seq);
  if (i >= 0) S.live.cards[i] = c;
  else S.live.cards.push(c);
  const el = document.getElementById("cards");
  if (el) el.innerHTML = cardsHtml();
});

let listTimer = 0;
void on<Meeting>("meeting", (m) => {
  const i = S.meetings.findIndex((x) => x.id === m.id);
  if (i >= 0) S.meetings[i] = m;
  else S.meetings.unshift(m);
  clearTimeout(listTimer);
  listTimer = window.setTimeout(async () => {
    if (m.id === S.selected) await refreshCurrent();
    renderSoft();
  }, 150);
});

void on<string>("open-meeting", (id) => void open(id));

// Aviso automático de versão nova (checado no início pelo Rust).
void on<UpdateInfo>("update-available", (u) => {
  S.update = u;
  toast(`Nova versão ${u.latest} disponível.`);
  renderSoft();
});

void on("meeting-done", async () => {
  await loadList();
  await refreshCurrent();
  renderSoft();
});

// Voltou do terminal de login: atualiza o status das contas.
window.addEventListener("focus", async () => {
  if (S.route !== "settings") return;
  const before = JSON.stringify(S.clis);
  S.clis = await api.cliStatus();
  if (JSON.stringify(S.clis) !== before) renderSoft();
});

// ── Início ───────────────────────────────────────────────────────────────────

(async () => {
  [S.settings, S.rec, S.keys, S.clis, S.live] = await Promise.all([api.settings(), api.state(), api.keyStatus(), api.cliStatus(), api.liveState()]);
  await loadList();
  render();
})();
