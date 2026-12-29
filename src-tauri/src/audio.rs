//! Captura: o microfone (você) e o som do PC (os outros da chamada, via
//! loopback do WASAPI no Windows ou o "process tap" do Core Audio no macOS) em duas faixas WAV 16 kHz mono, gravadas em tempo
//! real. Faixas separadas deixam a transcrição saber quem falou e tirar o eco.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

/// Taxa de tudo que é gravado (o que o reconhecimento de voz quer).
pub const RATE: u32 = 16_000;

// ── Reamostragem ─────────────────────────────────────────────────────────────

/// Mono f32 em qualquer taxa → mono f32 em `RATE` (média, um passa-baixa leve).
pub struct Decimator {
    step: f64,
    phase: f64,
    acc: f32,
    count: u32,
}

impl Decimator {
    pub fn new(from_rate: u32) -> Self {
        Self { step: f64::from(from_rate) / f64::from(RATE), phase: 0.0, acc: 0.0, count: 0 }
    }

    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        for &s in input {
            self.acc += s;
            self.count += 1;
            self.phase += 1.0;
            while self.phase >= self.step {
                out.push(self.acc / self.count.max(1) as f32);
                self.phase -= self.step;
                if self.phase >= self.step {
                    continue;
                }
                self.acc = 0.0;
                self.count = 0;
            }
        }
    }
}

pub fn to_i16(src: &[f32], n: usize) -> Vec<i16> {
    (0..n).map(|i| (src.get(i).copied().unwrap_or(0.0).clamp(-1.0, 1.0) * 32767.0) as i16).collect()
}

// ── WAV ──────────────────────────────────────────────────────────────────────

