import type { SpeechAccent, SpeechEngineMode } from '../types';
import { invokeWordCommand } from '../hooks/useOboxHost';

const ACCENT_STORAGE_KEY = 'wm:speech-accent';
const MAX_CACHE_ENTRIES = 80;

const wavDataCache = new Map<string, string>();
let sharedAudioCtx: AudioContext | null = null;
let activeSource: AudioBufferSourceNode | null = null;
let activeAudioEl: HTMLAudioElement | null = null;
let activeBlobUrl: string | null = null;
let activeNativeTimer: number | null = null;
let activeNativeResolve: ((ok: boolean) => void) | null = null;
let nativePlaybackActive = false;
let playSeq = 0;

export function getSavedAccent(): SpeechAccent {
  try {
    const raw = window.localStorage.getItem(ACCENT_STORAGE_KEY);
    return raw === 'uk' ? 'uk' : 'us';
  } catch {
    return 'us';
  }
}

export function setSavedAccent(accent: SpeechAccent): void {
  try {
    window.localStorage.setItem(ACCENT_STORAGE_KEY, accent);
  } catch {
    // ignore storage failures in restricted sandboxes
  }
}

function getOrUnlockAudioContext(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  const Ctor =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctor) return null;
  try {
    if (!sharedAudioCtx || sharedAudioCtx.state === 'closed') {
      sharedAudioCtx = new Ctor();
    }
    if (sharedAudioCtx.state === 'suspended') {
      void sharedAudioCtx.resume().catch(() => {});
    }
    return sharedAudioCtx;
  } catch {
    return null;
  }
}

function withTimeout<T>(promise: Promise<T>, ms: number): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const timer = window.setTimeout(() => reject(new Error('Audio operation timeout')), ms);
    promise.then(
      (val) => {
        window.clearTimeout(timer);
        resolve(val);
      },
      (err) => {
        window.clearTimeout(timer);
        reject(err);
      },
    );
  });
}

function cleanupBlobUrl(): void {
  if (activeBlobUrl) {
    try {
      URL.revokeObjectURL(activeBlobUrl);
    } catch {
      // ignore
    }
    activeBlobUrl = null;
  }
}

export function stopSpeech(notifyNative = true): void {
  playSeq += 1;
  if (activeNativeTimer !== null) {
    window.clearTimeout(activeNativeTimer);
    activeNativeTimer = null;
  }
  if (activeNativeResolve) {
    const fn = activeNativeResolve;
    activeNativeResolve = null;
    fn(false);
  }
  if (nativePlaybackActive) {
    nativePlaybackActive = false;
    if (notifyNative) {
      void invokeWordCommand('wordMemory.stopSpeech').catch(() => {});
    }
  }
  if (activeSource) {
    try {
      activeSource.onended = null;
      activeSource.stop();
      activeSource.disconnect();
    } catch {
      // ignore
    }
    activeSource = null;
  }
  if (activeAudioEl) {
    try {
      activeAudioEl.pause();
      activeAudioEl.currentTime = 0;
      activeAudioEl.removeAttribute('src');
      activeAudioEl.load();
    } catch {
      // ignore
    }
    activeAudioEl = null;
  }
  cleanupBlobUrl();
  try {
    if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
      window.speechSynthesis.cancel();
    }
  } catch {
    // ignore
  }
}

function rememberWav(key: string, dataUrl: string): void {
  if (wavDataCache.has(key)) {
    wavDataCache.delete(key);
  }
  wavDataCache.set(key, dataUrl);
  while (wavDataCache.size > MAX_CACHE_ENTRIES) {
    const oldest = wavDataCache.keys().next().value;
    if (oldest) wavDataCache.delete(oldest);
    else break;
  }
}

function dataUrlToArrayBuffer(dataUrl: string): ArrayBuffer | null {
  const commaIdx = dataUrl.indexOf(',');
  if (commaIdx < 0) return null;
  const b64 = dataUrl.slice(commaIdx + 1);
  try {
    const binStr = window.atob(b64);
    const ab = new ArrayBuffer(binStr.length);
    const bytes = new Uint8Array(ab);
    for (let i = 0; i < binStr.length; i++) {
      bytes[i] = binStr.charCodeAt(i);
    }
    return ab;
  } catch {
    return null;
  }
}

async function playWithWebAudio(dataUrl: string, seq: number): Promise<boolean> {
  const ctx = getOrUnlockAudioContext();
  if (!ctx) return false;
  const ab = dataUrlToArrayBuffer(dataUrl);
  if (!ab) return false;
  try {
    if (ctx.state === 'suspended') {
      await withTimeout(ctx.resume(), 1200);
    }
    if (seq !== playSeq || ctx.state !== 'running') return false;
    const decoded = await withTimeout(ctx.decodeAudioData(ab.slice(0)), 2500);
    if (seq !== playSeq) return false;

    return await new Promise<boolean>((resolve) => {
      const src = ctx.createBufferSource();
      src.buffer = decoded;
      src.connect(ctx.destination);
      activeSource = src;
      const maxMs = Math.max(800, Math.round(decoded.duration * 1000) + 1200);
      let settled = false;
      const done = (ok: boolean) => {
        if (settled) return;
        settled = true;
        window.clearTimeout(guardTimer);
        if (activeSource === src) activeSource = null;
        try {
          src.disconnect();
        } catch {
          // ignore
        }
        resolve(ok);
      };
      const guardTimer = window.setTimeout(() => done(true), maxMs);
      src.onended = () => done(true);
      src.start(0);
    });
  } catch {
    return false;
  }
}

