// A janelinha das respostas ao vivo: fica por cima de tudo, onde o usuário deixar.
import "./styles/answers.css";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, esc, on, type Card, type LiveState, type Settings } from "./api";

const root = document.getElementById("answers")!;
const win = getCurrentWindow();

let live: LiveState | null = null;
let settings: Settings | null = null;
let heard = "";
let hearing = false;
/// Qual resposta está na tela (-1 = sempre a mais nova).
let at = -1;

const I = {
  prev: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M10 3.5 5.5 8l4.5 4.5"/></svg>`,
  next: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3.5 10.5 8 6 12.5"/></svg>`,
  close: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M4 4l8 8M12 4l-8 8"/></svg>`,
};

function card(): Card | undefined {
  const c = live?.cards ?? [];
  return at < 0 ? c[c.length - 1] : c[at];
}

function render() {
  const cards = live?.cards ?? [];
  const c = card();
  const i = at < 0 ? cards.length - 1 : at;
  const status = !live?.running ? "Parado" : hearing ? "Ouvindo…" : "Pronto";
  let body: string;
  if (c) {
    body = `<p class="q">${esc(c.question)}</p><p class="a">${esc(c.answer)}</p>
      ${c.topics.length ? `<ul>${c.topics.map((t) => `<li>${esc(t)}</li>`).join("")}</ul>` : ""}`;
  } else {
    body = `<p class="wait">${live?.running ? "Quando perguntarem algo a você, a resposta aparece aqui." : "Arraste esta janela para perto da webcam. Ela lembra o lugar."}</p>`;
  }
  root.innerHTML = `<header><span class="dot ${live?.running ? (hearing ? "on" : "ok") : ""}"></span><span class="st">${status}</span>
      <span class="gap"></span>
      ${cards.length > 1 ? `<button data-a="prev" title="Resposta anterior" ${i <= 0 ? "disabled" : ""}>${I.prev}</button><button data-a="next" title="Próxima resposta" ${i >= cards.length - 1 ? "disabled" : ""}>${I.next}</button>` : ""}
      <button data-a="small" title="Letra menor">A−</button><button data-a="big" title="Letra maior">A+</button>
      <button data-a="close" title="${live?.running ? "Parar e fechar" : "Fechar"}">${I.close}</button></header>
    <main style="font-size:${settings?.liveFont ?? 18}px"><div id="fit">${body}</div></main>
    ${live?.error ? `<footer class="err">${esc(live.error)}</footer>` : `<footer id="heard">${esc(heard)}</footer>`}`;
  fit();
}

/// Deixa a janela na altura exata do texto.
function fit() {
  const main = root.querySelector("main");
  const text = document.getElementById("fit");
  if (!main || !text) return;
  const pad = parseFloat(getComputedStyle(main).paddingTop) + parseFloat(getComputedStyle(main).paddingBottom);
  const others = [...root.children].filter((el) => el !== main).reduce((sum, el) => sum + el.getBoundingClientRect().height, 0);
  const height = Math.ceil(others + pad + text.getBoundingClientRect().height + 2); // 2 = bordas
  if (Math.abs(height - window.innerHeight) > 1) void api.liveFit(height);
}

window.addEventListener("resize", fit);

async function font(step: number) {
  settings = await api.settings();
  settings.liveFont = Math.min(40, Math.max(12, settings.liveFont + step));
  settings = await api.saveSettings(settings);
  render();
}

root.addEventListener("click", (e) => {
  const a = (e.target as HTMLElement).closest<HTMLElement>("[data-a]")?.dataset.a;
  const n = live?.cards.length ?? 0;
  if (a === "prev") at = Math.max(0, (at < 0 ? n - 1 : at) - 1);
  else if (a === "next") at = at + 1 >= n - 1 ? -1 : at + 1;
  else if (a === "small") return void font(-2);
  else if (a === "big") return void font(2);
  else if (a === "close") return void api.liveStop();
  else return;
  render();
});

// Arrasta por qualquer parte que não seja botão.
document.addEventListener("mousedown", (e) => {
  if (e.button === 0 && !(e.target as HTMLElement).closest("button")) void win.startDragging();
});

void on<LiveState>("live-state", (s) => {
  if (s.running && !live?.running) {
    heard = "";
    at = -1;
  }
  live = s;
  render();
});

void on<Card>("live-card", (c) => {
  if (!live) return;
  const i = live.cards.findIndex((x) => x.seq === c.seq);
  if (i >= 0) live.cards[i] = c;
  else {
    live.cards.push(c);
    live.cards.sort((a, b) => a.seq - b.seq);
    at = -1; // pergunta nova: mostra a resposta dela
  }
  render();
});

void on<boolean>("live-hearing", (h) => {
  hearing = h;
  render();
});

void on<string>("live-heard", (t) => {
  heard = t;
  const el = document.getElementById("heard");
  if (el) el.textContent = t;
});

(async () => {
  [settings, live] = await Promise.all([api.settings(), api.liveState()]);
  render();
})();
