import React, { useCallback, useEffect, useState } from 'react';
import { BarChart3, CheckCircle2, RefreshCw, Volume2 } from 'lucide-react';
import type {
  ProgressBucket,
  ProgressPeriod,
  ProgressStats,
  SpeechAccent,
  SpeechEngineMode,
} from '../types';
import { getLocalToday, invokeWordCommand } from '../hooks/useOboxHost';
import { speakText } from '../utils/speech';

interface ProgressViewProps {
  isActive: boolean;
  accent: SpeechAccent;
  speechEngineMode: SpeechEngineMode;
  refreshSignal: number;
  onError: (msg: string) => void;
}

const PERIOD_META: Record<ProgressPeriod, { label: string; hint: string }> = {
  day: { label: '每日', hint: '近 14 天每日学习与错误趋势' },
  week: { label: '每周', hint: '近 8 周每周学习与错误汇总' },
  month: { label: '每月', hint: '近 6 个月每月学习与错误汇总' },
};

export const ProgressView: React.FC<ProgressViewProps> = ({
  isActive,
  accent,
  speechEngineMode,
  refreshSignal,
  onError,
}) => {
  const [period, setPeriod] = useState<ProgressPeriod>('day');
  const [stats, setStats] = useState<ProgressStats | null>(null);
  const [loading, setLoading] = useState<boolean>(false);
  const [hoveredIdx, setHoveredIdx] = useState<number | null>(null);
  const [speakingWordId, setSpeakingWordId] = useState<number | null>(null);

  const loadProgress = useCallback(
    async (targetPeriod: ProgressPeriod) => {
      setLoading(true);
      try {
        const res = await invokeWordCommand<{ ok: boolean; progress: ProgressStats }>(
          'wordMemory.getProgressStats',
          { today: getLocalToday(), period: targetPeriod },
        );
        if (res?.progress) {
          setStats(res.progress);
          setHoveredIdx(null);
        }
      } catch (err) {
        onError(err instanceof Error ? err.message : String(err));
      } finally {
        setLoading(false);
      }
    },
    [onError],
  );

  useEffect(() => {
    if (isActive) {
      void loadProgress(period);
    }
  }, [isActive, loadProgress, period, refreshSignal]);

  const handleSpeakWord = async (wordId: number, word: string, phonetic?: string) => {
    setSpeakingWordId(wordId);
    try {
      await speakText(word, accent, { phonetic, engineMode: speechEngineMode });
    } finally {
      setSpeakingWordId((prev) => (prev === wordId ? null : prev));
    }
  };

  const buckets = stats?.buckets ?? [];
  const activeBucket: ProgressBucket | null =
    hoveredIdx !== null && buckets[hoveredIdx]
      ? buckets[hoveredIdx]
      : buckets.length > 0
        ? buckets[buckets.length - 1]
        : null;

  // Chart scaling
  const rawMax = buckets.reduce(
    (acc, b) => Math.max(acc, b.totalStudied, b.errorCount),
    0,
  );
  const goalLineVal = period === 'day' ? stats?.dailyGoal ?? 0 : 0;
  const chartMax = Math.max(4, Math.ceil(Math.max(rawMax, goalLineVal) * 1.15));

  const svgW = 680;
  const svgH = 210;
  const padL = 36;
  const padR = 14;
  const padT = 16;
  const padB = 34;
  const plotW = svgW - padL - padR;
  const plotH = svgH - padT - padB;

  const yTicks = [0, 0.25, 0.5, 0.75, 1].map((ratio) => ({
    val: Math.round(chartMax * ratio),
    y: padT + plotH * (1 - ratio),
  }));

  const goalY =
    goalLineVal > 0 && goalLineVal <= chartMax
      ? padT + plotH * (1 - goalLineVal / chartMax)
      : null;

  const tableRows = [...buckets].reverse();

  return (
    <div className="wm-page-container wm-progress-page">
      {/* Header & Period Switcher */}
      <div className="wm-panel">
        <div className="wm-progress-head">
          <div>
            <h2 className="wm-section-title">学习进度与错误统计</h2>
            <p className="wm-section-desc">
              {PERIOD_META[period].hint}
              {stats ? `（${stats.rangeStart} 至 ${stats.rangeEnd}）` : ''}
            </p>
          </div>
          <div className="wm-progress-head-controls">
            <div className="wm-segmented" role="radiogroup" aria-label="统计周期">
              {(['day', 'week', 'month'] as ProgressPeriod[]).map((p) => (
                <button
                  key={p}
                  type="button"
                  role="radio"
                  aria-checked={period === p}
                  className={`wm-seg-btn ${period === p ? 'is-active' : ''}`}
                  onClick={() => setPeriod(p)}
                >
                  {PERIOD_META[p].label}
                </button>
              ))}
            </div>
            <button
              type="button"
              className="wm-icon-btn"
              disabled={loading}
              onClick={() => void loadProgress(period)}
              title="刷新统计数据"
            >
              <RefreshCw size={13} />
            </button>
          </div>
        </div>

        {/* 4-Column Flat KPI Strip */}
        <div className="wm-kpi-grid">
          <div className="wm-kpi-cell">
            <span className="wm-kpi-label">周期学习总计</span>
            <strong className="wm-kpi-value">{stats?.totalStudied ?? 0}</strong>
            <span className="wm-kpi-sub">
              新学 {stats?.totalNewLearned ?? 0} · 复习 {stats?.totalReviewed ?? 0}
            </span>
          </div>
          <div className="wm-kpi-cell">
            <span className="wm-kpi-label">周期错误次数</span>
            <strong className="wm-kpi-value is-danger">{stats?.totalErrors ?? 0}</strong>
            <span className="wm-kpi-sub">
              当前待巩固错题 {stats?.unresolvedErrors ?? 0} 词
            </span>
          </div>
          <div className="wm-kpi-cell">
            <span className="wm-kpi-label">抽查与测试正确率</span>
            <strong className="wm-kpi-value">
              {stats && stats.totalChecks > 0 ? `${stats.accuracyPercent.toFixed(1)}%` : '--'}
            </strong>
            <span className="wm-kpi-sub">
              {stats && stats.totalChecks > 0
                ? `答对 ${stats.totalCorrect} / ${stats.totalChecks} 题`
                : '本周期暂无测验记录'}
            </span>
          </div>
          <div className="wm-kpi-cell">
            <span className="wm-kpi-label">打卡与词库掌握</span>
            <strong className="wm-kpi-value">{stats?.streakDays ?? 0} 天</strong>
            <span className="wm-kpi-sub">
              活跃 {stats?.activeDays ?? 0} 天 · 达标 {stats?.goalMetDays ?? 0} 天 · 已学{' '}
              {stats?.learnedWords ?? 0}/{stats?.totalWords ?? 0}
            </span>
          </div>
        </div>

        {/* Chart Header & Inline Detail Readout */}
        <div className="wm-chart-section">
          <div className="wm-chart-bar-top">
            <div className="wm-chart-legend">
              <span className="wm-legend-item">
                <span className="wm-legend-dot is-study" />
                学习量（新学+复习）
              </span>
              <span className="wm-legend-item">
                <span className="wm-legend-dot is-error" />
                错误数
              </span>
              {period === 'day' && stats && stats.dailyGoal > 0 && (
                <span className="wm-legend-item">
                  <span className="wm-legend-line" />
                  日目标 {stats.dailyGoal}
                </span>
              )}
            </div>
            {activeBucket && (
              <div className="wm-chart-readout">
                <strong>{activeBucket.subLabel}</strong>
                <span>学习 {activeBucket.totalStudied}（新 {activeBucket.newLearned} / 复 {activeBucket.reviewed}）</span>
                <span className="wm-readout-err">错误 {activeBucket.errorCount}</span>
                {activeBucket.checksTotal > 0 && (
                  <span>正确率 {activeBucket.accuracyPercent.toFixed(0)}%</span>
                )}
              </div>
            )}
          </div>

          {loading && !stats ? (
            <div className="wm-empty-state" style={{ padding: '28px 0' }}>
              加载统计图表中...
            </div>
          ) : buckets.length === 0 ? (
            <div className="wm-empty-state" style={{ padding: '28px 0' }}>
              <BarChart3 size={22} style={{ opacity: 0.4 }} />
              <span>暂无可展示的进度数据</span>
            </div>
          ) : (
            <div className="wm-chart-wrap">
              <svg
                className="wm-chart-svg"
                viewBox={`0 0 ${svgW} ${svgH}`}
                role="img"
                aria-label="学习量与错误数趋势图"
              >
                {/* Horizontal gridlines + Y labels */}
                {yTicks.map((t, i) => (
                  <g key={i}>
                    <line
                      x1={padL}
                      x2={svgW - padR}
                      y1={t.y}
                      y2={t.y}
                      className="wm-chart-grid"
                    />
                    <text
                      x={padL - 8}
                      y={t.y + 3.5}
                      textAnchor="end"
                      className="wm-chart-axis-text"
                    >
                      {t.val}
                    </text>
                  </g>
                ))}

                {/* Daily Goal dashed reference line */}
                {goalY !== null && (
                  <line
                    x1={padL}
                    x2={svgW - padR}
                    y1={goalY}
                    y2={goalY}
                    className="wm-chart-goal-line"
                  />
                )}

                {/* Grouped Bars */}
                {buckets.map((bucket, idx) => {
                  const slotW = plotW / Math.max(1, buckets.length);
                  const centerX = padL + slotW * idx + slotW / 2;
                  const barW = Math.min(20, Math.max(6, slotW * 0.3));
                  const gap = Math.max(2, Math.min(4, slotW * 0.08));

                  const studyH =
                    bucket.totalStudied > 0
                      ? Math.max(3, (bucket.totalStudied / chartMax) * plotH)
                      : 0;
                  const errH =
                    bucket.errorCount > 0
                      ? Math.max(3, (bucket.errorCount / chartMax) * plotH)
                      : 0;

                  const studyX = centerX - barW - gap / 2;
                  const errX = centerX + gap / 2;
                  const isHovered = hoveredIdx === idx;

                  return (
                    <g
                      key={bucket.key}
                      className="wm-chart-col"
                      onMouseEnter={() => setHoveredIdx(idx)}
                      onMouseLeave={() => setHoveredIdx(null)}
                    >
                      <rect
                        x={padL + slotW * idx}
                        y={padT}
                        width={slotW}
                        height={plotH + padB}
                        fill={isHovered ? 'var(--wb-surface-hover)' : 'transparent'}
                        rx={4}
                        opacity={isHovered ? 0.55 : 0}
                      />
                      {/* Study Bar */}
                      <rect
                        x={studyX}
                        y={padT + plotH - studyH}
                        width={barW}
                        height={studyH}
                        rx={3}
                        className={`wm-bar-study ${isHovered ? 'is-active' : ''}`}
                      />
                      {/* Error Bar */}
                      <rect
                        x={errX}
                        y={padT + plotH - errH}
                        width={barW}
                        height={errH}
                        rx={3}
                        className={`wm-bar-error ${isHovered ? 'is-active' : ''}`}
                      />
                      {/* X Axis Label */}
                      <text
                        x={centerX}
                        y={svgH - 12}
                        textAnchor="middle"
                        className={`wm-chart-axis-text ${isHovered ? 'is-active' : ''}`}
                      >
                        {bucket.label}
                      </text>
                    </g>
                  );
                })}
              </svg>
            </div>
          )}
        </div>
      </div>

      {/* Breakdown Table */}
      <div className="wm-panel">
        <div className="wm-progress-subhead">
          <h3 className="wm-subsection-title">明细记录</h3>
          <span className="wm-section-desc">按时间倒序展示学习与错误明细</span>
        </div>
        <div className="wm-data-table-wrap">
          <table className="wm-data-table">
            <thead>
              <tr>
                <th>时间段</th>
                <th className="is-num">新学</th>
                <th className="is-num">复习</th>
                <th className="is-num">学习总计</th>
                <th className="is-num">错误</th>
                <th className="is-num">测验正确率</th>
                <th className="is-right">状态</th>
              </tr>
            </thead>
            <tbody>
              {tableRows.map((row) => (
                <tr key={row.key}>
                  <td>
                    <span className="wm-table-primary">{row.subLabel}</span>
                  </td>
                  <td className="is-num">{row.newLearned}</td>
                  <td className="is-num">{row.reviewed}</td>
                  <td className="is-num">
                    <strong>{row.totalStudied}</strong>
                  </td>
                  <td className={`is-num ${row.errorCount > 0 ? 'is-danger-text' : ''}`}>
                    {row.errorCount}
                  </td>
                  <td className="is-num">
                    {row.checksTotal > 0
                      ? `${row.accuracyPercent.toFixed(0)}% (${row.checksCorrect}/${row.checksTotal})`
                      : '—'}
                  </td>
                  <td className="is-right">
                    {period === 'day' ? (
                      row.goalMet ? (
                        <span className="wm-status-ok">
                          <CheckCircle2 size={12} /> 达标
                        </span>
                      ) : row.totalStudied > 0 ? (
                        <span className="wm-table-muted">进行中</span>
                      ) : (
                        <span className="wm-table-muted">未学习</span>
                      )
                    ) : row.totalStudied > 0 ? (
                      <span className="wm-status-ok">活跃</span>
                    ) : (
                      <span className="wm-table-muted">无记录</span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      {/* Period Error Words */}
      <div className="wm-panel">
        <div className="wm-progress-subhead">
          <h3 className="wm-subsection-title">本周期易错词</h3>
          <span className="wm-section-desc">
            统计选定周期内答错频次最高的单词
          </span>
        </div>
        {!stats || stats.recentErrors.length === 0 ? (
          <div className="wm-empty-state" style={{ padding: '20px 0' }}>
            本周期暂无错误单词记录，继续保持！
          </div>
        ) : (
          <div className="wm-table-list">
            {stats.recentErrors.map((item) => (
              <div key={item.wordId} className="wm-list-row">
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div className="wm-inline-word-row">
                    <strong style={{ fontSize: 15 }}>{item.word}</strong>
                    {item.phonetic && (
                      <span className="wm-phonetic" style={{ fontSize: 12 }}>
                        /{item.phonetic}/
                      </span>
                    )}
                    <button
                      type="button"
                      className={`wm-speak-btn wm-speak-btn-sm ${
                        speakingWordId === item.wordId ? 'is-speaking' : ''
                      }`}
                      onClick={() => void handleSpeakWord(item.wordId, item.word, item.phonetic)}
                      title="播放单词发音"
                      aria-label={`播放 ${item.word} 发音`}
                    >
                      <Volume2 size={13} />
                    </button>
                    <span className="wm-rank-caption">{item.wordlist}</span>
                  </div>
                  <div className="wm-section-desc" style={{ marginTop: 3 }}>
                    {item.summaryMeaning}
                  </div>
                </div>
                <div className="wm-error-stat-col">
                  <span className="wm-error-count-text">错 {item.wrongCount} 次</span>
                  <span className="wm-table-muted">
                    {item.resolved ? '已掌握' : '待巩固'}
                  </span>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
