import React, { useCallback, useEffect, useState } from 'react';
import {
  CheckCircle2,
  RefreshCw,
  Sparkles,
  XCircle,
} from 'lucide-react';
import type { DashboardStats, NextCardData, RevealMode } from '../types';
import { getLocalToday, invokeWordCommand } from '../hooks/useOboxHost';

interface StudyViewProps {
  dashboard: DashboardStats | null;
  onDashboardUpdate: (stats: DashboardStats) => void;
  onError: (msg: string) => void;
}

const RATING_META = [
  { rating: 1, title: '忘记', cls: 'is-again', key: '1' },
  { rating: 2, title: '困难', cls: 'is-hard', key: '2' },
  { rating: 3, title: '记得', cls: 'is-good', key: '3' },
  { rating: 4, title: '简单', cls: 'is-easy', key: '4' },
];

export const StudyView: React.FC<StudyViewProps> = ({
  dashboard,
  onDashboardUpdate,
  onError,
}) => {
  const [nextData, setNextData] = useState<NextCardData | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [submitting, setSubmitting] = useState<boolean>(false);

  // Per-card visibility state: ALWAYS defaults to 'hidden' on every new/refreshed card
  const [revealMode, setRevealMode] = useState<RevealMode>('hidden');
  const [revealedPosSet, setRevealedPosSet] = useState<Record<number, boolean>>({});
  const [examplePeeked, setExamplePeeked] = useState<boolean>(false);

  // Spot-check interaction state
  const [spotSelectedId, setSpotSelectedId] = useState<string | null>(null);
  const [spotSubmitted, setSpotSubmitted] = useState<boolean>(false);

  const resetCardState = useCallback(() => {
    setRevealMode('hidden');
    setRevealedPosSet({});
    setExamplePeeked(false);
    setSpotSelectedId(null);
    setSpotSubmitted(false);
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
          setNextData(res.data);
          resetCardState();
        }
      } catch (err) {
        onError(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
      }
    },
    [onError, resetCardState],
  );

  useEffect(() => {
    void fetchNextCard(false);
  }, [fetchNextCard]);

  const handleRate = useCallback(
    async (rating: number) => {
      if (!nextData || nextData.isSpotCheck || submitting) return;
      setSubmitting(true);
      try {
        const res = await invokeWordCommand<{ ok: boolean; dashboard?: DashboardStats }>(
          'wordMemory.submitReview',
          {
            wordId: nextData.card.id,
            rating,
            today: getLocalToday(),
          },
        );
        if (res?.dashboard) {
          onDashboardUpdate(res.dashboard);
        }
        await fetchNextCard(false, nextData.card.id);
      } catch (err) {
        onError(err instanceof Error ? err.message : String(err));
      } finally {
        setSubmitting(false);
      }
    },
    [fetchNextCard, nextData, onDashboardUpdate, onError, submitting],
  );

  const handleSpotSelect = useCallback(
    async (optionId: string) => {
      if (!nextData || !nextData.isSpotCheck || spotSubmitted || submitting) return;
      setSpotSelectedId(optionId);
      setSpotSubmitted(true);
      setSubmitting(true);

      const chosen = nextData.choices.find((c) => c.id === optionId);
      const correctOpt = nextData.choices.find((c) => c.id === nextData.correctOptionId);
      const isCorrect = optionId === nextData.correctOptionId;

      try {
        const res = await invokeWordCommand<{ ok: boolean; dashboard?: DashboardStats }>(
          'wordMemory.submitSpotCheck',
          {
            wordId: nextData.card.id,
            correct: isCorrect,
            chosenMeaning: chosen?.text ?? '',
            correctMeaning: correctOpt?.text ?? nextData.card.summaryMeaning,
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
    [nextData, onDashboardUpdate, onError, spotSubmitted, submitting],
  );

  // Keyboard shortcuts for fast study flow
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
      if (!nextData || loading || submitting) return;

      if (nextData.isSpotCheck) {
        if (spotSubmitted && (e.key === 'Enter' || e.key === ' ')) {
          e.preventDefault();
          void fetchNextCard(false, nextData.card.id);
        }
        return;
      }

      if (e.key === ' ') {
        e.preventDefault();
        setRevealMode((prev) =>
          prev === 'hidden' ? 'pos' : prev === 'pos' ? 'full' : 'hidden',
        );
      } else if (e.key === '1' || e.key === '2' || e.key === '3' || e.key === '4') {
        e.preventDefault();
        void handleRate(Number(e.key));
      } else if (e.key === 'r' || e.key === 'R') {
        e.preventDefault();
        void fetchNextCard(true, nextData.card.id);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [fetchNextCard, handleRate, loading, nextData, spotSubmitted, submitting]);

  const goal = dashboard?.settings.dailyGoal ?? 30;
  const done = dashboard?.todayTotalDone ?? 0;
  const pct = Math.min(100, Math.round((done / Math.max(1, goal)) * 100));

  if (loading && !nextData) {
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

  if (!nextData) {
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

  const { card } = nextData;

  // Inline Random Spot-Check Mode
  if (nextData.isSpotCheck) {
    const isCorrect = spotSubmitted && spotSelectedId === nextData.correctOptionId;
    return (
      <div className="wm-study-stage">
        <div className="wm-progress-strip">
          <span>
            今日进度 {done} / {goal} 词 · 新词 {dashboard?.todayNewLearned ?? 0} /{' '}
            {dashboard?.settings.dailyNewWords ?? 20}
          </span>
          <span>随机抽查</span>
        </div>
        <div className="wm-progress-bar-track">
          <div className="wm-progress-bar-fill" style={{ width: `${pct}%` }} />
        </div>

        <div className="wm-card">
          <div className="wm-spot-header">
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <Sparkles size={14} />
              随机抽查 ·{' '}
              {nextData.spotCheckSource === 'history' ? '历史记忆回顾' : '今日学习巩固'}
            </span>
            <span className="wm-rank-caption">
              {card.wordlist} · #{card.rank}
            </span>
          </div>

          <div className="wm-word-line">
            <span className="wm-word-text">{card.word}</span>
            {card.phonetic && <span className="wm-phonetic">/{card.phonetic}/</span>}
          </div>

          <div className="wm-choice-list">
            {nextData.choices.map((opt, idx) => {
              const isSelected = spotSelectedId === opt.id;
              const isRightOpt = opt.id === nextData.correctOptionId;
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
            <>
              <div className="wm-example-box">
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 4 }}>
                  {isCorrect ? (
                    <span className="wm-status-ok">
                      <CheckCircle2 size={14} /> 抽查通过，记忆曲线已巩固
                    </span>
                  ) : (
                    <span className="wm-status-bad">
                      <XCircle size={14} /> 回答有误，已自动记录到错题本
                    </span>
                  )}
                </div>
                {card.exampleEn && <div className="wm-example-en">{card.exampleEn}</div>}
                {card.exampleZh && <div className="wm-example-zh">{card.exampleZh}</div>}
              </div>

              <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                <button
                  type="button"
                  className="wm-btn-primary"
                  onClick={() => void fetchNextCard(false, card.id)}
                >
                  继续学习
                </button>
              </div>
            </>
          )}
        </div>
      </div>
    );
  }

  // Standard Compact Flashcard Mode
  const defs = card.definitions.length > 0 ? card.definitions : [{ pos: 'def', zh: card.summaryMeaning, en: '' }];
  const togglePosReveal = (index: number) => {
    setRevealedPosSet((prev) => ({ ...prev, [index]: !prev[index] }));
  };

  return (
    <div className="wm-study-stage">
      <div className="wm-progress-strip">
        <span>
          今日进度 {done} / {goal} 词 · 新词 {dashboard?.todayNewLearned ?? 0} /{' '}
          {dashboard?.settings.dailyNewWords ?? 20}
        </span>
        <span>
          待复习 {dashboard?.dueReviews ?? 0} · 连续 {dashboard?.streakDays ?? 0} 天
        </span>
      </div>
      <div className="wm-progress-bar-track">
        <div className="wm-progress-bar-fill" style={{ width: `${pct}%` }} />
      </div>

      <article className="wm-card" aria-label="单词学习卡片">
        {/* Row 1: Word + Phonetic + Rank & Refresh */}
        <div className="wm-card-top">
          <div className="wm-word-line">
            <span className="wm-word-text">{card.word}</span>
            {card.phonetic && <span className="wm-phonetic">/{card.phonetic}/</span>}
          </div>

          <div className="wm-card-meta-actions">
            <span className="wm-rank-caption">
              {card.wordlist} · #{card.rank}
            </span>
            <button
              type="button"
              className="wm-icon-btn"
              disabled={loading || submitting}
              onClick={() => void fetchNextCard(true, card.id)}
              title="按词频加权随机切换下一个单词 (快捷键 R)"
            >
              <RefreshCw size={13} />
              换一词
            </button>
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

          <span className="wm-fsrs-caption">
            {card.reps > 0
              ? `记忆稳定度 ${card.stability.toFixed(1)}d · 回忆率 ${card.retrievability}%`
              : '新词 · FSRS-5'}
          </span>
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

        {/* Example Sentence + Translation (wraps naturally) */}
        <div className="wm-example-box">
          {revealMode === 'full' || (revealMode === 'pos' && examplePeeked) ? (
            <>
              {card.exampleEn && <div className="wm-example-en">{card.exampleEn}</div>}
              {card.exampleZh && <div className="wm-example-zh">{card.exampleZh}</div>}
              {card.inflection && (
                <div className="wm-inflection-note">词形：{card.inflection}</div>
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
              <span className="wm-skeleton" style={{ width: '92%', height: 14 }} aria-hidden="true" />
              <span className="wm-skeleton" style={{ width: '68%', height: 13 }} aria-hidden="true" />
            </>
          )}
        </div>
      </article>

      {/* FSRS-5 Memory Rating Bar */}
      <div className="wm-rating-bar">
        {RATING_META.map((meta) => {
          const preview = card.previews.find((p) => p.rating === meta.rating);
          return (
            <button
              key={meta.rating}
              type="button"
              className={`wm-rate-btn ${meta.cls}`}
              disabled={loading || submitting}
              onClick={() => void handleRate(meta.rating)}
            >
              <span className="wm-rate-title">{meta.title}</span>
              <span className="wm-rate-sub">{preview?.label ?? '—'}</span>
            </button>
          );
        })}
      </div>

      <div className="wm-shortcut-hint">
        快捷键：Space 切换显示模式 · 1-4 记忆反馈 · R 加权换一词
      </div>
    </div>
  );
};
