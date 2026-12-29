import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Segment { start: number; end: number; speaker: string; text: string }
export interface Speaker { id: string; name: string; isMe: boolean; guess: string }
export interface Task { text: string; owner: string; due: string; quote: string; done: boolean }
export interface Topic { title: string; details: string }
export interface Minutes { summary: string; topics: Topic[]; decisions: string[]; tasks: Task[]; openPoints: string[]; by: string }

export interface Meeting {
  id: string;
  title: string;
  platform: string;
  started: number;
  ended: number;
  durationSecs: number;
  status: "recording" | "naming" | "transcribing" | "reviewing" | "writing" | "done" | "error";
  progress: string;
  error: string;
  titleHint: string;
  keepAudio: boolean;
  hasAudio: boolean;
  sources: string;
  stt: string;
  speakers: Speaker[];
  segments: Segment[];
  segmentsRaw: Segment[];
  fixed: number;
  minutes: Minutes | null;
  markdownFile: string;
  memoryFile: string;
}

export interface RecState {
  status: "idle" | "detected" | "recording" | "paused" | "naming";
  id: string;
  platform: string;
  label: string;
  titleHint: string;
  elapsedSecs: number;
  keepAudio: boolean;
  meetingEnded: boolean;
  auto: boolean;
}

export interface Settings {
  detectMode: "auto" | "ask" | "off";
  detectApps: { meet: boolean; teams: boolean; zoom: boolean; whatsapp: boolean; discord: boolean; slack: boolean };
  onMeetingEnd: "stop" | "ask";
  shortcut: string;
  keepAudio: boolean;
  micDevice: string;
  pillPosition: "top" | "top-right" | "bottom-right";
  sttProvider: "elevenlabs" | "groq" | "openai" | "gemini";
  sttModels: { elevenlabs: string; groq: string; openai: string; gemini: string };
  elevenlabsKeyterms: boolean;
  aiProvider: "gemini" | "groq" | "openai" | "anthropic" | "claude-cli" | "codex-cli" | "gemini-cli";
  aiModels: { gemini: string; groq: string; openai: string; anthropic: string; "gemini-cli": string };
  fixTranscript: boolean;
  myName: string;
  vocabulary: string;
  liveEnabled: boolean;
  liveStt: "gemini" | "groq" | "openai";
  liveAi: Settings["aiProvider"];
  liveModel: string;
  liveMode: "interview" | "group";
  liveNames: string;
  liveLanguage: "pt-BR" | "en-US" | "";
  liveProfile: string;
  liveFont: number;
  apiEnabled: boolean;
  apiPort: number;
  apiToken: string;
  webhooks: string[];
  markdownDir: string;
  obsidianMemory: boolean;
  theme: "system" | "light" | "dark";
  autostart: boolean;
  onboarded: boolean;
}

export interface Card { seq: number; question: string; answer: string; topics: string[]; done: boolean; by: string; ms: number }
export interface LiveState { running: boolean; platform: string; label: string; error: string; cards: Card[] }
export interface CliStatus { id: string; name: string; installed: boolean; loggedIn: boolean; account: string }
export interface MemoryStatus { installed: boolean; vault: string; memory: string }
export interface UpdateInfo { current: string; latest: string; hasUpdate: boolean; url: string; asset: string; notes: string }
export interface Devices { inputs: string[]; default_input: string; default_output: string }
export interface Level { mic: number; pc: number }
export interface Done { id: string; ok: boolean; title: string; error: string }