function playWithBlobAudio(dataUrl: string, seq: number): Promise<boolean> {
  return new Promise((resolve) => {
    if (seq !== playSeq) {
      resolve(false);
      return;
    }
    const ab = dataUrlToArrayBuffer(dataUrl);
    let srcUrl = dataUrl;
    if (ab) {
      try {
        const blob = new Blob([ab], {
          type: 'audio/wav',
        });
        cleanupBlobUrl();
        activeBlobUrl = URL.createObjectURL(blob);
        srcUrl = activeBlobUrl;
      } catch {
        srcUrl = dataUrl;
      }
    }
    const audio = new Audio(srcUrl);
    audio.volume = 1.0;
    activeAudioEl = audio;
    let settled = false;
    const finish = (ok: boolean) => {
      if (settled) return;
      settled = true;
      window.clearTimeout(startGuard);
      if (activeAudioEl === audio) activeAudioEl = null;
      cleanupBlobUrl();
      resolve(ok);
    };
    const startGuard = window.setTimeout(() => {
      if (audio.paused && audio.currentTime === 0) {
        finish(false);
      }
    }, 2500);
    audio.onended = () => finish(true);
    audio.onerror = () => finish(false);
    const p = audio.play();
    if (p && typeof p.then === 'function') {
      p.catch(() => finish(false));
    }
  });
}

function playWithSpeechSynthesis(text: string, accent: SpeechAccent, seq: number): Promise<boolean> {
  return new Promise((resolve) => {
    if (seq !== playSeq || typeof window === 'undefined' || !('speechSynthesis' in window)) {
      resolve(false);
      return;
    }
    try {
      const synth = window.speechSynthesis;
      synth.cancel();
      const utter = new SpeechSynthesisUtterance(text);
      utter.lang = accent === 'uk' ? 'en-GB' : 'en-US';
      utter.rate = 0.94;
      let settled = false;
      const finish = (ok: boolean) => {
        if (settled) return;
        settled = true;
        window.clearTimeout(timer);
        resolve(ok);
      };
      const timer = window.setTimeout(() => finish(false), 6000);
      utter.onend = () => finish(true);
      utter.onerror = () => finish(false);
      synth.speak(utter);
    } catch {
      resolve(false);
    }
  });
}

function waitNativeDuration(durationMs: number, seq: number): Promise<boolean> {
  return new Promise((resolve) => {
    if (seq !== playSeq) {
      resolve(false);
      return;
    }
    nativePlaybackActive = true;
    activeNativeResolve = resolve;
    const waitMs = Math.max(320, Math.min(durationMs || 900, 20_000));
    activeNativeTimer = window.setTimeout(() => {
      activeNativeTimer = null;
      nativePlaybackActive = false;
      if (activeNativeResolve === resolve) {
        activeNativeResolve = null;
      }
      resolve(true);
    }, waitMs);
  });
}

export interface SpeakOptions {
  phonetic?: string;
  engineMode?: SpeechEngineMode;
  onError?: (msg: string) => void;
}

/**
 * Play 100% offline local speech synthesized by Rust backend (`2 + 1` strategy:
 * Scheme 2 OS Offline TTS -> Scheme 1 Local IPA Formant Synthesizer).
 * On Windows desktop, plays the synthesized PCM WAV directly through Windows winmm audio mixer
 * to avoid Electron/Chromium iframe sandbox audio restrictions; on Linux/Web, plays via WebAudio/Blob Audio.
 */
export async function speakText(
  rawText: string,
  accent: SpeechAccent = getSavedAccent(),
  options?: SpeakOptions,
): Promise<boolean> {
  const cleaned = rawText.replace(/\s+/g, ' ').trim();
  if (!cleaned) return false;

  getOrUnlockAudioContext();
  // Do not fire async stopSpeech IPC right before getSpeechAudio — Rust stops prior playback synchronously.
  stopSpeech(false);
  const seq = playSeq;
  const phonetic = options?.phonetic?.trim() ?? '';
  const engineKey = options?.engineMode ?? 'auto';
  const cacheKey = `${engineKey}:${accent}:${phonetic}:${cleaned}`;

  const cached = wavDataCache.get(cacheKey);
  if (cached) {
    rememberWav(cacheKey, cached);
    if (await playWithWebAudio(cached, seq)) return true;
    if (seq !== playSeq) return false;
    if (await playWithBlobAudio(cached, seq)) return true;
    if (seq !== playSeq) return false;
  }

  let lastError = '';
  try {
    const res = await invokeWordCommand<{
      ok: boolean;
      playedNatively?: boolean;
      durationMs?: number;
      dataUrl?: string;
      error?: string;
    }>('wordMemory.getSpeechAudio', {
      text: cleaned,
      accent,
      playNative: true,
      ...(phonetic ? { phonetic } : {}),
    });
    if (seq !== playSeq) return false;

    if (res?.ok && res.playedNatively) {
      return await waitNativeDuration(res.durationMs ?? 900, seq);
    }

    if (res?.ok && typeof res.dataUrl === 'string' && res.dataUrl.startsWith('data:audio/')) {
      rememberWav(cacheKey, res.dataUrl);
      if (await playWithWebAudio(res.dataUrl, seq)) return true;
      if (seq !== playSeq) return false;
      if (await playWithBlobAudio(res.dataUrl, seq)) return true;
      if (seq !== playSeq) return false;
      lastError = '音频已合成，但浏览器音频输出被阻断';
    } else if (res?.error) {
      lastError = res.error;
    }
  } catch (err) {
    lastError = err instanceof Error ? err.message : String(err);
  }

  if (seq !== playSeq) return false;
  if (await playWithSpeechSynthesis(cleaned, accent, seq)) return true;
  if (seq === playSeq && lastError && options?.onError) {
    options.onError(`发音播放失败：${lastError}`);
  }
  return false;
}
