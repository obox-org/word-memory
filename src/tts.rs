//! Offline Local Speech Synthesis Engine (`2 + 1` Strategy):
//!   - Scheme 2 (`os_tts`): Auto-detected OS native offline TTS
//!       * Windows: Built-in SAPI5 (`System.Speech` / `SAPI.SpVoice` COM) -> PCM WAV
//!       * Linux:   Installed offline CLI (`espeak-ng` / `espeak` / `pico2wave` / `flite`) -> PCM WAV
//!   - Scheme 1 (`ipa_synth`): Zero-dependency pure-Rust Local IPA Phonetic Formant Synthesizer
//!       * Parses IPA transcriptions (e.g., `/ˈæp.əl/`) directly into formant/fricative/plosive frames
//!       * Falls back to SQLite dictionary IPA lookup + English G2P rules for full example sentences
//!       * Outputs clean 22.05 kHz 16-bit mono PCM WAV in <2ms on every platform

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

const SAMPLE_RATE: f64 = 22050.0;
const SAMPLE_RATE_U32: u32 = 22050;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsTtsProbe {
    pub available: bool,
    pub backend: String,
    pub engine_label: String,
    pub voices: Vec<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechEngineInfo {
    pub configured_mode: String,
    pub effective_engine: String,
    pub effective_label: String,
    pub os_tts_available: bool,
    pub os_tts_backend: String,
    pub os_tts_label: String,
    pub os_tts_voices: Vec<String>,
    pub status_text: String,
}

#[derive(Debug, Clone)]
pub struct SynthesizedAudio {
    pub wav_bytes: Vec<u8>,
    pub engine: String,       // "os_tts" | "ipa_synth"
    pub engine_label: String, // Human-readable Chinese label
    pub fallback_used: bool,
    pub cached: bool,
}

pub fn normalize_engine_mode(raw: &str) -> String {
    match raw.trim() {
        "os_tts" => "os_tts".to_string(),
        "ipa_synth" => "ipa_synth".to_string(),
        _ => "auto".to_string(),
    }
}

pub fn detect_os_tts() -> &'static OsTtsProbe {
    static CACHED: OnceLock<OsTtsProbe> = OnceLock::new();
    CACHED.get_or_init(probe_os_tts_uncached)
}

pub fn build_engine_info(configured_mode: &str) -> SpeechEngineInfo {
    let mode = normalize_engine_mode(configured_mode);
    let probe = detect_os_tts();

    let (effective_engine, effective_label) = match mode.as_str() {
        "ipa_synth" => (
            "ipa_synth".to_string(),
            "方案1：本地 IPA 音标合成".to_string(),
        ),
        "os_tts" | "auto" => {
            if probe.available {
                (
                    "os_tts".to_string(),
                    format!("方案2：{}", probe.engine_label),
                )
            } else {
                (
                    "ipa_synth".to_string(),
                    "方案1：本地 IPA 音标合成（自动兜底）".to_string(),
                )
            }
        }
        _ => (
            "ipa_synth".to_string(),
            "方案1：本地 IPA 音标合成".to_string(),
        ),
    };

    let status_text = match mode.as_str() {
        "ipa_synth" => {
            if probe.available {
                format!(
                    "当前生效：方案1（纯本地 IPA 音标合成） · 已检测到本机方案2可用：{}",
                    probe.detail
                )
            } else {
                format!(
                    "当前生效：方案1（纯本地 IPA 音标合成） · 本机未检测到方案2（{}）",
                    probe.detail
                )
            }
        }
        "os_tts" => {
            if probe.available {
                format!(
                    "已检测到方案2：{} · 当前生效：方案2（系统离线语音，失败时自动兜底方案1）",
                    probe.detail
                )
            } else {
                format!(
                    "未检测到方案2（{}） · 当前已自动兜底为：方案1（本地 IPA 音标合成）",
                    probe.detail
                )
            }
        }
        _ => {
            if probe.available {
                format!(
                    "自动检测通过 · 方案2可用：{} · 当前优先使用方案2（失败时自动回退方案1）",
                    probe.detail
                )
            } else {
                format!(
                    "自动检测完成 · 本机未检测到方案2（{}） · 当前自动使用方案1（本地 IPA 音标合成）",
                    probe.detail
                )
            }
        }
    };

    SpeechEngineInfo {
        configured_mode: mode,
        effective_engine,
        effective_label,
        os_tts_available: probe.available,
        os_tts_backend: probe.backend.clone(),
        os_tts_label: probe.engine_label.clone(),
        os_tts_voices: probe.voices.clone(),
        status_text,
    }
}

/// Sanitize text for offline speech synthesis (strips control chars, limits length).
pub fn sanitize_speech_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(400));
    let mut last_space = true;
    for ch in raw.chars() {
        if out.chars().count() >= 360 {
            break;
        }
        if ch.is_control() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
            continue;
        }
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
            continue;
        }
        out.push(ch);
        last_space = false;
    }
    out.trim().to_string()
}

pub fn synthesize_local_speech<F>(
    raw_text: &str,
    phonetic_hint: Option<&str>,
    accent: &str,
    configured_mode: &str,
    cache_dir: &Path,
    word_ipa_lookup: F,
) -> Result<SynthesizedAudio, String>
where
    F: Fn(&str) -> Option<String>,
{
    let text = sanitize_speech_text(raw_text);
    if text.is_empty() {
        return Err("Empty text".to_string());
    }
    let clean_accent = if accent == "uk" || accent == "gb" {
        "uk"
    } else {
        "us"
    };
    let mode = normalize_engine_mode(configured_mode);
    let probe = detect_os_tts();

    // Leading warm-up buffer (340ms) wakes Windows WASAPI / Bluetooth / USB DACs before syllable 1,
    // and trailing buffer (220ms) prevents final-consonant clipping when the audio stream closes.
    const AUDIO_LEAD_PAD_MS: u32 = 400;
    const AUDIO_TAIL_PAD_MS: u32 = 240;

    // Scheme 2 (OS Native Offline TTS) when mode is "auto" or "os_tts" AND probe says available
    if mode != "ipa_synth" && probe.available {
        let cache_key = format!(
            "os4_{}_{}_{:016x}.wav",
            probe.backend,
            clean_accent,
            fnv1a_64(text.as_bytes())
        );
        let cache_path = cache_dir.join(&cache_key);
        if let Ok(bytes) = fs::read(&cache_path) {
            if is_valid_wav(&bytes) {
                return Ok(SynthesizedAudio {
                    wav_bytes: bytes,
                    engine: "os_tts".to_string(),
                    engine_label: format!("方案2：{}", probe.engine_label),
                    fallback_used: false,
                    cached: true,
                });
            }
        }

        if let Ok(raw_wav) = synthesize_os_tts_wav(&probe.backend, &text, clean_accent) {
            if is_valid_wav(&raw_wav) {
                let wav_bytes = pad_pcm_wav(&raw_wav, AUDIO_LEAD_PAD_MS, AUDIO_TAIL_PAD_MS);
                if fs::create_dir_all(cache_dir).is_ok() {
                    let _ = fs::write(&cache_path, &wav_bytes);
                    prune_wav_cache(cache_dir, 400);
                }
                return Ok(SynthesizedAudio {
                    wav_bytes,
                    engine: "os_tts".to_string(),
                    engine_label: format!("方案2：{}", probe.engine_label),
                    fallback_used: false,
                    cached: false,
                });
            }
        }
        // If Scheme 2 unexpectedly failed at runtime, fall through seamlessly to Scheme 1!
    }

    // Scheme 1: Pure-Rust Local IPA Phonetic Formant Synthesizer (always succeeds offline!)
    let fallback_used = mode != "ipa_synth";
    let raw_ipa_wav = synthesize_ipa_wav(&text, phonetic_hint, clean_accent, word_ipa_lookup);
    let wav_bytes = pad_pcm_wav(&raw_ipa_wav, AUDIO_LEAD_PAD_MS, AUDIO_TAIL_PAD_MS);
    Ok(SynthesizedAudio {
        wav_bytes,
        engine: "ipa_synth".to_string(),
        engine_label: if fallback_used {
            "方案1：本地 IPA 音标合成（自动兜底）".to_string()
        } else {
            "方案1：本地 IPA 音标合成".to_string()
        },
        fallback_used,
        cached: false,
    })
}