export const api = {
  state: () => invoke<RecState>("get_state"),
  start: (platform?: string) => invoke<Meeting>("start_recording", { platform: platform ?? null }),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),
  stop: () => invoke<Meeting>("stop_recording"),
  finalize: (id: string, title: string, keepAudio: boolean) => invoke<Meeting>("finalize_meeting", { id, title, keepAudio }),
  discard: (id: string) => invoke<void>("discard_meeting", { id }),
  dismiss: () => invoke<void>("dismiss_detection"),
  list: () => invoke<Meeting[]>("list_meetings"),
  get: (id: string) => invoke<Meeting>("get_meeting", { id }),
  remove: (id: string) => invoke<void>("delete_meeting", { id }),
  rename: (id: string, title: string) => invoke<Meeting>("rename_meeting", { id, title }),
  renameSpeaker: (id: string, speaker: string, name: string) => invoke<Meeting>("rename_speaker", { id, speaker, name }),
  editSegment: (id: string, index: number, text: string) => invoke<Meeting>("edit_segment", { id, index, text }),
  saveMinutes: (id: string, minutes: Minutes) => invoke<Meeting>("save_minutes", { id, minutes }),
  regenerate: (id: string) => invoke<void>("regenerate_minutes", { id }),
  retranscribe: (id: string) => invoke<void>("retranscribe", { id }),
  markdown: (id: string) => invoke<string>("markdown_of", { id }),
  saveMarkdown: (id: string) => invoke<string>("save_markdown", { id }),
  reveal: (path: string) => invoke<void>("reveal", { path }),
  audioFile: (id: string) => invoke<string>("audio_file", { id }),
  deleteAudio: (id: string) => invoke<Meeting>("delete_audio", { id }),
  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (s: Settings) => invoke<Settings>("save_settings", { s }),
  keyStatus: () => invoke<Record<string, boolean>>("key_status"),
  setKey: (name: string, value: string) => invoke<void>("set_key", { name, value }),
  testKey: (name: string) => invoke<string>("test_key", { name }),
  devices: () => invoke<Devices>("audio_devices"),
  cliStatus: () => invoke<CliStatus[]>("cli_status"),
  cliLogin: (provider: string) => invoke<string>("cli_login", { provider }),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  obsidianStatus: () => invoke<MemoryStatus>("obsidian_status"),
  newToken: () => invoke<Settings>("new_token"),
  dataDir: () => invoke<string>("data_dir"),
  diagWindows: () => invoke<string[]>("diag_windows"),
  diagCapture: (seconds: number) => invoke<string>("diag_capture", { seconds }),
  pillResize: (width: number, height: number) => invoke<void>("pill_resize", { width, height }),
  pillHide: () => invoke<void>("pill_hide"),
  liveState: () => invoke<LiveState>("live_state"),
  liveStart: () => invoke<void>("live_start"),
  liveStop: () => invoke<void>("live_stop"),
  liveFit: (height: number) => invoke<void>("live_fit", { height }),
  liveShow: () => invoke<void>("live_show"),
  openMain: (id?: string) => invoke<void>("open_main", { id: id ?? null }),
};

/** No macOS a janela usa os botões nativos e os textos falam do Mac. */
export const IS_MAC = /Mac/i.test(navigator.userAgent);
/** "Windows" ou "Mac", para os textos. */
export const OS = IS_MAC ? "Mac" : "Windows";

export function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (e) => cb(e.payload));
}

// ── Formatação ───────────────────────────────────────────────────────────────

export const PLATFORMS: Record<string, { label: string; color: string }> = {
  meet: { label: "Google Meet", color: "#1e8e3e" },
  teams: { label: "Teams", color: "#6264a7" },
  zoom: { label: "Zoom", color: "#2d8cff" },
  whatsapp: { label: "WhatsApp", color: "#1fae53" },
  discord: { label: "Discord", color: "#5865f2" },
  slack: { label: "Slack", color: "#e01e5a" },
  manual: { label: "Manual", color: "#7a7f96" },
  api: { label: "Integração", color: "#b4691f" },
};

export function platform(p: string) {
  return PLATFORMS[p] ?? PLATFORMS.manual;
}

export function clock(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${String(m).padStart(2, "0")}:${ss}`;
}

export function duration(secs: number): string {
  if (secs >= 3600) return `${Math.floor(secs / 3600)}h${String(Math.floor((secs % 3600) / 60)).padStart(2, "0")}`;
  return `${Math.max(1, Math.round(secs / 60))} min`;
}

export function esc(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

export const STATUS_LABEL: Record<string, string> = {
  recording: "Gravando",
  naming: "Sem título",
  transcribing: "Transcrevendo",
  reviewing: "Revisando",
  writing: "Escrevendo a ata",
  done: "Pronta",
  error: "Erro",
};
