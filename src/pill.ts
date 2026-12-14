import "./styles/pill.css";
import { api, clock, esc, on, platform, type Done, type Level, type RecState } from "./api";

const root = document.getElementById("pill")!;
const W = 420;

let st: RecState | null = null;
let tick = 0;
let base = { secs: 0, at: 0 };
let toast: { kind: "working" | "done" | "error" | "info"; title: string; id: string; text: string } | null = null;
let toastTimer = 0;
let recentTitles: string[] = [];
let lastRendered = "";

const icons = {
  rec: `<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="5" fill="currentColor"/></svg>`,
  stop: `<svg viewBox="0 0 16 16"><rect x="3.5" y="3.5" width="9" height="9" rx="2" fill="currentColor"/></svg>`,
  pause: `<svg viewBox="0 0 16 16"><rect x="4" y="3" width="3" height="10" rx="1" fill="currentColor"/><rect x="9" y="3" width="3" height="10" rx="1" fill="currentColor"/></svg>`,
  play: `<svg viewBox="0 0 16 16"><path d="M5 3.2v9.6a.6.6 0 0 0 .9.5l7.6-4.8a.6.6 0 0 0 0-1L5.9 2.7a.6.6 0 0 0-.9.5Z" fill="currentColor"/></svg>`,
  close: `<svg viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>`,
};

const BARS = 14;

function fit() {
  requestAnimationFrame(() => {
    const h = Math.ceil(root.getBoundingClientRect().height) + 16;
    void api.pillResize(W, h);
  });
}

function elapsed(): number {
  if (!st) return 0;
  if (st.status !== "recording") return st.elapsedSecs;
  return base.secs + Math.floor((Date.now() - base.at) / 1000);
}

function view(): string {
  if (toast) {
    const t = toast;
    const lead = t.kind === "working" ? `<span class="spinner"></span>` : `<span class="dot" style="--c:${t.kind === "done" || t.kind === "info" ? "#3fb47a" : "#ff5a3c"}"></span>`;
    const action = t.kind === "done" ? `<button class="btn wax" data-act="open">Abrir ata</button>` : t.kind === "error" ? `<button class="btn" data-act="open">Ver</button>` : "";
    return `<div class="row toast" data-tauri-drag-region>${lead}
      <div class="texts" data-tauri-drag-region><b>${esc(t.title)}</b><small>${esc(t.text)}</small></div>
      ${action}<button class="btn icon" data-act="toast-close" title="Fechar">${icons.close}</button></div>`;
  }
  if (!st) return "";
  const p = platform(st.platform);
  switch (st.status) {
    case "detected":
      return `<div class="row" data-tauri-drag-region><span class="dot" style="--c:${p.color}"></span>
        <div class="texts" data-tauri-drag-region><b>Reunião no ${esc(st.label)}</b><small>${st.titleHint ? esc(st.titleHint) : "Quer que eu anote?"}</small></div>
        <button class="btn wax" data-act="start">${icons.rec} Gravar</button>
        <button class="btn icon" data-act="dismiss" title="Agora não">${icons.close}</button></div>`;
    case "recording":
    case "paused": {
      const paused = st.status === "paused";
      if (st.meetingEnded) {
        return `<div class="row" data-tauri-drag-region><span class="dot paused"></span>
          <div class="texts" data-tauri-drag-region><b>A chamada terminou?</b><small>Gravando há ${clock(elapsed())}</small></div>
          <button class="btn wax" data-act="stop">${icons.stop} Parar</button>
          <button class="btn" data-act="keep">Continuar</button></div>`;
      }
      const bars = Array.from({ length: BARS }, (_, i) => `<i class="${i % 2 ? "pc" : ""}"></i>`).join("");
      return `<div class="row" data-tauri-drag-region><span class="dot ${paused ? "paused" : "rec"}"></span>
        <div class="texts" data-tauri-drag-region><b>${paused ? "Pausado" : "Gravando"} · <span class="time" id="time">${clock(elapsed())}</span></b>
        <small>${st.platform === "manual" ? "Gravação manual" : esc(st.label)}${st.titleHint ? " · " + esc(st.titleHint) : ""}</small></div>
        <div class="meter" id="meter" data-tauri-drag-region>${bars}</div>
        <button class="btn icon" data-act="${paused ? "resume" : "pause"}" title="${paused ? "Continuar" : "Pausar"}">${paused ? icons.play : icons.pause}</button>
        <button class="btn wax" data-act="stop">${icons.stop} Parar</button></div>`;
    }
    case "naming": {
      const chips = recentTitles
        .filter((t) => t.toLowerCase() !== st!.titleHint.toLowerCase())
        .slice(0, 4)
        .map((t) => `<button class="chip" data-title="${esc(t)}">${esc(t)}</button>`)
        .join("");
      return `<form class="naming" id="naming" data-tauri-drag-region>
        <h1 data-tauri-drag-region>Como chamar essa reunião?<small>${clock(st.elapsedSecs)} gravados</small></h1>
        <input type="text" id="title" maxlength="120" placeholder="Ex.: Daily, Reunião com cliente…" value="${esc(st.titleHint)}" autocomplete="off" />
        ${chips ? `<div class="chips">${chips}</div>` : ""}
        <div class="foot">
          <label class="check"><input type="checkbox" id="keep" ${st.keepAudio ? "checked" : ""}/> Guardar o áudio</label>
          <button type="button" class="btn" data-act="discard">Descartar</button>
          <button type="submit" class="btn wax">Gerar ata</button>
        </div></form>`;
    }
    default:
      return "";
  }
}