// ============================================================================
// Scheme 2: OS Native Offline TTS Probe & Synthesis (Windows SAPI / Linux CLI)
// ============================================================================

#[cfg(target_os = "windows")]
mod win_audio {
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};

    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;

    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundA(psz_sound: *const u8, hmod: *mut c_void, fdw_sound: u32) -> i32;
    }

    fn active_buffer() -> &'static Mutex<Vec<u8>> {
        static BUF: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();
        BUF.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub fn play_wav_bytes(wav: &[u8]) -> bool {
        if wav.len() <= 44 {
            return false;
        }
        let Ok(mut guard) = active_buffer().lock() else {
            return false;
        };
        if !guard.is_empty() {
            unsafe {
                PlaySoundA(std::ptr::null(), std::ptr::null_mut(), 0);
            }
            guard.clear();
        }
        guard.extend_from_slice(wav);
        let ok = unsafe {
            PlaySoundA(
                guard.as_ptr(),
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            ) != 0
        };
        if !ok {
            guard.clear();
        }
        ok
    }

    pub fn stop() {
        if let Ok(mut guard) = active_buffer().lock() {
            unsafe {
                PlaySoundA(std::ptr::null(), std::ptr::null_mut(), 0);
            }
            guard.clear();
        }
    }
}

/// Play a verified PCM WAV directly via OS native audio mixer on Windows (bypasses browser/iframe audio quirks).
pub fn play_wav_natively(wav_bytes: &[u8]) -> bool {
    if !is_valid_wav(wav_bytes) {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        return win_audio::play_wav_bytes(wav_bytes);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = wav_bytes;
        false
    }
}

/// Stop any active native OS audio playback.
pub fn stop_native_playback() {
    #[cfg(target_os = "windows")]
    {
        win_audio::stop();
    }
}

#[cfg(target_os = "windows")]
fn encode_powershell_utf16le_base64(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    encode_base64(&bytes)
}

#[cfg(target_os = "windows")]
fn hidden_powershell_cmd() -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-ExecutionPolicy",
        "Bypass",
    ]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(target_os = "windows")]
fn probe_os_tts_uncached() -> OsTtsProbe {
    let script = r#"$ErrorActionPreference = 'Stop'
$voices = @()
try {
  Add-Type -AssemblyName System.Speech
  $s = New-Object System.Speech.Synthesis.SpeechSynthesizer
  foreach ($v in $s.GetInstalledVoices()) {
    if ($v.Enabled) {
      $voices += ($v.VoiceInfo.Name + '|' + $v.VoiceInfo.Culture.Name)
    }
  }
  $s.Dispose()
} catch {
  try {
    $sp = New-Object -ComObject SAPI.SpVoice
    foreach ($t in $sp.GetVoices()) {
      $voices += ($t.GetDescription() + '|sapi')
    }
  } catch {}
}
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$voices -join [Environment]::NewLine"#;

    let mut cmd = hidden_powershell_cmd();
    cmd.arg("-EncodedCommand")
        .arg(encode_powershell_utf16le_base64(script));
    if let Ok(output) = cmd.output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let mut all_voices: Vec<String> = Vec::new();
            let mut en_voices: Vec<String> = Vec::new();
            for line in stdout.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let mut parts = trimmed.splitn(2, '|');
                let name = parts.next().unwrap_or("").trim();
                let culture = parts.next().unwrap_or("").trim().to_ascii_lowercase();
                if name.is_empty() {
                    continue;
                }
                if !all_voices.iter().any(|x| x == name) {
                    all_voices.push(name.to_string());
                }
                let lower_name = name.to_ascii_lowercase();
                if culture.starts_with("en")
                    || lower_name.contains("english")
                    || lower_name.contains("david")
                    || lower_name.contains("zira")
                    || lower_name.contains("mark")
                    || lower_name.contains("hazel")
                    || lower_name.contains("george")
                    || lower_name.contains("susan")
                {
                    if !en_voices.iter().any(|x| x == name) {
                        en_voices.push(name.to_string());
                    }
                }
            }
            let picked = if !en_voices.is_empty() {
                en_voices
            } else {
                all_voices
            };
            if !picked.is_empty() {
                let preview = picked
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("、");
                return OsTtsProbe {
                    available: true,
                    backend: "win_sapi".to_string(),
                    engine_label: "Windows 系统离线语音 (SAPI)".to_string(),
                    voices: picked,
                    detail: format!("Windows SAPI 离线语音（{preview}）"),
                };
            }
        }
    }
    OsTtsProbe {
        available: false,
        backend: "none".to_string(),
        engine_label: "未检测到系统离线语音".to_string(),
        voices: Vec::new(),
        detail: "Windows 未安装可用 SAPI 语音包".to_string(),
    }
}

