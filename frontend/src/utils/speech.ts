import type { SpeechAccent } from '../types';
import { invokeWordCommand } from '../hooks/useOboxHost';

const ACCENT_STORAGE_KEY = 'wm:speech-accent';
const MAX_CACHE_ENTRIES = 60;

const audioCache = new Map<string, string>();
let activeAudio: HTMLAudioElement | null = null;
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

export function stopSpeech(): void {
  playSeq += 1;
  if (activeAudio) {
    try {
      activeAudio.pause();
      activeAudio.currentTime = 0;
      activeAudio.src = '';
    } catch {
      // ignore
    }
    activeAudio = null;
  }
  if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
    try {
      window.speechSynthesis.cancel();
    } catch {
      // ignore
    }
  }
}

function rememberAudio(key: string, dataUrl: string): void {
  if (audioCache.has(key)) {
    audioCache.delete(key);
  }
  audioCache.set(key, dataUrl);
  while (audioCache.size > MAX_CACHE_ENTRIES) {
    const oldest = audioCache.keys().next().value;
    if (oldest) audioCache.delete(oldest);
    else break;
  }
}

function playDataUrl(dataUrl: string, seq: number): Promise<boolean> {
  return new Promise((resolve) => {
    if (seq !== playSeq) {
      resolve(false);
      return;
    }
    const audio = new Audio(dataUrl);
    activeAudio = audio;
    let settled = false;
    const finish = (ok: boolean) => {
      if (settled) return;
      settled = true;
      if (activeAudio === audio) {
        activeAudio = null;
      }
      resolve(ok);
    };
    audio.onended = () => finish(true);
    audio.onerror = () => finish(false);
    audio.onpause = () => {
      if (!audio.ended && seq !== playSeq) finish(true);
    };
    const playPromise = audio.play();
    if (playPromise && typeof playPromise.then === 'function') {
      playPromise.catch(() => finish(false));
    }
  });
}

function speakWithWebSpeech(text: string, accent: SpeechAccent, seq: number): Promise<boolean> {
  return new Promise((resolve) => {
    if (seq !== playSeq || typeof window === 'undefined' || !('speechSynthesis' in window)) {
      resolve(false);
      return;
    }
    try {
      const synth = window.speechSynthesis;
      synth.cancel();
      const utter = new SpeechSynthesisUtterance(text);
      const targetLang = accent === 'uk' ? 'en-GB' : 'en-US';
      utter.lang = targetLang;
      utter.rate = text.includes(' ') ? 0.94 : 0.9;

      const voices = synth.getVoices();
      const preferred =
        voices.find((v) => v.lang.toLowerCase() === targetLang.toLowerCase()) ??
        voices.find((v) => v.lang.toLowerCase().startsWith('en'));
      if (preferred) {
        utter.voice = preferred;
      }

      let settled = false;
      const done = (ok: boolean) => {
        if (settled) return;
        settled = true;
        resolve(ok);
      };
      utter.onend = () => done(true);
      utter.onerror = () => done(false);
      synth.speak(utter);
    } catch {
      resolve(false);
    }
  });
}

/**
 * Play English pronunciation for a word or example sentence.
 * Strategy:
 * 1) In-memory LRU cache -> HTMLAudioElement
 * 2) Rust host proxy (`wordMemory.getSpeechAudio`, with disk cache in storage/audio_cache)
 * 3) Offline fallback via `window.speechSynthesis`
 */
export async function speakText(rawText: string, accent: SpeechAccent = getSavedAccent()): Promise<boolean> {
  const cleaned = rawText.replace(/\s+/g, ' ').trim();
  if (!cleaned) return false;

  stopSpeech();
  const seq = playSeq;
  const cacheKey = `${accent}:${cleaned}`;

  const cached = audioCache.get(cacheKey);
  if (cached) {
    rememberAudio(cacheKey, cached);
    const played = await playDataUrl(cached, seq);
    if (played || seq !== playSeq) return played;
  }

  try {
    const res = await invokeWordCommand<{
      ok: boolean;
      dataUrl?: string;
    }>('wordMemory.getSpeechAudio', { text: cleaned, accent });

    if (seq !== playSeq) return false;

    if (res?.ok && typeof res.dataUrl === 'string' && res.dataUrl.startsWith('data:audio/')) {
      rememberAudio(cacheKey, res.dataUrl);
      const played = await playDataUrl(res.dataUrl, seq);
      if (played || seq !== playSeq) return played;
    }
  } catch {
    // Network or bridge error — fall back smoothly to Web Speech API
  }

  return speakWithWebSpeech(cleaned, accent, seq);
}
