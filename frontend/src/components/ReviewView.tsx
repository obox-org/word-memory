import React, { useCallback, useEffect, useState } from 'react';
import { ArrowLeft, ArrowRight, BookOpen, Repeat, Volume2 } from 'lucide-react';
import type { DashboardStats, NavTab, RevealMode, SpeechAccent, SpeechEngineMode, WordCard } from '../types';
import { getLocalToday, invokeWordCommand } from '../hooks/useOboxHost';
import { speakText, stopSpeech } from '../utils/speech';

interface ReviewViewProps {
  isActive: boolean;
  learnedWords: number;
  accent: SpeechAccent;
  speechEngineMode: SpeechEngineMode;
  onAccentChange: (accent: SpeechAccent) => void;
  onDashboardUpdate: (stats: DashboardStats) => void;
  onError: (msg: string) => void;
  onNavigateTab: (tab: NavTab) => void;
}

export const ReviewView: React.FC<ReviewViewProps> = ({
  isActive,
  learnedWords,
  accent,
  speechEngineMode,
  onAccentChange,
  onDashboardUpdate,
  onError,
  onNavigateTab,
}) => {
  const [history, setHistory] = useState<WordCard[]>([]);
  const [cursor, setCursor] = useState<number>(-1);
  const [availableCount, setAvailableCount] = useState<number>(learnedWords);
  const [loading, setLoading] = useState<boolean>(false);
  const [initialized, setInitialized] = useState<boolean>(false);
  const [speakingKey, setSpeakingKey] = useState<string | null>(null);

  // Exact same 3-way mask state as StudyView, always resetting to 'hidden' on every word switch
  const [revealMode, setRevealMode] = useState<RevealMode>('hidden');
  const [revealedPosSet, setRevealedPosSet] = useState<Record<number, boolean>>({});
  const [examplePeeked, setExamplePeeked] = useState<boolean>(false);

  const resetCardVisibility = useCallback(() => {
    setRevealMode('hidden');
    setRevealedPosSet({});
    setExamplePeeked(false);
  }, []);

  const currentCard = cursor >= 0 && cursor < history.length ? history[cursor] : null;

  const playAudio = useCallback(
    async (key: string, text: string, phonetic?: string) => {
      if (!text.trim()) return;
      setSpeakingKey(key);
      try {
        await speakText(text, accent, { phonetic, engineMode: speechEngineMode, onError });
      } finally {
        setSpeakingKey((prev) => (prev === key ? null : prev));
      }
    },
    [accent, onError, speechEngineMode],
  );

  const fetchNextRandom = useCallback(
    async (recordCurrent: boolean) => {
      if (loading) return;
      stopSpeech();
      setSpeakingKey(null);
      setLoading(true);
      try {
        const excludeId = currentCard?.id;
        if (recordCurrent && currentCard) {
          void invokeWordCommand<{ ok: boolean; dashboard?: DashboardStats }>(
            'wordMemory.recordFreeReview',
            { wordId: currentCard.id, today: getLocalToday() },
          )
            .then((res) => {
              if (res?.dashboard) onDashboardUpdate(res.dashboard);
            })
            .catch(() => {});
        }

        const res = await invokeWordCommand<{
          ok: boolean;
          word: WordCard | null;
          learnedCount: number;
        }>('wordMemory.nextRandomLearnedWord', {
          ...(excludeId ? { excludeWordId: excludeId } : {}),
        });

        setAvailableCount(res?.learnedCount ?? 0);
        setInitialized(true);

        if (res?.word) {
          const nextWord = res.word;
          setHistory((prev) => {
            const base = cursor >= 0 && cursor < prev.length ? prev.slice(0, cursor + 1) : prev;
            const nextList = [...base, nextWord];
            // Keep session review stack bounded for low memory
            const trimmed = nextList.length > 200 ? nextList.slice(nextList.length - 200) : nextList;
            setCursor(trimmed.length - 1);
            return trimmed;
          });
          resetCardVisibility();
        }
      } catch (err) {
        onError(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
      }
    },
    [currentCard, cursor, loading, onDashboardUpdate, onError, resetCardVisibility],
  );

  // Sync available count when dashboard updates
  useEffect(() => {
    setAvailableCount(learnedWords);
  }, [learnedWords]);

  // Auto-load first random learned word when user opens 复习 (or once new words have been learned)
  useEffect(() => {
    if (!isActive) {
      stopSpeech();
      setSpeakingKey(null);
      return;
    }
    if (history.length === 0 && !loading && (!initialized || learnedWords > 0)) {
      void fetchNextRandom(false);
    }
  }, [fetchNextRandom, history.length, initialized, isActive, learnedWords, loading]);

  const canGoPrevious = !loading && cursor > 0;

  const handlePrevious = useCallback(() => {
    if (!canGoPrevious) return;
    stopSpeech();
    setSpeakingKey(null);
    setCursor((prev) => Math.max(0, prev - 1));
    resetCardVisibility();
  }, [canGoPrevious, resetCardVisibility]);

  const handleNext = useCallback(() => {
    if (loading) return;
    void fetchNextRandom(true);
  }, [fetchNextRandom, loading]);

  // Keyboard shortcuts when 复习 tab is active
  useEffect(() => {
    if (!isActive || !currentCard) return;
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
      if (loading) return;

      if (e.key === 'ArrowLeft') {
        if (canGoPrevious) {
          e.preventDefault();
          handlePrevious();
        }
        return;
      }
      if (e.key === 'ArrowRight' || e.key === 'Enter') {
        e.preventDefault();
        handleNext();
        return;
      }
      if (e.key === ' ') {
        e.preventDefault();
        setRevealMode((prev) =>
          prev === 'hidden' ? 'pos' : prev === 'pos' ? 'full' : 'hidden',
        );
        return;
      }
      if (e.key === 'v' || e.key === 'V') {
        e.preventDefault();
        void playAudio(`word-${currentCard.id}`, currentCard.word, currentCard.phonetic);
        return;
      }
      if (
        (e.key === 'e' || e.key === 'E') &&
        currentCard.exampleEn &&
        (revealMode === 'full' || (revealMode === 'pos' && examplePeeked))
      ) {
        e.preventDefault();
        void playAudio(`ex-${currentCard.id}`, currentCard.exampleEn);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    canGoPrevious,
    currentCard,
    examplePeeked,
    handleNext,
    handlePrevious,
    isActive,
    loading,
    playAudio,
    revealMode,
  ]);

  if (loading && !currentCard) {
    return (
      <div className="wm-study-stage">
        <div className="wm-card">
          <span className="wm-skeleton" style={{ width: '44%', height: 28 }} />
          <span className="wm-skeleton" style={{ width: '100%', height: 32 }} />
          <span className="wm-skeleton" style={{ width: '84%' }} />
          <span className="wm-skeleton" style={{ width: '68%' }} />
        </div>
      </div>
    );
  }

  if (!currentCard) {
    return (
      <div className="wm-page-container">
        <div className="wm-panel wm-empty-state">
          <Repeat size={26} style={{ opacity: 0.45 }} />
          <div style={{ fontSize: 15, fontWeight: 600, color: 'var(--wb-text)' }}>
            还没有可复习的已学单词
          </div>
          <span className="wm-section-desc">
            先去「学习」模式认识一些单词，之后即可在这里随时随机抽词复习。
          </span>
          <button
            type="button"
            className="wm-btn-primary"
            style={{ marginTop: 6 }}
            onClick={() => onNavigateTab('study')}
          >
            <BookOpen size={14} />
            前往学习
          </button>
        </div>
      </div>
    );
  }

  const defs =
    currentCard.definitions.length > 0
      ? currentCard.definitions
      : [{ pos: 'def', zh: currentCard.summaryMeaning, en: '' }];

  const togglePosReveal = (index: number) => {
    setRevealedPosSet((prev) => ({ ...prev, [index]: !prev[index] }));
  };

  const isBackInHistory = cursor < history.length - 1;
  const sessionCaption = isBackInHistory
    ? `回看之前复习 · ${cursor + 1} / ${history.length}`
    : `随机复习 · 第 ${cursor + 1} 词`;

  return (
    <div className="wm-study-stage">
      <div className="wm-progress-strip">
        <span>已学词池 {availableCount} 词 · 每次下一个均随机抽取</span>
        <div className="wm-accent-toggle" role="group" aria-label="发音口音">
          <button
            type="button"
            className={`wm-accent-btn ${accent === 'us' ? 'is-active' : ''}`}
            onClick={() => onAccentChange('us')}
          >
            美音
          </button>
          <button
            type="button"
            className={`wm-accent-btn ${accent === 'uk' ? 'is-active' : ''}`}
            onClick={() => onAccentChange('uk')}
          >
            英音
          </button>
        </div>
      </div>

      <article className="wm-card" aria-label="随机复习单词卡片">
        {/* Row 1: Word + Phonetic + Audio + Rank */}
        <div className="wm-card-top">
          <div className="wm-word-line">
            <span className="wm-word-text">{currentCard.word}</span>
            {currentCard.phonetic && (
              <span className="wm-phonetic">/{currentCard.phonetic}/</span>
            )}
            <button
              type="button"
              className={`wm-speak-btn ${speakingKey === `word-${currentCard.id}` ? 'is-speaking' : ''}`}
              onClick={() => void playAudio(`word-${currentCard.id}`, currentCard.word, currentCard.phonetic)}
              title="播放单词发音 (快捷键 V)"
              aria-label={`播放 ${currentCard.word} 发音`}
            >
              <Volume2 size={14} />
            </button>
          </div>
          <div className="wm-card-meta-actions">
            <span className="wm-rank-caption">
              {currentCard.wordlist} · #{currentCard.rank}
            </span>
          </div>
        </div>

        {/* Row 2: Exact 3-Way Segmented Control: 隐藏 | 显示词性 | 全显示 */}
        <div className="wm-reveal-bar">
          <div className="wm-segmented" role="radiogroup" aria-label="释义显示模式">
            <button
              type="button"
              role="radio"
              aria-checked={revealMode === 'hidden'}
              className={`wm-seg-btn ${revealMode === 'hidden' ? 'is-active' : ''}`}
              onClick={() => setRevealMode('hidden')}
            >
              隐藏
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={revealMode === 'pos'}
              className={`wm-seg-btn ${revealMode === 'pos' ? 'is-active' : ''}`}
              onClick={() => setRevealMode('pos')}
            >
              显示词性
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={revealMode === 'full'}
              className={`wm-seg-btn ${revealMode === 'full' ? 'is-active' : ''}`}
              onClick={() => setRevealMode('full')}
            >
              全显示
            </button>
          </div>
          <span className="wm-card-source-label">{sessionCaption}</span>
        </div>

        {/* Definitions List */}
        <div className="wm-def-list">
          {defs.map((item, idx) => {
            if (revealMode === 'hidden') {
              return (
                <div key={`${item.pos}-${idx}`} className="wm-def-row">
                  <span className="wm-skeleton wm-skeleton-pos" aria-hidden="true" />
                  <span
                    className="wm-skeleton"
                    style={{ width: idx % 2 === 0 ? '82%' : '66%' }}
                    aria-hidden="true"
                  />
                </div>
              );
            }
            if (revealMode === 'pos') {
              const isRowShown = Boolean(revealedPosSet[idx]);
              return (
                <div key={`${item.pos}-${idx}`} className="wm-def-row">
                  <span className="wm-pos-label">{item.pos}.</span>
                  {isRowShown ? (
                    <span className="wm-def-text">{item.zh}</span>
                  ) : (
                    <button
                      type="button"
                      className="wm-skeleton-line-btn"
                      onClick={() => togglePosReveal(idx)}
                      title="点击显示该词性的释义"
                    >
                      <span className="wm-skeleton-line-inner" />
                    </button>
                  )}
                </div>
              );
            }
            return (
              <div key={`${item.pos}-${idx}`} className="wm-def-row">
                <span className="wm-pos-label">{item.pos}.</span>
                <span className="wm-def-text">{item.zh}</span>
              </div>
            );
          })}
        </div>

        {/* Example Sentence + Translation + Audio */}
        <div className="wm-example-box">
          {revealMode === 'full' || (revealMode === 'pos' && examplePeeked) ? (
            <>
              {currentCard.exampleEn && (
                <div className="wm-example-en-row">
                  <div className="wm-example-en">{currentCard.exampleEn}</div>
                  <button
                    type="button"
                    className={`wm-speak-btn wm-speak-btn-sm ${
                      speakingKey === `ex-${currentCard.id}` ? 'is-speaking' : ''
                    }`}
                    onClick={() => void playAudio(`ex-${currentCard.id}`, currentCard.exampleEn)}
                    title="播放例句发音 (快捷键 E)"
                    aria-label="播放例句发音"
                  >
                    <Volume2 size={13} />
                  </button>
                </div>
              )}
              {currentCard.exampleZh && (
                <div className="wm-example-zh">{currentCard.exampleZh}</div>
              )}
              {currentCard.inflection && (
                <div className="wm-inflection-note">词形：{currentCard.inflection}</div>
              )}
              {revealMode === 'full' && currentCard.domainDef && (
                <div className="wm-inflection-note">专业/缩写补充：{currentCard.domainDef}</div>
              )}
            </>
          ) : revealMode === 'pos' ? (
            <button
              type="button"
              className="wm-skeleton-line-btn"
              onClick={() => setExamplePeeked(true)}
              title="点击展开例句与翻译"
            >
              <span className="wm-skeleton-line-inner" style={{ width: '54%' }} />
            </button>
          ) : (
            <>
              <span
                className="wm-skeleton"
                style={{ width: '92%', height: 14 }}
                aria-hidden="true"
              />
              <span
                className="wm-skeleton"
                style={{ width: '68%', height: 13 }}
                aria-hidden="true"
              />
            </>
          )}
        </div>
      </article>

      {/* Previous (exact reviewed history) / Next (always random learned word) */}
      <div className="wm-nav-action-bar">
        <button
          type="button"
          className="wm-nav-step-btn"
          disabled={!canGoPrevious}
          onClick={handlePrevious}
          title="回到上一个复习过的单词 (快捷键 ←)"
        >
          <ArrowLeft size={15} />
          上一个
        </button>
        <button
          type="button"
          className="wm-nav-step-btn is-primary"
          disabled={loading}
          onClick={handleNext}
          title="随机抽取下一个已学单词 (快捷键 → / Enter)"
        >
          {loading ? '抽取中...' : '下一个随机'}
          <ArrowRight size={15} />
        </button>
      </div>

      <div className="wm-shortcut-hint">
        快捷键：Space 切换显示 · V 单词发音 · E 例句发音 · ← 上一个 · → / Enter 下一个随机
      </div>
    </div>
  );
};