pub fn wav_header(samples: u32) -> [u8; 44] {
    let data = samples * 2;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&1u16.to_le_bytes());
    h[24..28].copy_from_slice(&RATE.to_le_bytes());
    h[28..32].copy_from_slice(&(RATE * 2).to_le_bytes());
    h[32..34].copy_from_slice(&2u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

/// Um WAV 16 kHz mono sendo escrito; o cabeçalho é atualizado de tempos em
/// tempos, então um travamento perde no máximo alguns segundos.
pub struct WavWriter {
    file: std::fs::File,
    pub samples: u32,
    since_header: u32,
}

impl WavWriter {
    pub fn create(path: &Path) -> Result<Self, String> {
        let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        file.write_all(&wav_header(0)).map_err(|e| e.to_string())?;
        Ok(Self { file, samples: 0, since_header: 0 })
    }

    pub fn write(&mut self, s: &[i16]) -> Result<(), String> {
        let bytes: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.file.write_all(&bytes).map_err(|e| e.to_string())?;
        self.samples += s.len() as u32;
        self.since_header += s.len() as u32;
        if self.since_header >= RATE * 5 {
            self.since_header = 0;
            self.header()?;
        }
        Ok(())
    }

    fn header(&mut self) -> Result<(), String> {
        self.file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        self.file.write_all(&wav_header(self.samples)).map_err(|e| e.to_string())?;
        self.file.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn finish(mut self) -> Result<u32, String> {
        self.header()?;
        Ok(self.samples)
    }
}

/// Conserta o cabeçalho de um WAV cortado por um travamento (pelo tamanho do arquivo).
pub fn repair(path: &Path) -> Option<u32> {
    let len = std::fs::metadata(path).ok()?.len();
    let samples = (len.saturating_sub(44) / 2) as u32;
    let mut f = std::fs::OpenOptions::new().write(true).open(path).ok()?;
    f.write_all(&wav_header(samples)).ok()?;
    Some(samples)
}

/// Quantas amostras um WAV nosso tem.
pub fn samples_in(path: &Path) -> u32 {
    std::fs::metadata(path).map(|m| (m.len().saturating_sub(44) / 2) as u32).unwrap_or(0)
}

/// `n` amostras a partir de `start` (o que faltar no fim vem como silêncio).
pub fn read_range(path: &Path, start: u32, n: u32) -> Vec<i16> {
    let mut out = vec![0i16; n as usize];
    let Ok(mut f) = std::fs::File::open(path) else { return out };
    if f.seek(SeekFrom::Start(44 + u64::from(start) * 2)).is_err() {
        return out;
    }
    let mut buf = vec![0u8; n as usize * 2];
    let mut got = 0;
    while got < buf.len() {
        match f.read(&mut buf[got..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => got += k,
        }
    }
    for (i, c) in buf[..got - got % 2].chunks_exact(2).enumerate() {
        out[i] = i16::from_le_bytes([c[0], c[1]]);
    }
    out
}

/// Um WAV em memória (cabeçalho + amostras).
pub fn wav_bytes(s: &[i16]) -> Vec<u8> {
    let mut out = wav_header(s.len() as u32).to_vec();
    out.reserve(s.len() * 2);
    for v in s {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

pub fn rms(s: &[i16]) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    (s.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
}

/// Abaixo disso (RMS de 16 bits) um trecho não tem fala que valha mandar.
pub const SILENT_RMS: f64 = 90.0;

/// Ganho que leva o pico de uma faixa (ignorando 0,1 % de estalos) a ~90 %, no máximo 8×.
pub fn gain_for(path: &Path) -> f32 {
    let total = samples_in(path);
    let mut mags: Vec<u16> = Vec::new();
    let mut pos = 0;
    // Uma amostra a cada 4 basta para achar o pico.
    while pos < total {
        let n = (RATE * 60).min(total - pos);
        let chunk = read_range(path, pos, n);
        mags.extend(chunk.iter().step_by(4).map(|v| v.unsigned_abs()));
        pos += n;
    }
    if mags.is_empty() {
        return 1.0;
    }
    let k = (mags.len() * 999 / 1000).min(mags.len() - 1);
    let (_, peak, _) = mags.select_nth_unstable(k);
    let peak = f32::from((*peak).max(1));
    (0.9 * 32767.0 / peak).clamp(1.0, 8.0)
}

/// Mistura as duas faixas num só WAV (cada uma normalizada), em pedaços, sem
/// carregar a reunião inteira na memória.
pub fn mix_to(mic: &Path, pc: &Path, out: &Path) -> Result<u32, String> {
    let (gm, gp) = (if mic.exists() { gain_for(mic) } else { 1.0 }, if pc.exists() { gain_for(pc) } else { 1.0 });
    let total = samples_in(mic).max(samples_in(pc));
    let mut w = WavWriter::create(out)?;
    let mut pos = 0;
    while pos < total {
        let n = (RATE * 30).min(total - pos);
        let a = read_range(mic, pos, n);
        let b = read_range(pc, pos, n);
        let mixed: Vec<i16> = a
            .iter()
            .zip(&b)
            .map(|(x, y)| (f32::from(*x) * gm * 0.7 + f32::from(*y) * gp * 0.7).clamp(-32767.0, 32767.0) as i16)
            .collect();
        w.write(&mixed)?;
        pos += n;
    }
    w.finish()
}

/// Energia de uma faixa em janelas de 100 ms (para saber quem falou quando).
pub fn envelope(path: &Path) -> Vec<f32> {
    let total = samples_in(path);
    let win = RATE / 10;
    let mut out = Vec::with_capacity((total / win + 1) as usize);
    let mut pos = 0;
    while pos < total {
        let n = (RATE * 60).min(total - pos);
        let chunk = read_range(path, pos, n);
        for w in chunk.chunks(win as usize) {
            out.push(rms(w) as f32);
        }
        pos += n;
    }
    out
}

// ── Dispositivos ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct Devices {
    pub inputs: Vec<String>,
    pub default_input: String,
    pub default_output: String,
}

pub fn devices() -> Devices {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let inputs = host.input_devices().map(|it| it.filter_map(|d| d.name().ok()).collect()).unwrap_or_default();
    Devices {
        inputs,
        default_input: host.default_input_device().and_then(|d| d.name().ok()).unwrap_or_default(),
        default_output: host.default_output_device().and_then(|d| d.name().ok()).unwrap_or_default(),
    }
}

fn pick_mic(host: &cpal::Host, wanted: &str) -> Option<cpal::Device> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let wanted = wanted.trim().to_lowercase();
    if !wanted.is_empty() {
        if let Ok(mut it) = host.input_devices() {
            if let Some(d) = it.find(|d| d.name().map(|n| n.to_lowercase() == wanted).unwrap_or(false)) {
                return Some(d);
            }
        }
    }
    host.default_input_device()
}

// ── Captura ──────────────────────────────────────────────────────────────────

pub(crate) type Shared = Arc<Mutex<Vec<f32>>>;

/// Abre um fluxo de captura (um microfone, ou uma saída = loopback do que o
/// PC toca); as amostras mono 16 kHz vão para `buf`.
pub(crate) fn open_capture(device: &cpal::Device, buf: Shared, output: bool) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let supported = if output { device.default_output_config() } else { device.default_input_config() }.map_err(|e| e.to_string())?;
    let channels = supported.channels().max(1) as usize;
    let config: cpal::StreamConfig = supported.clone().into();
    let mut dec = Decimator::new(supported.sample_rate().0);
    let mut push = move |mono: Vec<f32>| {
        let mut out = Vec::with_capacity(mono.len() / 2 + 1);
        dec.push(&mono, &mut out);
        if let Ok(mut b) = buf.lock() {
            b.extend_from_slice(&out);
        }
    };
    let err = |e| crate::log(format!("captura: {e}"));
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &config,
            move |data: &[f32], _| push(data.chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect()),
            err,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config,
            move |data: &[i16], _| push(data.chunks(channels).map(|f| f.iter().map(|s| f32::from(*s) / 32768.0).sum::<f32>() / channels as f32).collect()),
            err,
            None,
        ),
        cpal::SampleFormat::I32 => device.build_input_stream(
            &config,
            move |data: &[i32], _| push(data.chunks(channels).map(|f| f.iter().map(|s| *s as f32 / 2_147_483_648.0).sum::<f32>() / channels as f32).collect()),
            err,
            None,
        ),
        other => return Err(format!("Formato de áudio não suportado: {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// Controle de uma gravação em andamento.
pub struct Control {
    pub stop: AtomicBool,
    pub paused: AtomicBool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Level {
    pub mic: f32,
    pub pc: f32,
}

pub struct Recorded {
    pub samples: u32,
    pub sources: String,
}

pub fn mic_path(dir: &Path) -> PathBuf {
    dir.join("voce.wav")
}

pub fn pc_path(dir: &Path) -> PathBuf {
    dir.join("outros.wav")
}

pub fn mix_path(dir: &Path) -> PathBuf {
    dir.join("audio.wav")
}

/// A thread de gravação: captura, alinha as duas fontes em tempo real e
/// escreve as faixas até `ctl.stop`. `level` recebe o volume a cada 100 ms.
pub fn record(dir: PathBuf, mic_name: String, ctl: Arc<Control>, mut level: impl FnMut(Level)) -> Result<Recorded, String> {
    #[cfg(not(target_os = "macos"))]
    use cpal::traits::HostTrait;
    let host = cpal::default_host();
    let mic_buf: Shared = Arc::new(Mutex::new(Vec::new()));
    let pc_buf: Shared = Arc::new(Mutex::new(Vec::new()));
    let mic = pick_mic(&host, &mic_name).and_then(|d| open_capture(&d, mic_buf.clone(), false).map_err(|e| crate::log(format!("microfone: {e}"))).ok());
    #[cfg(not(target_os = "macos"))]
    let pc = host.default_output_device().and_then(|d| open_capture(&d, pc_buf.clone(), true).map_err(|e| crate::log(format!("som do PC: {e}"))).ok());
    // No Mac o cpal não grava o que o sistema toca: o ajudante nativo faz isso.
    #[cfg(target_os = "macos")]
    let pc = crate::macos::capture_system(pc_buf.clone()).map_err(|e| crate::log(format!("som do Mac: {e}"))).ok();
    let sources = match (mic.is_some(), pc.is_some()) {
        (true, true) => "microfone + som do PC",
        (true, false) => "só o microfone",
        (false, true) => "só o som do PC",
        (false, false) => return Err("Não consegui abrir o microfone nem o som do PC.".into()),
    }
    .to_string();

    let mut mic_w = WavWriter::create(&mic_path(&dir))?;
    let mut pc_w = WavWriter::create(&pc_path(&dir))?;
    let mut last = Instant::now();
    let mut active = Duration::ZERO;
    let mut written: u64 = 0;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let now = Instant::now();
        let paused = ctl.paused.load(Ordering::SeqCst);
        if !paused {
            active += now - last;
        }
        last = now;
        let stopping = ctl.stop.load(Ordering::SeqCst);
        let want = ((active.as_secs_f64() * f64::from(RATE)) as u64).saturating_sub(written) as usize;
        let take = |b: &Shared, want: usize| -> Vec<f32> {
            let mut g = b.lock().unwrap_or_else(|e| e.into_inner());
            if paused {
                g.clear();
                return Vec::new();
            }
            // Uma fonte adiantada (ou que travou): no máximo 1 s esperando.
            let max = want + RATE as usize;
            if g.len() > max {
                let extra = g.len() - max;
                g.drain(..extra);
            }
            let n = want.min(g.len());
            g.drain(..n).collect()
        };
        let a = take(&mic_buf, want);
        let b = take(&pc_buf, want);
        let peak = |v: &[f32]| v.iter().fold(0f32, |p, x| p.max(x.abs()));
        level(Level { mic: if paused { 0.0 } else { peak(&a) }, pc: if paused { 0.0 } else { peak(&b) } });
        if want > 0 && !paused {
            mic_w.write(&to_i16(&a, want))?;
            pc_w.write(&to_i16(&b, want))?;
            written += want as u64;
        }
        if stopping {
            break;
        }
    }
    drop(mic);
    drop(pc);
    let samples = mic_w.finish()?;
    pc_w.finish()?;
    crate::log(format!("gravação: {sources}, {:.0} s", f64::from(samples) / f64::from(RATE)));
    Ok(Recorded { samples, sources })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_48k_to_16k() {
        let mut d = Decimator::new(48_000);
        let mut out = Vec::new();
        d.push(&vec![0.5; 48_000], &mut out);
        assert!((out.len() as i64 - 16_000).abs() <= 1);
        assert!((out[100] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn writes_reads_and_mixes_wav() {
        let dir = std::env::temp_dir().join(format!("escriba-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut w = WavWriter::create(&mic_path(&dir)).unwrap();
        w.write(&vec![1000; 16_000]).unwrap();
        assert_eq!(w.finish().unwrap(), 16_000);
        let mut w = WavWriter::create(&pc_path(&dir)).unwrap();
        w.write(&vec![-500; 8_000]).unwrap();
        w.finish().unwrap();
        assert_eq!(samples_in(&mic_path(&dir)), 16_000);
        assert_eq!(read_range(&pc_path(&dir), 7_999, 2), vec![-500, 0]);
        assert_eq!(mix_to(&mic_path(&dir), &pc_path(&dir), &mix_path(&dir)).unwrap(), 16_000);
        assert_eq!(envelope(&mic_path(&dir)).len(), 10);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