#[cfg(target_os = "windows")]
fn synthesize_os_tts_wav(_backend: &str, text: &str, accent: &str) -> Result<Vec<u8>, String> {
    let out_path = unique_temp_wav_path();
    let out_str = out_path.to_string_lossy().to_string();

    // Text and output path are passed strictly via environment variables; script via UTF-16LE -EncodedCommand
    let script = r#"$ErrorActionPreference = 'Stop'
$text = $env:OBOX_TTS_TEXT
$accent = $env:OBOX_TTS_ACCENT
$outPath = $env:OBOX_TTS_OUT
if ([string]::IsNullOrWhiteSpace($text) -or [string]::IsNullOrWhiteSpace($outPath)) { exit 2 }
$done = $false
try {
  Add-Type -AssemblyName System.Speech
  $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
  $targetCulture = if ($accent -eq 'uk') { 'en-GB' } else { 'en-US' }
  $installed = @($synth.GetInstalledVoices() | Where-Object { $_.Enabled })
  $picked = $installed | Where-Object { $_.VoiceInfo.Culture.Name -ieq $targetCulture } | Select-Object -First 1
  if (-not $picked) {
    $picked = $installed | Where-Object { $_.VoiceInfo.Culture.Name -like 'en-*' } | Select-Object -First 1
  }
  if ($picked) {
    $synth.SelectVoice($picked.VoiceInfo.Name)
  }
  $synth.Rate = -1
  $synth.Volume = 100
  $fmt = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(
    22050,
    [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen,
    [System.Speech.AudioFormat.AudioChannel]::Mono
  )
  $synth.SetOutputToWaveFile($outPath, $fmt)
  try {
    $pb = New-Object System.Speech.Synthesis.PromptBuilder
    $pb.AppendBreak([System.TimeSpan]::FromMilliseconds(140))
    $pb.AppendText($text)
    $pb.AppendBreak([System.TimeSpan]::FromMilliseconds(120))
    $synth.Speak($pb)
  } catch {
    $synth.Speak($text)
  }
  $synth.SetOutputToNull()
  $synth.Dispose()
  $done = $true
} catch {
  $done = $false
}
if (-not $done) {
  $voice = New-Object -ComObject SAPI.SpVoice
  $stream = New-Object -ComObject SAPI.SpFileStream
  $format = New-Object -ComObject SAPI.SpAudioFormat
  $format.Type = 22
  $stream.Format = $format
  $stream.Open($outPath, 3, $false)
  $voice.AudioOutputStream = $stream
  $voice.Rate = -1
  $voice.Volume = 100
  try {
    $escaped = [System.Security.SecurityElement]::Escape($text)
    $null = $voice.Speak("<silence msec='120'/>" + $escaped + "<silence msec='120'/>", 8)
  } catch {
    $null = $voice.Speak($text, 0)
  }
  $stream.Close()
}"#;

    let mut cmd = hidden_powershell_cmd();
    cmd.env("OBOX_TTS_TEXT", text)
        .env("OBOX_TTS_ACCENT", accent)
        .env("OBOX_TTS_OUT", &out_str)
        .arg("-EncodedCommand")
        .arg(encode_powershell_utf16le_base64(script));

    let status = cmd.status().map_err(|e| format!("Windows SAPI spawn failed: {e}"));
    let result = match status {
        Ok(st) if st.success() => fs::read(&out_path).map_err(|e| e.to_string()),
        Ok(st) => Err(format!("Windows SAPI exited with {:?}", st.code())),
        Err(err) => Err(err),
    };
    let _ = fs::remove_file(&out_path);
    result
}

#[cfg(target_os = "linux")]
fn probe_os_tts_uncached() -> OsTtsProbe {
    let candidates: &[(&str, &str, &[&str])] = &[
        ("espeak-ng", "Linux 离线语音 (espeak-ng)", &["--version"]),
        ("pico2wave", "Linux 离线语音 (SVOX Pico)", &["--help"]),
        ("espeak", "Linux 离线语音 (espeak)", &["--version"]),
        ("flite", "Linux 离线语音 (Flite)", &["--version"]),
    ];

    for (bin, label, args) in candidates {
        if let Ok(out) = std::process::Command::new(bin).args(*args).output() {
            if out.status.success() || !out.stdout.is_empty() || !out.stderr.is_empty() {
                return OsTtsProbe {
                    available: true,
                    backend: (*bin).to_string(),
                    engine_label: (*label).to_string(),
                    voices: vec![format!("{bin} (en-US / en-GB)")],
                    detail: format!("{label}"),
                };
            }
        }
    }

    OsTtsProbe {
        available: false,
        backend: "none".to_string(),
        engine_label: "未检测到系统离线语音".to_string(),
        voices: Vec::new(),
        detail: "未安装 espeak-ng / pico2wave / flite".to_string(),
    }
}

#[cfg(target_os = "linux")]
fn synthesize_os_tts_wav(backend: &str, text: &str, accent: &str) -> Result<Vec<u8>, String> {
    let out_path = unique_temp_wav_path();
    let out_str = out_path.to_string_lossy().to_string();

    let status = match backend {
        "espeak-ng" | "espeak" => {
            let voice = if accent == "uk" { "en-gb" } else { "en-us" };
            std::process::Command::new(backend)
                .args(["-v", voice, "-s", "150", "-w", &out_str, "--", text])
                .status()
        }
        "pico2wave" => {
            let lang = if accent == "uk" { "en-GB" } else { "en-US" };
            std::process::Command::new("pico2wave")
                .args(["-l", lang, "-w", &out_str, "--", text])
                .status()
        }
        "flite" => std::process::Command::new("flite")
            .args(["-t", text, "-o", &out_str])
            .status(),
        _ => {
            let _ = fs::remove_file(&out_path);
            return Err("Unsupported Linux TTS backend".to_string());
        }
    };

    let result = match status {
        Ok(st) if st.success() => fs::read(&out_path).map_err(|e| e.to_string()),
        Ok(st) => Err(format!("{backend} exited with {:?}", st.code())),
        Err(e) => Err(format!("{backend} failed: {e}")),
    };
    let _ = fs::remove_file(&out_path);
    result
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn probe_os_tts_uncached() -> OsTtsProbe {
    OsTtsProbe {
        available: false,
        backend: "none".to_string(),
        engine_label: "未检测到系统离线语音".to_string(),
        voices: Vec::new(),
        detail: "当前平台默认使用本地 IPA 音标合成".to_string(),
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn synthesize_os_tts_wav(_backend: &str, _text: &str, _accent: &str) -> Result<Vec<u8>, String> {
    Err("OS TTS unavailable on this platform".to_string())
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn unique_temp_wav_path() -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    std::env::temp_dir().join(format!("obox_wm_tts_{pid}_{seq}.wav"))
}

// ============================================================================
// Scheme 1: Pure-Rust Local IPA Phonetic Formant Synthesizer (22.05kHz PCM WAV)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct PhonemeFrame {
    f1: f64,
    f2: f64,
    f3: f64,
    b1: f64,
    b2: f64,
    b3: f64,
    voiced: f64,      // 0.0..1.0 glottal amplitude
    noise_amp: f64,   // 0.0..1.0 fricative / aspiration noise
    noise_freq: f64,  // Hz center for fricative bandpass
    noise_q: f64,     // Q factor for fricative bandpass
    dur_ms: f64,      // frame duration in ms
    stress: f64,      // 0.0 = unstressed, 0.5 = secondary, 1.0 = primary
    is_pause: bool,
    is_plosive: bool,
}

impl PhonemeFrame {
    fn pause(dur_ms: f64) -> Self {
        Self {
            f1: 500.0,
            f2: 1500.0,
            f3: 2500.0,
            b1: 90.0,
            b2: 120.0,
            b3: 180.0,
            voiced: 0.0,
            noise_amp: 0.0,
            noise_freq: 2000.0,
            noise_q: 1.5,
            dur_ms,
            stress: 0.0,
            is_pause: true,
            is_plosive: false,
        }
    }

    fn vowel(f1: f64, f2: f64, f3: f64, dur_ms: f64, stress: f64) -> Self {
        Self {
            f1,
            f2,
            f3,
            b1: 70.0,
            b2: 110.0,
            b3: 170.0,
            voiced: 1.0,
            noise_amp: 0.015,
            noise_freq: 2200.0,
            noise_q: 1.2,
            dur_ms,
            stress,
            is_pause: false,
            is_plosive: false,
        }
    }

    fn sonorant(f1: f64, f2: f64, f3: f64, dur_ms: f64, voiced: f64, stress: f64) -> Self {
        Self {
            f1,
            f2,
            f3,
            b1: 110.0,
            b2: 160.0,
            b3: 240.0,
            voiced,
            noise_amp: 0.02,
            noise_freq: 2000.0,
            noise_q: 1.2,
            dur_ms,
            stress,
            is_pause: false,
            is_plosive: false,
        }
    }

    fn fricative(
        voiced: f64,
        noise_amp: f64,
        noise_freq: f64,
        noise_q: f64,
        dur_ms: f64,
        stress: f64,
    ) -> Self {
        Self {
            f1: 360.0,
            f2: 1650.0,
            f3: 2600.0,
            b1: 120.0,
            b2: 160.0,
            b3: 220.0,
            voiced,
            noise_amp,
            noise_freq,
            noise_q,
            dur_ms,
            stress,
            is_pause: false,
            is_plosive: false,
        }
    }

    fn plosive_burst(
        voiced: f64,
        noise_amp: f64,
        noise_freq: f64,
        f2_locus: f64,
        dur_ms: f64,
        stress: f64,
    ) -> Self {
        Self {
            f1: 300.0,
            f2: f2_locus,
            f3: 2500.0,
            b1: 140.0,
            b2: 180.0,
            b3: 260.0,
            voiced,
            noise_amp,
            noise_freq,
            noise_q: 1.6,
            dur_ms,
            stress,
            is_pause: false,
            is_plosive: true,
        }
    }
}

/// Convert an IPA transcription string into timed acoustic phoneme frames.
fn parse_ipa_to_frames(ipa: &str, accent: &str, out: &mut Vec<PhonemeFrame>) {
    let chars: Vec<char> = ipa
        .trim()
        .trim_matches(|c| c == '/' || c == '[' || c == ']')
        .chars()
        .collect();
    let is_uk = accent == "uk";
    let mut i = 0;
    let mut stress = 0.0_f64;

    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();

        // Stress & prosody markers
        match ch {
            'ˈ' | '\'' => {
                stress = 1.0;
                i += 1;
                continue;
            }
            'ˌ' => {
                stress = 0.5;
                i += 1;
                continue;
            }
            '.' | '·' | '-' | '‿' | '͡' | '̯' => {
                if ch == '.' || ch == '-' {
                    stress = 0.0;
                }
                i += 1;
                continue;
            }
            'ː' | ':' => {
                if let Some(last) = out.last_mut() {
                    if !last.is_pause {
                        last.dur_ms *= 1.42;
                    }
                }
                i += 1;
                continue;
            }
            ' ' | '\t' => {
                stress = 0.0;
                out.push(PhonemeFrame::pause(58.0));
                i += 1;
                continue;
            }
            ',' | ';' => {
                stress = 0.0;
                out.push(PhonemeFrame::pause(135.0));
                i += 1;
                continue;
            }
            '?' | '!' => {
                stress = 0.0;
                out.push(PhonemeFrame::pause(210.0));
                i += 1;
                continue;
            }
            _ => {}
        }

        // 2-char diphthongs & affricates
        if let Some(n) = next {
            match (ch, n) {
                ('e', 'ɪ') | ('e', 'i') => {
                    out.push(PhonemeFrame::vowel(500.0, 1950.0, 2600.0, 82.0, stress));
                    out.push(PhonemeFrame::vowel(350.0, 2220.0, 2850.0, 74.0, stress * 0.7));
                    stress = 0.0;
                    i += 2;
                    continue;
                }
                ('a', 'ɪ') | ('a', 'i') | ('ɑ', 'ɪ') => {
                    out.push(PhonemeFrame::vowel(760.0, 1250.0, 2500.0, 85.0, stress));
                    out.push(PhonemeFrame::vowel(380.0, 2150.0, 2800.0, 76.0, stress * 0.7));
                    stress = 0.0;
                    i += 2;
                    continue;
                }
                ('ɔ', 'ɪ') | ('o', 'ɪ') | ('ɔ', 'i') => {
                    out.push(PhonemeFrame::vowel(570.0, 880.0, 2450.0, 82.0, stress));
                    out.push(PhonemeFrame::vowel(380.0, 2150.0, 2800.0, 76.0, stress * 0.7));
                    stress = 0.0;
                    i += 2;
                    continue;
                }
                ('a', 'ʊ') | ('a', 'u') | ('ɑ', 'ʊ') => {
                    out.push(PhonemeFrame::vowel(760.0, 1280.0, 2500.0, 84.0, stress));
                    out.push(PhonemeFrame::vowel(420.0, 960.0, 2320.0, 76.0, stress * 0.7));
                    stress = 0.0;
                    i += 2;
                    continue;
                }
                ('o', 'ʊ') | ('ə', 'ʊ') | ('o', 'u') => {
                    let f1 = if is_uk { 500.0 } else { 490.0 };
                    let f2 = if is_uk { 1320.0 } else { 960.0 };
                    out.push(PhonemeFrame::vowel(f1, f2, 2450.0, 80.0, stress));
                    out.push(PhonemeFrame::vowel(390.0, 920.0, 2320.0, 74.0, stress * 0.7));
                    stress = 0.0;
                    i += 2;
                    continue;
                }
                ('ɪ', 'ə') | ('i', 'ə') => {
                    out.push(PhonemeFrame::vowel(390.0, 2050.0, 2700.0, 76.0, stress));
                    out.push(PhonemeFrame::vowel(520.0, 1480.0, 2480.0, 68.0, stress * 0.5));
                    stress = 0.0;
                    i += 2;
                    continue;
                }
                ('e', 'ə') | ('ɛ', 'ə') => {
                    out.push(PhonemeFrame::vowel(570.0, 1850.0, 2550.0, 78.0, stress));
                    out.push(PhonemeFrame::vowel(520.0, 1480.0, 2480.0, 68.0, stress * 0.5));
                    stress = 0.0;
                    i += 2;
                    continue;
                }
                ('ʊ', 'ə') | ('u', 'ə') => {
                    out.push(PhonemeFrame::vowel(430.0, 1020.0, 2320.0, 76.0, stress));
                    out.push(PhonemeFrame::vowel(520.0, 1480.0, 2480.0, 68.0, stress * 0.5));
                    stress = 0.0;
                    i += 2;
                    continue;
                }
                ('t', 'ʃ') => {
                    out.push(PhonemeFrame::pause(30.0));
                    out.push(PhonemeFrame::fricative(0.0, 0.72, 2850.0, 2.2, 74.0, stress));
                    i += 2;
                    continue;
                }
                ('d', 'ʒ') => {
                    out.push(PhonemeFrame::pause(22.0));
                    out.push(PhonemeFrame::fricative(0.55, 0.45, 2550.0, 2.0, 72.0, stress));
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        // Single IPA symbol mapping
        match ch {
            // Vowels
            'i' => {
                out.push(PhonemeFrame::vowel(285.0, 2300.0, 3000.0, 96.0, stress));
                stress = 0.0;
            }
            'ɪ' => {
                out.push(PhonemeFrame::vowel(410.0, 1980.0, 2650.0, 74.0, stress));
                stress = 0.0;
            }
            'e' | 'ɛ' => {
                out.push(PhonemeFrame::vowel(550.0, 1820.0, 2550.0, 82.0, stress));
                stress = 0.0;
            }
            'æ' => {
                let (f1, f2) = if is_uk { (710.0, 1620.0) } else { (690.0, 1740.0) };
                out.push(PhonemeFrame::vowel(f1, f2, 2480.0, 96.0, stress));
                stress = 0.0;
            }
            'ɑ' | 'a' => {
                out.push(PhonemeFrame::vowel(740.0, 1140.0, 2460.0, 96.0, stress));
                stress = 0.0;
            }
            'ɒ' => {
                out.push(PhonemeFrame::vowel(620.0, 940.0, 2420.0, 84.0, stress));
                stress = 0.0;
            }
            'ɔ' | 'o' => {
                out.push(PhonemeFrame::vowel(540.0, 860.0, 2420.0, 92.0, stress));
                stress = 0.0;
            }
            'ʊ' => {
                out.push(PhonemeFrame::vowel(440.0, 1060.0, 2340.0, 76.0, stress));
                stress = 0.0;
            }
            'u' => {
                out.push(PhonemeFrame::vowel(320.0, 900.0, 2280.0, 96.0, stress));
                stress = 0.0;
            }
            'ʌ' => {
                out.push(PhonemeFrame::vowel(630.0, 1260.0, 2460.0, 78.0, stress));
                stress = 0.0;
            }
            'ə' => {
                out.push(PhonemeFrame::vowel(510.0, 1480.0, 2480.0, 56.0, stress * 0.4));
                stress = 0.0;
            }
            'ɜ' | 'ɝ' | 'ɚ' => {
                let f3 = if is_uk { 2460.0 } else { 1720.0 };
                out.push(PhonemeFrame::vowel(490.0, 1360.0, f3, 98.0, stress));
                stress = 0.0;
            }

            // Nasals & Approximants
            'm' => out.push(PhonemeFrame::sonorant(270.0, 1050.0, 2250.0, 62.0, 0.72, stress)),
            'n' => out.push(PhonemeFrame::sonorant(290.0, 1620.0, 2520.0, 60.0, 0.72, stress)),
            'ŋ' => out.push(PhonemeFrame::sonorant(300.0, 1180.0, 2320.0, 66.0, 0.72, stress)),
            'l' => out.push(PhonemeFrame::sonorant(350.0, 1080.0, 2650.0, 58.0, 0.82, stress)),
            'r' | 'ɹ' => {
                out.push(PhonemeFrame::sonorant(420.0, 1280.0, 1680.0, 58.0, 0.84, stress));
            }
            'w' => out.push(PhonemeFrame::sonorant(310.0, 740.0, 2260.0, 58.0, 0.84, stress)),
            'j' | 'y' => out.push(PhonemeFrame::sonorant(290.0, 2220.0, 2950.0, 56.0, 0.84, stress)),

            // Fricatives
            's' => out.push(PhonemeFrame::fricative(0.0, 0.72, 5600.0, 2.4, 78.0, stress)),
            'z' => out.push(PhonemeFrame::fricative(0.55, 0.48, 5200.0, 2.2, 72.0, stress)),
            'ʃ' => out.push(PhonemeFrame::fricative(0.0, 0.70, 2750.0, 2.0, 82.0, stress)),
            'ʒ' => out.push(PhonemeFrame::fricative(0.55, 0.45, 2500.0, 1.9, 72.0, stress)),
            'f' => out.push(PhonemeFrame::fricative(0.0, 0.46, 4300.0, 1.3, 72.0, stress)),
            'v' => out.push(PhonemeFrame::fricative(0.58, 0.28, 3900.0, 1.3, 66.0, stress)),
            'θ' => out.push(PhonemeFrame::fricative(0.0, 0.38, 4500.0, 1.2, 72.0, stress)),
            'ð' => out.push(PhonemeFrame::fricative(0.60, 0.24, 3800.0, 1.2, 62.0, stress)),
            'h' => out.push(PhonemeFrame::fricative(0.0, 0.36, 1750.0, 0.9, 54.0, stress)),

            // Plosives (brief closure + release burst)
            'p' => {
                out.push(PhonemeFrame::pause(34.0));
                out.push(PhonemeFrame::plosive_burst(0.0, 0.56, 1200.0, 900.0, 26.0, stress));
            }
            'b' => {
                out.push(PhonemeFrame::pause(22.0));
                out.push(PhonemeFrame::plosive_burst(0.62, 0.24, 1100.0, 900.0, 28.0, stress));
            }
            't' => {
                out.push(PhonemeFrame::pause(32.0));
                out.push(PhonemeFrame::plosive_burst(0.0, 0.62, 3700.0, 1800.0, 28.0, stress));
            }
            'd' => {
                out.push(PhonemeFrame::pause(20.0));
                out.push(PhonemeFrame::plosive_burst(0.62, 0.26, 3300.0, 1800.0, 28.0, stress));
            }
            'k' => {
                out.push(PhonemeFrame::pause(34.0));
                out.push(PhonemeFrame::plosive_burst(0.0, 0.60, 2200.0, 2100.0, 30.0, stress));
            }
            'g' | 'ɡ' => {
                out.push(PhonemeFrame::pause(22.0));
                out.push(PhonemeFrame::plosive_burst(0.62, 0.26, 1950.0, 2100.0, 28.0, stress));
            }
            _ => {}
        }

        i += 1;
    }
}

/// Rule-based English Grapheme-to-Phoneme (G2P) fallback for words not found in SQLite.
fn english_word_to_ipa_rules(raw: &str) -> String {
    let w: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if w.is_empty() {
        return String::new();
    }

    // High-frequency irregular function words for cleaner example-sentence rhythm
    match w.as_str() {
        "the" => return "ðə".to_string(),
        "a" => return "ə".to_string(),
        "an" => return "æn".to_string(),
        "of" => return "əv".to_string(),
        "to" => return "tuː".to_string(),
        "in" => return "ɪn".to_string(),
        "is" => return "ɪz".to_string(),
        "are" => return "ɑːr".to_string(),
        "was" => return "wɒz".to_string(),
        "were" => return "wɜːr".to_string(),
        "have" => return "hæv".to_string(),
        "has" => return "hæz".to_string(),
        "you" => return "juː".to_string(),
        "your" => return "jɔːr".to_string(),
        "they" => return "ðeɪ".to_string(),
        "their" => return "ðeər".to_string(),
        "there" => return "ðeər".to_string(),
        "this" => return "ðɪs".to_string(),
        "that" => return "ðæt".to_string(),
        "with" => return "wɪð".to_string(),
        "from" => return "frɒm".to_string(),
        "one" => return "wʌn".to_string(),
        "two" => return "tuː".to_string(),
        "she" => return "ʃiː".to_string(),
        "he" => return "hiː".to_string(),
        "we" => return "wiː".to_string(),
        "what" => return "wɒt".to_string(),
        "where" => return "weər".to_string(),
        "who" => return "huː".to_string(),
        "why" => return "waɪ".to_string(),
        "how" => return "haʊ".to_string(),
        "would" => return "wʊd".to_string(),
        "could" => return "kʊd".to_string(),
        "should" => return "ʃʊd".to_string(),
        "people" => return "ˈpiːpəl".to_string(),
        "because" => return "bɪˈkɔːz".to_string(),
        "through" => return "θruː".to_string(),
        "thought" => return "θɔːt".to_string(),
        "know" => return "noʊ".to_string(),
        "write" => return "raɪt".to_string(),
        "right" => return "raɪt".to_string(),
        "light" => return "laɪt".to_string(),
        "night" => return "naɪt".to_string(),
        _ => {}
    }

    let bytes = w.as_bytes();
    let len = bytes.len();
    let mut out = String::from("ˈ");
    let mut i = 0;

    let starts_with_at = |idx: usize, pat: &str| -> bool {
        w.get(idx..).map(|s| s.starts_with(pat)).unwrap_or(false)
    };

    while i < len {
        if starts_with_at(i, "tion") {
            out.push_str("ʃən");
            i += 4;
            continue;
        }
        if starts_with_at(i, "sion") {
            out.push_str("ʒən");
            i += 4;
            continue;
        }
        if starts_with_at(i, "igh") {
            out.push_str("aɪ");
            i += 3;
            continue;
        }
        if starts_with_at(i, "tch") {
            out.push_str("tʃ");
            i += 3;
            continue;
        }
        if starts_with_at(i, "ing") && i + 3 == len {
            out.push_str("ɪŋ");
            i += 3;
            continue;
        }
        if starts_with_at(i, "sh") {
            out.push('ʃ');
            i += 2;
            continue;
        }
        if starts_with_at(i, "ch") {
            out.push_str("tʃ");
            i += 2;
            continue;
        }
        if starts_with_at(i, "th") {
            out.push('θ');
            i += 2;
            continue;
        }
        if starts_with_at(i, "ph") {
            out.push('f');
            i += 2;
            continue;
        }
        if starts_with_at(i, "ng") {
            out.push('ŋ');
            i += 2;
            continue;
        }
        if starts_with_at(i, "ck") {
            out.push('k');
            i += 2;
            continue;
        }
        if starts_with_at(i, "wh") {
            out.push('w');
            i += 2;
            continue;
        }
        if starts_with_at(i, "kn") && i == 0 {
            out.push('n');
            i += 2;
            continue;
        }
        if starts_with_at(i, "wr") && i == 0 {
            out.push('r');
            i += 2;
            continue;
        }
        if starts_with_at(i, "qu") {
            out.push_str("kw");
            i += 2;
            continue;
        }
        if starts_with_at(i, "ee") || starts_with_at(i, "ea") {
            out.push_str("iː");
            i += 2;
            continue;
        }
        if starts_with_at(i, "oo") {
            out.push_str("uː");
            i += 2;
            continue;
        }
        if starts_with_at(i, "ai") || starts_with_at(i, "ay") {
            out.push_str("eɪ");
            i += 2;
            continue;
        }
        if starts_with_at(i, "oi") || starts_with_at(i, "oy") {
            out.push_str("ɔɪ");
            i += 2;
            continue;
        }
        if starts_with_at(i, "ou") || starts_with_at(i, "ow") {
            out.push_str("aʊ");
            i += 2;
            continue;
        }
        if starts_with_at(i, "au") || starts_with_at(i, "aw") {
            out.push_str("ɔː");
            i += 2;
            continue;
        }
        if starts_with_at(i, "ar") {
            out.push_str("ɑːr");
            i += 2;
            continue;
        }
        if starts_with_at(i, "er") || starts_with_at(i, "ir") || starts_with_at(i, "ur") {
            out.push_str("ɜːr");
            i += 2;
            continue;
        }
        if starts_with_at(i, "or") {
            out.push_str("ɔːr");
            i += 2;
            continue;
        }

        // Silent trailing 'e' on multi-letter words
        if bytes[i] == b'e' && i + 1 == len && len > 2 {
            i += 1;
            continue;
        }

        // Skip doubled identical consonants
        if i + 1 < len && bytes[i] == bytes[i + 1] && !b"aeiou".contains(&bytes[i]) {
            i += 1;
            continue;
        }

        let silent_e_ahead = i + 2 < len && bytes[i + 2] == b'e' && i + 3 == len;
        let next_b = bytes.get(i + 1).copied();

        match bytes[i] {
            b'a' => out.push_str(if silent_e_ahead { "eɪ" } else { "æ" }),
            b'e' => out.push_str(if silent_e_ahead { "iː" } else { "ɛ" }),
            b'i' => out.push_str(if silent_e_ahead { "aɪ" } else { "ɪ" }),
            b'o' => out.push_str(if silent_e_ahead { "oʊ" } else { "ɒ" }),
            b'u' => out.push_str(if silent_e_ahead { "juː" } else { "ʌ" }),
            b'y' => out.push_str(if i == 0 { "j" } else { "i" }),
            b'c' => {
                if matches!(next_b, Some(b'e' | b'i' | b'y')) {
                    out.push('s');
                } else {
                    out.push('k');
                }
            }
            b'g' => {
                if matches!(next_b, Some(b'e' | b'i' | b'y')) {
                    out.push_str("dʒ");
                } else {
                    out.push('g');
                }
            }
            b'x' => out.push_str("ks"),
            b'b' | b'd' | b'f' | b'h' | b'k' | b'l' | b'm' | b'n' | b'p' | b'r' | b's' | b't'
            | b'v' | b'w' | b'z' => out.push(bytes[i] as char),
            b'j' => out.push_str("dʒ"),
            _ => {}
        }
        i += 1;
    }

    out
}

/// Build an IPA string for a single word or full English sentence, preferring exact
/// dictionary IPA from `phonetic_hint` or SQLite lookup before G2P rules.
fn resolve_text_to_ipa<F>(text: &str, phonetic_hint: Option<&str>, word_ipa_lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let trimmed_text = text.trim();
    if let Some(hint) = phonetic_hint {
        let clean_hint = hint.trim().trim_matches('/');
        if !clean_hint.is_empty() && !trimmed_text.contains(' ') {
            return clean_hint.to_string();
        }
    }

    let mut out = String::new();
    let mut token = String::new();

    let flush_token = |tok: &mut String, acc: &mut String, lookup: &F| {
        if tok.is_empty() {
            return;
        }
        let lower = tok.to_ascii_lowercase();
        let ipa = lookup(&lower)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| english_word_to_ipa_rules(&lower));
        if !ipa.is_empty() {
            if !acc.is_empty() && !acc.ends_with(' ') {
                acc.push(' ');
            }
            acc.push_str(ipa.trim().trim_matches('/'));
        }
        tok.clear();
    };

    for ch in trimmed_text.chars() {
        if ch.is_ascii_alphabetic() || ch == '\'' {
            token.push(ch);
        } else {
            flush_token(&mut token, &mut out, &word_ipa_lookup);
            match ch {
                ',' | ';' | ':' => out.push(','),
                '.' | '!' | '?' => out.push(ch),
                _ => {
                    if !out.is_empty() && !out.ends_with(' ') {
                        out.push(' ');
                    }
                }
            }
        }
    }
    flush_token(&mut token, &mut out, &word_ipa_lookup);
    out
}

#[derive(Default, Clone, Copy)]
struct BiquadState {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl BiquadState {
    /// Resonant bandpass biquad filter (constant peak gain)
    fn process_bandpass(&mut self, x: f64, freq: f64, bw: f64) -> f64 {
        let f = freq.clamp(80.0, SAMPLE_RATE * 0.44);
        let b = bw.clamp(35.0, 2800.0);
        let r = (-PI * b / SAMPLE_RATE).exp();
        let cos_w = (2.0 * PI * f / SAMPLE_RATE).cos();
        let a1 = -2.0 * r * cos_w;
        let a2 = r * r;
        let gain = (1.0 - r) * (1.0 - 2.0 * r * cos_w + r * r).sqrt().max(0.05);
        let y = gain * (x - self.x2) - a1 * self.y1 - a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = if y.is_finite() { y.clamp(-8.0, 8.0) } else { 0.0 };
        self.y1
    }
}

/// Synthesize a 22.05 kHz 16-bit mono PCM WAV directly from IPA + text (Scheme 1).
pub fn synthesize_ipa_wav<F>(
    text: &str,
    phonetic_hint: Option<&str>,
    accent: &str,
    word_ipa_lookup: F,
) -> Vec<u8>
where
    F: Fn(&str) -> Option<String>,
{
    let ipa = resolve_text_to_ipa(text, phonetic_hint, word_ipa_lookup);
    let mut frames = Vec::new();
    frames.push(PhonemeFrame::pause(24.0));
    parse_ipa_to_frames(&ipa, accent, &mut frames);
    frames.push(PhonemeFrame::pause(40.0));

    if frames.len() <= 2 {
        // Safety fallback if text had no alphabetic/IPA symbols
        frames.push(PhonemeFrame::vowel(500.0, 1500.0, 2500.0, 120.0, 0.5));
    }

    let is_question = text.trim_end().ends_with('?');
    let base_f0 = if accent == "uk" { 132.0 } else { 124.0 };
    let total_samples: usize = frames
        .iter()
        .map(|f| ((f.dur_ms * 0.001) * SAMPLE_RATE).round() as usize)
        .sum();
    let total_f = total_samples.max(1) as f64;

    let mut pcm: Vec<f64> = Vec::with_capacity(total_samples + 64);
    let mut bq1 = BiquadState::default();
    let mut bq2 = BiquadState::default();
    let mut bq3 = BiquadState::default();
    let mut bq_noise = BiquadState::default();

    let mut phase = 0.0_f64;
    let mut prev_glottal = 0.0_f64;
    let mut rng_state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut global_sample = 0usize;

    for idx in 0..frames.len() {
        let cur = frames[idx];
        let prev = if idx > 0 { frames[idx - 1] } else { cur };
        let next = if idx + 1 < frames.len() {
            frames[idx + 1]
        } else {
            cur
        };

        let n_samples = ((cur.dur_ms * 0.001) * SAMPLE_RATE).round().max(1.0) as usize;
        let trans_len = (n_samples / 4).clamp(1, 320);

        for s in 0..n_samples {
            let progress = global_sample as f64 / total_f;
            global_sample += 1;

            if cur.is_pause {
                // Let resonators decay cleanly to zero without clicks
                let decay = bq1.process_bandpass(0.0, 500.0, 150.0) * 0.2;
                pcm.push(decay);
                continue;
            }

            // Smooth coarticulation across phoneme edges
            let (f1, f2, f3) = if s < trans_len && !prev.is_pause {
                let t = 0.5 + 0.5 * (s as f64 / trans_len as f64);
                (
                    prev.f1 + (cur.f1 - prev.f1) * t,
                    prev.f2 + (cur.f2 - prev.f2) * t,
                    prev.f3 + (cur.f3 - prev.f3) * t,
                )
            } else if s >= n_samples.saturating_sub(trans_len) && !next.is_pause {
                let remain = (n_samples - s) as f64 / trans_len as f64;
                let t = 0.5 * (1.0 - remain);
                (
                    cur.f1 + (next.f1 - cur.f1) * t,
                    cur.f2 + (next.f2 - cur.f2) * t,
                    cur.f3 + (next.f3 - cur.f3) * t,
                )
            } else {
                (cur.f1, cur.f2, cur.f3)
            };

            // Natural intonation contour + syllable stress
            let contour = if is_question && progress > 0.72 {
                1.0 + 0.24 * ((progress - 0.72) / 0.28)
            } else {
                1.08 - 0.20 * progress
            };
            let stress_boost = 1.0 + 0.14 * cur.stress;
            let f0 = (base_f0 * contour * stress_boost).clamp(80.0, 280.0);

            // Rosenberg-style glottal pulse with first-order radiation derivative
            phase += f0 / SAMPLE_RATE;
            if phase >= 1.0 {
                phase -= 1.0;
            }
            let glottal = if phase < 0.40 {
                0.5 * (1.0 - (PI * phase / 0.40).cos())
            } else if phase < 0.56 {
                (PI * (phase - 0.40) / 0.32).cos()
            } else {
                0.0
            };
            let radiated = glottal - 0.92 * prev_glottal;
            prev_glottal = glottal;

            // Deterministic white noise (xorshift64*)
            rng_state ^= rng_state >> 12;
            rng_state ^= rng_state << 25;
            rng_state ^= rng_state >> 27;
            let raw_u64 = rng_state.wrapping_mul(0x2545_f491_4f6c_dd1d);
            let white = ((raw_u64 >> 11) as f64 / ((1u64 << 53) as f64)) * 2.0 - 1.0;

            // Smooth raised-cosine envelope for each frame (sharper attack for plosives)
            let local_t = s as f64 / n_samples as f64;
            let env = if cur.is_plosive {
                (-local_t * 4.5).exp()
            } else if local_t < 0.12 {
                0.5 * (1.0 - (PI * local_t / 0.12).cos())
            } else if local_t > 0.88 {
                0.5 * (1.0 - (PI * (1.0 - local_t) / 0.12).cos())
            } else {
                1.0
            };

            let voice_src = radiated * cur.voiced * env * (1.0 + 0.12 * cur.stress);
            let r1 = bq1.process_bandpass(voice_src, f1, cur.b1);
            let r2 = bq2.process_bandpass(voice_src, f2, cur.b2);
            let r3 = bq3.process_bandpass(voice_src, f3, cur.b3);
            let voiced_out = r1 * 0.62 + r2 * 0.28 + r3 * 0.12;

            let noise_bw = (cur.noise_freq / cur.noise_q.max(0.5)).clamp(150.0, 2600.0);
            let noise_out =
                bq_noise.process_bandpass(white * cur.noise_amp * env, cur.noise_freq, noise_bw)
                    * 0.55;

            pcm.push(voiced_out + noise_out);
        }
    }

    encode_pcm16_wav(&pcm, SAMPLE_RATE_U32)
}

fn encode_pcm16_wav(samples: &[f64], sample_rate: u32) -> Vec<u8> {
    let peak = samples
        .iter()
        .fold(0.0_f64, |acc, &v| if v.is_finite() { acc.max(v.abs()) } else { acc });
    let gain = if peak > 1e-6 { 0.72 / peak } else { 1.0 };

    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate * 2;

    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let norm = if s.is_finite() {
            (s * gain).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let i16_val = (norm * 32767.0).round() as i16;
        out.extend_from_slice(&i16_val.to_le_bytes());
    }
    out
}

/// Parse standard PCM RIFF WAVE chunks and measure duration (ms) + peak sample amplitude.
pub fn parse_pcm_wav_info(bytes: &[u8]) -> Option<(u64, usize, i32)> {
    if bytes.len() <= 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut byte_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(chunk_size).min(bytes.len());
        if chunk_id == b"fmt " && payload_end - payload_start >= 16 {
            let p = &bytes[payload_start..payload_end];
            audio_format = u16::from_le_bytes([p[0], p[1]]);
            channels = u16::from_le_bytes([p[2], p[3]]);
            sample_rate = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
            byte_rate = u32::from_le_bytes([p[8], p[9], p[10], p[11]]);
            bits_per_sample = u16::from_le_bytes([p[14], p[15]]);
        } else if chunk_id == b"data" && payload_end > payload_start {
            data_slice = Some(&bytes[payload_start..payload_end]);
        }
        let padded = chunk_size.saturating_add(chunk_size & 1);
        let next_pos = payload_start.saturating_add(padded);
        if next_pos <= pos {
            break;
        }
        pos = next_pos;
    }

    if audio_format != 1 || !(1..=2).contains(&channels) || !(8000..=96000).contains(&sample_rate) {
        return None;
    }
    if bits_per_sample != 8 && bits_per_sample != 16 {
        return None;
    }
    let data = data_slice?;
    if data.len() < 400 {
        return None;
    }

    let mut peak = 0i32;
    if bits_per_sample == 16 {
        let mut i = 0;
        while i + 1 < data.len() {
            let s = i16::from_le_bytes([data[i], data[i + 1]]) as i32;
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            i += 2;
        }
    } else {
        for &b in data {
            let a = ((b as i32) - 128).abs() * 256;
            if a > peak {
                peak = a;
            }
        }
    }

    let eff_byte_rate = if byte_rate > 0 {
        byte_rate as u64
    } else {
        (sample_rate as u64) * (channels as u64) * ((bits_per_sample as u64) / 8)
    };
    let duration_ms = ((data.len() as u64).saturating_mul(1000) / eff_byte_rate.max(1)).clamp(200, 30_000);
    Some((duration_ms, data.len(), peak))
}

pub fn is_valid_wav(bytes: &[u8]) -> bool {
    parse_pcm_wav_info(bytes)
        .map(|(_, _, peak)| peak > 120)
        .unwrap_or(false)
}

pub fn wav_duration_ms(bytes: &[u8]) -> u64 {
    parse_pcm_wav_info(bytes).map(|(ms, _, _)| ms).unwrap_or(800)
}

/// Prepend an inaudible ultra-low-level warm-up lead-in (`-78 dBFS`) and append trailing silence
/// to a standard PCM WAV so Windows WASAPI / Bluetooth / USB / Realtek audio endpoints wake up
/// completely before the first phoneme begins and never clip the start or end of a word.
pub fn pad_pcm_wav(bytes: &[u8], lead_ms: u32, tail_ms: u32) -> Vec<u8> {
    if bytes.len() <= 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return bytes.to_vec();
    }
    let mut pos = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(chunk_size).min(bytes.len());
        if chunk_id == b"fmt " && payload_end - payload_start >= 16 {
            let p = &bytes[payload_start..payload_end];
            audio_format = u16::from_le_bytes([p[0], p[1]]);
            channels = u16::from_le_bytes([p[2], p[3]]);
            sample_rate = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
            bits_per_sample = u16::from_le_bytes([p[14], p[15]]);
        } else if chunk_id == b"data" && payload_end > payload_start {
            data_slice = Some(&bytes[payload_start..payload_end]);
        }
        let padded = chunk_size.saturating_add(chunk_size & 1);
        let next_pos = payload_start.saturating_add(padded);
        if next_pos <= pos {
            break;
        }
        pos = next_pos;
    }

    if audio_format != 1
        || !(1..=2).contains(&channels)
        || !(8000..=96000).contains(&sample_rate)
        || (bits_per_sample != 8 && bits_per_sample != 16)
    {
        return bytes.to_vec();
    }
    let Some(raw_data) = data_slice else {
        return bytes.to_vec();
    };
    let bytes_per_sample = (bits_per_sample / 8) as usize;
    let block_align = (channels as usize) * bytes_per_sample;
    let aligned_len = (raw_data.len() / block_align) * block_align;
    let orig_data = &raw_data[..aligned_len];

    let lead_frames = ((sample_rate as u64) * (lead_ms as u64) / 1000) as usize;
    let tail_frames = ((sample_rate as u64) * (tail_ms as u64) / 1000) as usize;
    let lead_bytes = lead_frames * block_align;
    let tail_bytes = tail_frames * block_align;
    let total_data_bytes = lead_bytes
        .saturating_add(orig_data.len())
        .saturating_add(tail_bytes);
    let Ok(data_chunk_u32) = u32::try_from(total_data_bytes) else {
        return bytes.to_vec();
    };
    let riff_size = 36u32.saturating_add(data_chunk_u32);
    let byte_rate = sample_rate.saturating_mul(block_align as u32);

    let mut out = Vec::with_capacity(44 + total_data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&(block_align as u16).to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_chunk_u32.to_le_bytes());

    // Ultra-quiet (-78 dBFS, +/-4 LSB) non-zero warm-up signal wakes sleeping DAC/Bluetooth pipelines
    // without any audible sound, smoothly tapering to zero right before speech starts.
    let fade_frames = ((sample_rate as usize) / 125).max(16).min(lead_frames / 4 + 1);
    if bits_per_sample == 16 {
        let phase_step = 2.0 * PI * 195.0 / (sample_rate as f64);
        for f in 0..lead_frames {
            let env = if f < fade_frames {
                (f as f64) / (fade_frames as f64)
            } else if f + fade_frames >= lead_frames {
                ((lead_frames - f) as f64) / (fade_frames as f64)
            } else {
                1.0
            };
            let sample = ((f as f64 * phase_step).sin() * 4.0 * env).round() as i16;
            let le = sample.to_le_bytes();
            for _ in 0..channels {
                out.extend_from_slice(&le);
            }
        }
    } else {
        for f in 0..lead_frames {
            let val: u8 = if f + fade_frames >= lead_frames {
                128
            } else if (f / 48) % 2 == 0 {
                129
            } else {
                127
            };
            for _ in 0..channels {
                out.push(val);
            }
        }
    }

    // Original speech PCM payload untouched
    out.extend_from_slice(orig_data);

    // Clean trailing silence so final plosives/fricatives finish before device release
    if bits_per_sample == 16 {
        out.resize(out.len() + tail_bytes, 0u8);
    } else {
        out.resize(out.len() + tail_bytes, 128u8);
    }

    out
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() {
            input[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < input.len() {
            input[i + 2] as u32
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn prune_wav_cache(dir: &Path, max_files: usize) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("wav") {
                return None;
            }
            let modified = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((modified, p))
        })
        .collect();
    if entries.len() <= max_files {
        return;
    }
    entries.sort_by_key(|(t, _)| *t);
    let to_remove = entries.len().saturating_sub(max_files);
    for (_, path) in entries.into_iter().take(to_remove) {
        let _ = fs::remove_file(path);
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_pcm_wav_preserves_speech_and_adds_warmup_and_tail() {
        let raw = synthesize_ipa_wav("hello", Some("həˈloʊ"), "us", |_| None);
        assert!(is_valid_wav(&raw));
        let raw_ms = wav_duration_ms(&raw);

        let padded = pad_pcm_wav(&raw, 400, 240);
        assert!(is_valid_wav(&padded));
        let padded_ms = wav_duration_ms(&padded);
        assert!(
            padded_ms >= raw_ms + 620 && padded_ms <= raw_ms + 660,
            "expected padded_ms ({padded_ms}) ~= raw_ms ({raw_ms}) + 640"
        );

        // Verify warm-up lead-in region is non-zero (wakes DACs) yet ultra-quiet (<= 6 LSB)
        let lead_frames = (SAMPLE_RATE_U32 as usize * 400) / 1000;
        let lead_slice = &padded[44..44 + lead_frames * 2];
        let mut lead_peak = 0i32;
        for chunk in lead_slice.chunks_exact(2) {
            let s = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
            lead_peak = lead_peak.max(s.abs());
        }
        assert!(lead_peak >= 2 && lead_peak <= 6, "unexpected lead_peak={lead_peak}");

        // Verify original speech PCM payload is preserved verbatim after lead-in
        let raw_data = &raw[44..];
        let padded_speech_start = 44 + lead_frames * 2;
        assert_eq!(
            &padded[padded_speech_start..padded_speech_start + raw_data.len()],
            raw_data
        );
    }

    #[test]
    fn is_valid_wav_rejects_warmup_only_without_speech() {
        let silent = encode_pcm16_wav(&vec![0.0; 2205], SAMPLE_RATE_U32);
        let padded_silent = pad_pcm_wav(&silent, 400, 240);
        assert!(!is_valid_wav(&padded_silent));
    }
}
