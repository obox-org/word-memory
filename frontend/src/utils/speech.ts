import type { SpeechAccent, SpeechEngineMode } from '../types';
import { invokeWordCommand } from '../hooks/useOboxHost';

const ACCENT_STORAGE_KEY = 'wm:speech-accent';
const MAX_CACHE_ENTRIES = 80;

const wavDataCache = new Map<string, string>();
let sharedAudioCtx: AudioContext | null = null;
let activeSource: AudioBufferSourceNode | null = null;
let activeAudioEl: HTMLAudioElement | null = null;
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
      // Called synchronously inside click/keydown handler to satisfy Chromium user-gesture policy
      void sharedAudioCtx.resume().catch(() => {});
    }
    return sharedAudioCtx;
  } catch {
    return null;
  }
}

export function stopSpeech(): void {
  playSeq += 1;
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
      activeAudioEl.src = '';
    } catch {
      // ignore
    }
    activeAudioEl = null;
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
    const bytes = new Uint8Array(binStr.length);
    for (let i = 0; i < binStr.length; i++) {
      bytes[i] = binStr.charCodeAt(i);
    }
    return bytes.buffer;
  } catch {
    return null;
  }
}

async function playWithWebAudio(dataUrl: string, seq: number): Promise<boolean> {
  const ctx = getOrUnlockAudioContext();
  if (!ctx) return false;
  const buf = dataUrlToArrayBuffer(dataUrl);
  if (!buf) return false;

  try {
    if (ctx.state === 'suspended') {
      await ctx.resume();
    }
    if (seq !== playSeq) return false;
    const decoded = await ctx.decodeAudioData(buf.slice(0));
    if (seq !== playSeq) return false;

    return await new Promise<boolean>((resolve) => {
      const src = ctx.createBufferSource();
      src.buffer = decoded;
      src.connect(ctx.destination);
      activeSource = src;
      src.onended = () => {
        if (activeSource === src) {
          activeSource = null;
        }
        try {
          src.disconnect();
        } catch {
          // ignore
        }
        resolve(true);
      };
      src.start(0);
    });
  } catch {
    return false;
  }
}

function playWithHtmlAudio(dataUrl: string, seq: number): Promise<boolean> {
  return new Promise((resolve) => {
    if (seq !== playSeq) {
      resolve(false);
      return;
    }
    const audio = new Audio(dataUrl);
    activeAudioEl = audio;
    let settled = false;
    const finish = (ok: boolean) => {
      if (settled) return;
      settled = true;
      if (activeAudioEl === audio) {
        activeAudioEl = null;
      }
      resolve(ok);
    };
    audio.onended = () => finish(true);
    audio.onerror = () => finish(false);
    const p = audio.play();
    if (p && typeof p.then === 'function') {
      p.catch(() => finish(false));
    }
  });
}

export interface SpeakOptions {
  phonetic?: string;
  engineMode?: SpeechEngineMode;
}

/**
 * Play 100% offline local speech synthesized by Rust backend (`2 + 1` strategy:
 * Scheme 2 OS Offline TTS -> Scheme 1 Local IPA Formant Synthesizer).
 */
export async function speakText(
  rawText: string,
  accent: SpeechAccent = getSavedAccent(),
  options?: SpeakOptions,
): Promise<boolean> {
  const cleaned = rawText.replace(/\s+/g, ' ').trim();
  if (!cleaned) return false;

  // Unlock AudioContext synchronously during user gesture BEFORE async IPC round-trip
  getOrUnlockAudioContext();
  stopSpeech();
  const seq = playSeq;

  const phonetic = options?.phonetic?.trim() ?? '';
  const engineKey = options?.engineMode ?? 'auto';
  const cacheKey = `${engineKey}:${accent}:${phonetic}:${cleaned}`;

  const cached = wavDataCache.get(cacheKey);
  if (cached) {
    rememberWav(cacheKey, cached);
    if (await playWithWebAudio(cached, seq)) return true;
    if (seq !== playSeq) return false;
    return playWithHtmlAudio(cached, seq);
  }

  try {
    const res = await invokeWordCommand<{
      ok: boolean;
      dataUrl?: string;
    }>('wordMemory.getSpeechAudio', {
      text: cleaned,
      accent,
      ...(phonetic ? { phonetic } : {}),
    });

    if (seq !== playSeq) return false;
    if (res?.ok && typeof res.dataUrl === 'string' && res.dataUrl.startsWith('data:audio/')) {
      rememberWav(cacheKey, res.dataUrl);
      if (await playWithWebAudio(res.dataUrl, seq)) return true;
      if (seq !== playSeq) return false;
      return playWithHtmlAudio(res.dataUrl, seq);
    }
  } catch {
    // ignore playback/IPC errors
  }

  return false;
}
