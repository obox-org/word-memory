import React, { useCallback, useEffect, useState } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  RefreshCw,
  Sparkles,
  Trophy,
  Volume2,
  XCircle,
} from 'lucide-react';
import type {
  DashboardStats,
  NextCardData,
  RevealMode,
  SpeechAccent,
  WordCard,
} from '../types';
import { getLocalToday, invokeWordCommand } from '../hooks/useOboxHost';
import { speakText, stopSpeech } from '../utils/speech';

interface StudyViewProps {
  isActive: boolean;
  dashboard: DashboardStats | null;
  accent: SpeechAccent;
  onAccentChange: (accent: SpeechAccent) => void;
  onDashboardUpdate: (stats: DashboardStats) => void;
  onError: (msg: string) => void;
}

function getCelebratedGoalForToday(today: string): number {
  try {
    const raw = window.localStorage.getItem(`wm:goal-celebrated:${today}`);
    const n = raw ? Number(raw) : 0;
    return Number.isFinite(n) ? n : 0;
  } catch {
    return 0;
  }
}

function setCelebratedGoalForToday(today: string, goal: number): void {
  try {
    window.localStorage.setItem(`wm:goal-celebrated:${today}`, String(goal));
  } catch {
    // ignore storage failures
  }
}

export const StudyView: React.FC<StudyViewProps> = ({
  isActive,
  dashboard,
  accent,
  onAccentChange,
  onDashboardUpdate,
  onError,
}) => {
  const [liveData, setLiveData] = useState<NextCardData | null>(null);
  const [historyCards, setHistoryCards] = useState<WordCard[]>([]);
  const [historyCursor, setHistoryCursor] = useState<number | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [submitting, setSubmitting] = useState<boolean>(false);
  const [speakingKey, setSpeakingKey] = useState<string | null>(null);

  // Per-card visibility state: ALWAYS defaults to 'hidden' on every new/refreshed/previous card
  const [revealMode, setRevealMode] = useState<RevealMode>('hidden');
  const [revealedPosSet, setRevealedPosSet] = useState<Record<number, boolean>>({});
  const [examplePeeked, setExamplePeeked] = useState<boolean>(false);

  // Spot-check interaction state
  const [spotSelectedId, setSpotSelectedId] = useState<string | null>(null);
  const [spotSubmitted, setSpotSubmitted] = useState<boolean>(false);

  // Daily goal completion celebration state (never triggered by 上一个)
  const [showGoalCelebration, setShowGoalCelebration] = useState<boolean>(false);

  const speechEngineMode = dashboard?.settings.speechEngine ?? 'auto';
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

  const resetCardVisibility = useCallback(() => {
    stopSpeech();
    setSpeakingKey(null);
    setRevealMode('hidden');
    setRevealedPosSet({});
    setExamplePeeked(false);
  }, []);

  const resetAllCardState = useCallback(() => {
    resetCardVisibility();
    setSpotSelectedId(null);
    setSpotSubmitted(false);
  }, [resetCardVisibility]);

  const appendHistoryCard = useCallback((card: WordCard) => {
    setHistoryCards((prev) => {
      const filtered = prev.filter((item) => item.id !== card.id);
      return [...filtered, card];
    });
  }, []);

  const fetchNextCard = useCallback(
    async (refresh = false, excludeWordId?: number) => {
      setLoading(true);
      try {
        const res = await invokeWordCommand<{ ok: boolean; data: NextCardData }>(
          'wordMemory.nextCard',
          {
            today: getLocalToday(),
            refresh,
            ...(excludeWordId ? { excludeWordId } : {}),
          },
        );
        if (res?.data) {
          setLiveData(res.data);
          setHistoryCursor(null);
          resetAllCardState();
        }
      } catch (err) {
        onError(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
      }
    },
    [onError, resetAllCardState],
  );

  // Initial load: fetch today's history (for Previous button) + first live card
  useEffect(() => {
    let active = true;
    const init = async () => {
      setLoading(true);
      try {
        const [histRes, nextRes] = await Promise.all([
          invokeWordCommand<{ ok: boolean; cards?: WordCard[]; history?: WordCard[] }>(
            'wordMemory.getTodayHistory',
            { today: getLocalToday() },
          ).catch(() => ({ ok: true, cards: [] as WordCard[], history: [] as WordCard[] })),
          invokeWordCommand<{ ok: boolean; data: NextCardData }>('wordMemory.nextCard', {
            today: getLocalToday(),
            refresh: false,
          }),
        ]);
        if (!active) return;
        const loadedHistory = histRes?.cards ?? histRes?.history ?? [];
        if (Array.isArray(loadedHistory)) {
          setHistoryCards(loadedHistory);
        }
        if (nextRes?.data) {
          setLiveData(nextRes.data);
          setHistoryCursor(null);
          resetAllCardState();
        }
      } catch (err) {
        if (active) {
          onError(err instanceof Error ? err.message : String(err));
        }
      } finally {
        if (active) setLoading(false);
      }
    };
    void init();
    return () => {
      active = false;
    };
  }, [onError, resetAllCardState]);

  useEffect(() => {
    if (!isActive) {
      stopSpeech();
      setSpeakingKey(null);
    }
  }, [isActive]);

  const inUnfinishedSpotCheck =
    historyCursor === null && Boolean(liveData?.isSpotCheck) && !spotSubmitted;

  const canGoPrevious = (() => {
    if (loading || submitting || inUnfinishedSpotCheck) return false;
    if (historyCursor === null) {
      return historyCards.length > 0;
    }
    return historyCursor > 0;
  })();

  const handlePrevious = useCallback(() => {
    if (!canGoPrevious) return;
    // Going to previous card must NEVER show the goal celebration screen
    setShowGoalCelebration(false);
    if (historyCursor === null) {
      const lastIdx = historyCards.length - 1;
      if (lastIdx >= 0) {
        setHistoryCursor(lastIdx);
        resetCardVisibility();
      }
    } else if (historyCursor > 0) {
      setHistoryCursor(historyCursor - 1);
      resetCardVisibility();
    }
  }, [canGoPrevious, historyCards.length, historyCursor, resetCardVisibility]);

  const handleContinueAfterGoal = useCallback(async () => {
    if (loading || submitting) return;
    setShowGoalCelebration(false);
    await fetchNextCard(false, liveData?.card.id);
  }, [fetchNextCard, liveData?.card.id, loading, submitting]);

  const handleNext = useCallback(async () => {
    if (loading || submitting) return;

    // 1. If browsing earlier today's history, step forward cleanly
    if (historyCursor !== null) {
      if (historyCursor < historyCards.length - 1) {
        setHistoryCursor(historyCursor + 1);
        resetCardVisibility();
        return;
      }
      if (liveData && !liveData.isSpotCheck) {
        setHistoryCursor(null);
        resetCardVisibility();
        return;
      }
      await fetchNextCard(false, liveData?.card.id);
      return;
    }

    if (!liveData) return;

    // 2. Completed spot-check -> continue to next study card
    if (liveData.isSpotCheck) {
      if (!spotSubmitted) return;
      await fetchNextCard(false, liveData.card.id);
      return;
    }

    // 3. Regular study card -> mark studied in SQLite, push to today's history, check daily goal
    setSubmitting(true);
    try {
      const today = getLocalToday();
      const res = await invokeWordCommand<{
        ok: boolean;
        card?: WordCard;
        dashboard?: DashboardStats;
      }>('wordMemory.markStudied', {
        wordId: liveData.card.id,
        today,
      });
      appendHistoryCard(res?.card ?? liveData.card);
      if (res?.dashboard) {
        onDashboardUpdate(res.dashboard);
        const nextGoal = res.dashboard.settings.dailyGoal;
        const nextDone = res.dashboard.todayTotalDone;
        if (nextGoal > 0 && nextDone >= nextGoal && getCelebratedGoalForToday(today) < nextGoal) {
          setCelebratedGoalForToday(today, nextGoal);
          stopSpeech();
          setSpeakingKey(null);
          setShowGoalCelebration(true);
          return;
        }
      }
      await fetchNextCard(false, liveData.card.id);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  }, [
    appendHistoryCard,
    fetchNextCard,
    historyCards.length,
    historyCursor,
    liveData,
    loading,
    onDashboardUpdate,
    onError,
    resetCardVisibility,
    spotSubmitted,
    submitting,
  ]);

  const handleSpotSelect = useCallback(
    async (optionId: string) => {
      if (!liveData || !liveData.isSpotCheck || spotSubmitted || submitting) return;
      setSpotSelectedId(optionId);
      setSpotSubmitted(true);
      setSubmitting(true);

      const chosen = liveData.choices.find((c) => c.id === optionId);
      const correctOpt = liveData.choices.find((c) => c.id === liveData.correctOptionId);
      const isCorrect = optionId === liveData.correctOptionId;

      try {
        const res = await invokeWordCommand<{ ok: boolean; dashboard?: DashboardStats }>(
          'wordMemory.submitSpotCheck',
          {
            wordId: liveData.card.id,
            correct: isCorrect,
            chosenMeaning: chosen?.text ?? '',
            correctMeaning: correctOpt?.text ?? liveData.card.summaryMeaning,
            today: getLocalToday(),
          },
        );
        if (res?.dashboard) {
          onDashboardUpdate(res.dashboard);
        }
      } catch (err) {
        onError(err instanceof Error ? err.message : String(err));
      } finally {
        setSubmitting(false);
      }
    },
    [liveData, onDashboardUpdate, onError, spotSubmitted, submitting],
  );

  // Keyboard shortcuts (active ONLY while 学习 tab is visible)
  useEffect(() => {
    if (!isActive) return;
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
      if (loading || submitting) return;

      const currentVisibleCard =
        historyCursor !== null ? historyCards[historyCursor] : liveData?.card ?? null;

      if ((e.key === 'v' || e.key === 'V') && currentVisibleCard) {
        e.preventDefault();
        void playAudio(`word-${currentVisibleCard.id}`, currentVisibleCard.word, currentVisibleCard.phonetic);
        return;
      }

      if (showGoalCelebration) {
        if (e.key === 'ArrowRight' || e.key === 'Enter') {
          e.preventDefault();
          void handleContinueAfterGoal();
        } else if (e.key === 'ArrowLeft' && canGoPrevious) {
          e.preventDefault();
          handlePrevious();
        }
        return;
      }

      if (inUnfinishedSpotCheck) {
        return;
      }

      if (e.key === 'ArrowLeft') {
        if (canGoPrevious) {
          e.preventDefault();
          handlePrevious();
        }
        return;
      }
      if (e.key === 'ArrowRight' || e.key === 'Enter') {
        e.preventDefault();
        void handleNext();
        return;
      }

      if (historyCursor === null && liveData?.isSpotCheck) {
        if ((e.key === 'e' || e.key === 'E') && spotSubmitted && liveData.card.exampleEn) {
          e.preventDefault();
          void playAudio(`ex-${liveData.card.id}`, liveData.card.exampleEn);
        }
        return;
      }

      if (e.key === ' ') {
        e.preventDefault();
        setRevealMode((prev) =>
          prev === 'hidden' ? 'pos' : prev === 'pos' ? 'full' : 'hidden',
        );
      } else if ((e.key === 'r' || e.key === 'R') && historyCursor === null && liveData) {
        e.preventDefault();
        void fetchNextCard(true, liveData.card.id);
      } else if (
        (e.key === 'e' || e.key === 'E') &&
        currentVisibleCard?.exampleEn &&
        (revealMode === 'full' || (revealMode === 'pos' && examplePeeked))
      ) {
        e.preventDefault();
        void playAudio(`ex-${currentVisibleCard.id}`, currentVisibleCard.exampleEn);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    canGoPrevious,
    examplePeeked,
    fetchNextCard,
    handleContinueAfterGoal,
    handleNext,
    handlePrevious,
    historyCards,
    historyCursor,
    inUnfinishedSpotCheck,
    isActive,
    liveData,
    loading,
    playAudio,
    revealMode,
    showGoalCelebration,
    spotSubmitted,
    submitting,
  ]);

  const goal = dashboard?.settings.dailyGoal ?? 30;
  const done = dashboard?.todayTotalDone ?? 0;
  const pct = Math.min(100, Math.round((done / Math.max(1, goal)) * 100));

  if (loading && !liveData && historyCursor === null) {
    return (
      <div className="wm-study-stage">
        <div className="wm-card">
          <span className="wm-skeleton" style={{ width: '48%', height: 28 }} />
          <span className="wm-skeleton" style={{ width: '100%', height: 32 }} />
          <span className="wm-skeleton" style={{ width: '88%' }} />
          <span className="wm-skeleton" style={{ width: '74%' }} />
        </div>
      </div>
    );
  }

  if (!liveData && historyCursor === null) {
    return (
      <div className="wm-study-stage">
        <div className="wm-panel wm-empty-state">
          <div>暂无可学习的单词</div>
          <button
            type="button"
            className="wm-btn-primary"
            onClick={() => void fetchNextCard(true)}
          >
            重新加载
          </button>
        </div>
      </div>
    );
  }

  // Daily Goal Completed Celebration Screen (never displayed when stepping back via 上一个)
  if (historyCursor === null && showGoalCelebration) {
    return (
      <div className="wm-study-stage">
        <div className="wm-progress-strip">
          <span>
            今日进度 {done} / {goal} 词 · 目标已达成
          </span>
          <span>连续打卡 {dashboard?.streakDays ?? 1} 天</span>
        </div>
        <div className="wm-progress-bar-track">
          <div className="wm-progress-bar-fill is-complete" style={{ width: '100%' }} />
        </div>

        <section className="wm-card wm-goal-celebrate" aria-label="今日学习目标已达成">
          <div className="wm-goal-celebrate-icon" aria-hidden="true">
            <Trophy size={26} />
          </div>
          <h2 className="wm-goal-celebrate-title">太棒了，今日学习目标已完成！</h2>
          <p className="wm-goal-celebrate-desc">
            你已完成今天设定的 {goal} 词学习计划，记忆曲线已自动同步更新。可以点击下方继续加练，或稍后再回来复习巩固。
          </p>

          <div className="wm-goal-celebrate-metrics">
            <div className="wm-goal-metric">
              <span className="wm-goal-metric-label">今日已完成</span>
              <strong className="wm-goal-metric-val">{done} 词</strong>
            </div>
            <div className="wm-goal-metric">
              <span className="wm-goal-metric-label">新词 / 复习</span>
              <strong className="wm-goal-metric-val">
                {dashboard?.todayNewLearned ?? 0} / {dashboard?.todayReviewed ?? 0}
              </strong>
            </div>
            <div className="wm-goal-metric">
              <span className="wm-goal-metric-label">连续打卡</span>
              <strong className="wm-goal-metric-val">{dashboard?.streakDays ?? 1} 天</strong>
            </div>
          </div>

          <div className="wm-goal-celebrate-actions">
            {canGoPrevious && (
              <button
                type="button"
                className="wm-nav-step-btn"
                onClick={handlePrevious}
                title="回顾刚刚学习过的单词 (快捷键 ←)"
              >
                <ArrowLeft size={15} />
                上一个
              </button>
            )}
            <button
              type="button"
              className="wm-nav-step-btn is-primary"
              disabled={loading || submitting}
              onClick={() => void handleContinueAfterGoal()}
              title="继续学习更多单词 (快捷键 Enter / →)"
            >
              继续学习
              <ArrowRight size={15} />
            </button>
          </div>
        </section>
      </div>
    );
  }

  // Inline Random Spot-Check Mode (judges memory automatically)
  if (historyCursor === null && liveData && liveData.isSpotCheck) {
    const { card } = liveData;
    const isCorrect = spotSubmitted && spotSelectedId === liveData.correctOptionId;

    return (
      <div className="wm-study-stage">
        <div className="wm-progress-strip">
          <span>
            今日进度 {done} / {goal} 词 · 新词 {dashboard?.todayNewLearned ?? 0} /{' '}
            {dashboard?.settings.dailyNewWords ?? 20}
          </span>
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
        <div className="wm-progress-bar-track">
          <div className="wm-progress-bar-fill" style={{ width: `${pct}%` }} />
        </div>

        <div className="wm-card">
          <div className="wm-spot-header">
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <Sparkles size={14} />
              随机抽查 ·{' '}
              {liveData.spotCheckSource === 'history' ? '历史记忆回顾' : '今日学习检验'}
            </span>
            <span className="wm-rank-caption">
              {card.wordlist} · #{card.rank}
            </span>
          </div>

          <div className="wm-word-line">
            <span className="wm-word-text">{card.word}</span>
            {card.phonetic && <span className="wm-phonetic">/{card.phonetic}/</span>}
            <button
              type="button"
              className={`wm-speak-btn ${speakingKey === `word-${card.id}` ? 'is-speaking' : ''}`}
              onClick={() => void playAudio(`word-${card.id}`, card.word, card.phonetic)}
              title="播放单词发音 (快捷键 V)"
              aria-label={`播放 ${card.word} 发音`}
            >
              <Volume2 size={14} />
            </button>
          </div>

          <div className="wm-choice-list">
            {liveData.choices.map((opt, idx) => {
              const isSelected = spotSelectedId === opt.id;
              const isRightOpt = opt.id === liveData.correctOptionId;
              let cls = 'wm-choice-btn';
              if (spotSubmitted) {
                if (isRightOpt) cls += ' is-correct';
                else if (isSelected) cls += ' is-wrong';
              } else if (isSelected) {
                cls += ' is-selected';
              }
              return (
                <button
                  key={opt.id}
                  type="button"
                  className={cls}
                  disabled={spotSubmitted || submitting}
                  onClick={() => void handleSpotSelect(opt.id)}
                >
                  <span className="wm-choice-marker is-radio">
                    {String.fromCharCode(65 + idx)}
                  </span>
                  <span className="wm-choice-text">{opt.text}</span>
                </button>
              );
            })}
          </div>

          {spotSubmitted && (
            <div className="wm-example-box">
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  marginBottom: 4,
                }}
              >
                {isCorrect ? (
                  <span className="wm-status-ok">
                    <CheckCircle2 size={14} /> 抽查通过，记忆曲线已自动巩固
                  </span>
                ) : (
                  <span className="wm-status-bad">
                    <XCircle size={14} /> 回答有误，已自动记入错题本并缩短复习间隔
                  </span>
                )}
              </div>
              {card.exampleEn && (
                <div className="wm-example-en-row">
                  <div className="wm-example-en">{card.exampleEn}</div>
                  <button
                    type="button"
                    className={`wm-speak-btn wm-speak-btn-sm ${
                      speakingKey === `ex-${card.id}` ? 'is-speaking' : ''
                    }`}
                    onClick={() => void playAudio(`ex-${card.id}`, card.exampleEn)}
                    title="播放例句发音 (快捷键 E)"
                    aria-label="播放例句发音"
                  >
                    <Volume2 size={13} />
                  </button>
                </div>
              )}
              {card.exampleZh && <div className="wm-example-zh">{card.exampleZh}</div>}
            </div>
          )}
        </div>

        {/* Navigation bar: Previous is DISABLED during test, ENABLED once test is submitted */}
        <div className="wm-nav-action-bar">
          <button
            type="button"
            className="wm-nav-step-btn"
            disabled={!canGoPrevious}
            onClick={handlePrevious}
            title={
              inUnfinishedSpotCheck
                ? '随机抽查进行中，完成答题后可回顾上一个'
                : '回顾今天之前学习的单词 (快捷键 ←)'
            }
          >
            <ArrowLeft size={15} />
            上一个
          </button>
          <button
            type="button"
            className="wm-nav-step-btn is-primary"
            disabled={!spotSubmitted || loading || submitting}
            onClick={() => void handleNext()}
          >
            继续学习
            <ArrowRight size={15} />
          </button>
        </div>
      </div>
    );
  }

  // Standard Compact Flashcard Mode (either live card or today's history card)
  const isViewingHistory = historyCursor !== null;
  const activeCard = isViewingHistory ? historyCards[historyCursor] : liveData!.card;
  const defs =
    activeCard.definitions.length > 0
      ? activeCard.definitions
      : [{ pos: 'def', zh: activeCard.summaryMeaning, en: '' }];

  const togglePosReveal = (index: number) => {
    setRevealedPosSet((prev) => ({ ...prev, [index]: !prev[index] }));
  };

  const cardTagText = isViewingHistory
    ? `回顾今日 · ${historyCursor + 1}/${historyCards.length}`
    : liveData?.cardSource === 'error_book'
      ? '错题巩固'
      : liveData?.cardSource === 'review'
        ? '复习巩固'
        : '新词学习';

  return (
    <div className="wm-study-stage">
      <div className="wm-progress-strip">
        <span>
          今日进度 {done} / {goal} 词 · 新词 {dashboard?.todayNewLearned ?? 0} /{' '}
          {dashboard?.settings.dailyNewWords ?? 20} · 连续 {dashboard?.streakDays ?? 0} 天
        </span>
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
      <div className="wm-progress-bar-track">
        <div className="wm-progress-bar-fill" style={{ width: `${pct}%` }} />
      </div>

      <article className="wm-card" aria-label="单词学习卡片">
        {/* Row 1: Word + Phonetic + Audio + Rank & Refresh */}
        <div className="wm-card-top">
          <div className="wm-word-line">
            <span className="wm-word-text">{activeCard.word}</span>
            {activeCard.phonetic && (
              <span className="wm-phonetic">/{activeCard.phonetic}/</span>
            )}
            <button
              type="button"
              className={`wm-speak-btn ${speakingKey === `word-${activeCard.id}` ? 'is-speaking' : ''}`}
              onClick={() => void playAudio(`word-${activeCard.id}`, activeCard.word, activeCard.phonetic)}
              title="播放单词发音 (快捷键 V)"
              aria-label={`播放 ${activeCard.word} 发音`}
            >
              <Volume2 size={14} />
            </button>
          </div>
          <div className="wm-card-meta-actions">
            <span className="wm-rank-caption">
              {activeCard.wordlist} · #{activeCard.rank}
            </span>
            {!isViewingHistory && (
              <button
                type="button"
                className="wm-icon-btn"
                disabled={loading || submitting}
                onClick={() => void fetchNextCard(true, activeCard.id)}
                title="按词频加权随机切换下一个单词 (快捷键 R)"
              >
                <RefreshCw size={13} />
                换一词
              </button>
            )}
          </div>
        </div>

        {/* Row 2: 3-Way Segmented Control: 隐藏 | 显示词性 | 全显示 */}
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
          <span
            className={`wm-card-source-label ${
              !isViewingHistory && liveData?.cardSource === 'error_book' ? 'is-error-book' : ''
            }`}
          >
            {cardTagText}
          </span>
        </div>

        {/* Definitions List (genuine grammatical POS only) */}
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

        {/* Example Sentence + Translation + Audio (wraps naturally) */}
        <div className="wm-example-box">
          {revealMode === 'full' || (revealMode === 'pos' && examplePeeked) ? (
            <>
              {activeCard.exampleEn && (
                <div className="wm-example-en-row">
                  <div className="wm-example-en">{activeCard.exampleEn}</div>
                  <button
                    type="button"
                    className={`wm-speak-btn wm-speak-btn-sm ${
                      speakingKey === `ex-${activeCard.id}` ? 'is-speaking' : ''
                    }`}
                    onClick={() => void playAudio(`ex-${activeCard.id}`, activeCard.exampleEn)}
                    title="播放例句发音 (快捷键 E)"
                    aria-label="播放例句发音"
                  >
                    <Volume2 size={13} />
                  </button>
                </div>
              )}
              {activeCard.exampleZh && (
                <div className="wm-example-zh">{activeCard.exampleZh}</div>
              )}
              {activeCard.inflection && (
                <div className="wm-inflection-note">词形：{activeCard.inflection}</div>
              )}
              {revealMode === 'full' && activeCard.domainDef && (
                <div className="wm-inflection-note">专业/缩写补充：{activeCard.domainDef}</div>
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

      {/* Previous / Next Navigation Bar */}
      <div className="wm-nav-action-bar">
        <button
          type="button"
          className="wm-nav-step-btn"
          disabled={!canGoPrevious}
          onClick={handlePrevious}
          title="回顾今天之前学习的单词 (快捷键 ←)"
        >
          <ArrowLeft size={15} />
          上一个
        </button>
        <button
          type="button"
          className="wm-nav-step-btn is-primary"
          disabled={loading || submitting}
          onClick={() => void handleNext()}
          title="学习下一个单词 (快捷键 → / Enter)"
        >
          {isViewingHistory
            ? historyCursor < historyCards.length - 1
              ? '下一个回顾'
              : '返回当前学习'
            : '下一个'}
          <ArrowRight size={15} />
        </button>
      </div>

      <div className="wm-shortcut-hint">
        快捷键：Space 切换显示 · V 单词发音 · E 例句发音 · ← 上一个 · → / Enter 下一个 · R 换一词
      </div>
    </div>
  );
};