function render(force = false) {
  const html = view();
  const key = html.replace(/id="time">[^<]*/, "");
  if (!force && key === lastRendered) return;
  lastRendered = key;
  if (!html) {
    root.innerHTML = "";
    void api.pillHide();
    return;
  }
  root.innerHTML = html;
  const input = document.getElementById("title") as HTMLInputElement | null;
  if (input) {
    setTimeout(() => {
      input.focus();
      input.select();
    }, 60);
  }
  fit();
}

function showToast(t: NonNullable<typeof toast>, ms: number) {
  toast = t;
  clearTimeout(toastTimer);
  if (ms > 0) {
    toastTimer = window.setTimeout(() => {
      toast = null;
      render(true);
    }, ms);
  }
  render(true);
}

async function refresh() {
  st = await api.state();
  base = { secs: st.elapsedSecs, at: Date.now() };
  if (st.status === "naming") {
    const list = await api.list().catch(() => []);
    const seen = new Set<string>();
    recentTitles = list
      .filter((m) => m.title && m.id !== st!.id)
      .map((m) => m.title)
      .filter((t) => (seen.has(t.toLowerCase()) ? false : (seen.add(t.toLowerCase()), true)));
  }
  render();
}

root.addEventListener("click", async (e) => {
  const el = (e.target as HTMLElement).closest<HTMLElement>("[data-act],[data-title]");
  if (!el) return;
  if (el.dataset.title) {
    const input = document.getElementById("title") as HTMLInputElement;
    input.value = el.dataset.title;
    input.focus();
    return;
  }
  try {
    switch (el.dataset.act) {
      case "start":
        await api.start(st?.platform);
        break;
      case "dismiss":
        await api.dismiss();
        break;
      case "pause":
        await api.setPaused(true);
        break;
      case "resume":
        await api.setPaused(false);
        break;
      case "stop":
        await api.stop();
        break;
      case "keep":
        if (st) st.meetingEnded = false;
        render(true);
        break;
      case "discard":
        if (st?.id && confirm("Descartar essa gravação? O áudio será apagado.")) await api.discard(st.id);
        break;
      case "open":
        if (toast) await api.openMain(toast.id);
        toast = null;
        render(true);
        break;
      case "toast-close":
        toast = null;
        render(true);
        break;
    }
  } catch (err) {
    showToast({ kind: "error", title: "Ops", id: "", text: String(err) }, 6000);
  }
  await refresh();
});

root.addEventListener("submit", async (e) => {
  e.preventDefault();
  if (!st?.id) return;
  const input = document.getElementById("title") as HTMLInputElement;
  const keep = (document.getElementById("keep") as HTMLInputElement).checked;
  const title = input.value.trim();
  if (!title) {
    input.classList.remove("invalid");
    void input.offsetWidth;
    input.classList.add("invalid");
    input.focus();
    return;
  }
  try {
    const id = st.id;
    await api.finalize(id, title, keep);
    showToast({ kind: "working", title, id, text: "Transcrevendo e escrevendo a ata…" }, 5000);
  } catch (err) {
    showToast({ kind: "error", title: "Não deu para salvar", id: "", text: String(err) }, 6000);
  }
  await refresh();
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && toast) {
    toast = null;
    render(true);
  }
});

void on<RecState>("rec-state", (s) => {
  st = s;
  base = { secs: s.elapsedSecs, at: Date.now() };
  if (s.status !== "idle" && toast?.kind === "working") toast = null;
  if (s.status === "naming") void refresh();
  else render();
});

void on<Done>("meeting-done", (d) => {
  if (st && st.status !== "idle") return;
  if (d.ok) showToast({ kind: "done", title: d.title || "Ata pronta", id: d.id, text: "A ata está pronta." }, 9000);
  else showToast({ kind: "error", title: d.title || "Reunião", id: d.id, text: d.error || "Algo deu errado ao processar." }, 12000);
});

void on<{ title: string; text: string }>("pill-toast", (t) => {
  showToast({ kind: "info", title: t.title, id: "", text: t.text }, 7000);
});

void on<Level>("level", (lv) => {
  const meter = document.getElementById("meter");
  if (!meter) return;
  const bars = meter.children;
  for (let i = 0; i < bars.length; i++) {
    const v = i % 2 ? lv.pc : lv.mic;
    const jitter = 0.55 + 0.45 * Math.abs(Math.sin(Date.now() / 90 + i * 1.7));
    const h = 3 + Math.min(1, Math.sqrt(v) * 1.6) * 19 * jitter;
    (bars[i] as HTMLElement).style.height = `${h.toFixed(1)}px`;
  }
});

tick = window.setInterval(() => {
  const t = document.getElementById("time");
  if (t) t.textContent = clock(elapsed());
}, 500);
void tick;

void refresh();
