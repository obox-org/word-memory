import React, { useCallback, useState } from 'react';
import {
  BookOpen,
  Check,
  CheckCircle2,
  Play,
  RotateCcw,
  Volume2,
  XCircle,
} from 'lucide-react';
import type {
  DashboardStats,
  NavTab,
  QuizGradeItem,
  QuizMode,
  QuizQuestion,
  SpeechAccent,
  SpeechEngineMode,
} from '../types';
import { getLocalToday, invokeWordCommand } from '../hooks/useOboxHost';
import { speakText, stopSpeech } from '../utils/speech';

interface QuizViewProps {
  learnedWords: number;
  accent: SpeechAccent;
  speechEngineMode: SpeechEngineMode;
  onAccentChange: (accent: SpeechAccent) => void;
  onDashboardUpdate: (stats: DashboardStats) => void;
  onError: (msg: string) => void;
  onNavigateTab: (tab: NavTab) => void;
}

export const QuizView: React.FC<QuizViewProps> = ({
  learnedWords,
  accent,
  speechEngineMode,
  onAccentChange,
  onDashboardUpdate,
  onError,
  onNavigateTab,
}) => {
  const [quizMode, setQuizMode] = useState<QuizMode>('mixed');
  const [questions, setQuestions] = useState<QuizQuestion[]>([]);
  const [currentIndex, setCurrentIndex] = useState<number>(0);
  const [answersMap, setAnswersMap] = useState<Record<number, string[]>>({});
  const [loading, setLoading] = useState<boolean>(false);
  const [submitting, setSubmitting] = useState<boolean>(false);
  const [emptyNotice, setEmptyNotice] = useState<boolean>(false);
  const [speakingKey, setSpeakingKey] = useState<string | null>(null);
  const [gradeReport, setGradeReport] = useState<{
    correctCount: number;
    totalCount: number;
    results: QuizGradeItem[];
  } | null>(null);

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

  const startQuiz = useCallback(async () => {
    stopSpeech();
    setLoading(true);
    setGradeReport(null);
    setAnswersMap({});
    setCurrentIndex(0);
    setEmptyNotice(false);
    try {
      const res = await invokeWordCommand<{
        ok: boolean;
        questions: QuizQuestion[];
        learnedCount?: number;
      }>('wordMemory.generateQuiz', { mode: quizMode, count: 10 });
      const list = res?.questions ?? [];
      setQuestions(list);
      if (list.length === 0) {
        setEmptyNotice(true);
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [onError, quizMode]);

  const currentQuestion = questions[currentIndex] ?? null;
  const selectedIds = answersMap[currentIndex] ?? [];

  const toggleOption = (optionId: string) => {
    if (!currentQuestion) return;
    setAnswersMap((prev) => {
      const existing = prev[currentIndex] ?? [];
      if (currentQuestion.questionType === 'single') {
        return { ...prev, [currentIndex]: [optionId] };
      }
      if (existing.includes(optionId)) {
        return { ...prev, [currentIndex]: existing.filter((id) => id !== optionId) };
      }
      return { ...prev, [currentIndex]: [...existing, optionId] };
    });
  };

  const handleFinish = async () => {
    if (questions.length === 0 || submitting) return;
    stopSpeech();
    setSubmitting(true);
    try {
      const payloadAnswers = questions.map((q, idx) => {
        const pickedIds = answersMap[idx] ?? [];
        const pickedTexts = q.options
          .filter((o) => pickedIds.includes(o.id))
          .map((o) => (o.pos ? `${o.pos}. ${o.text}` : o.text));
        const correctTexts = q.options
          .filter((o) => q.correctIds.includes(o.id))
          .map((o) => (o.pos ? `${o.pos}. ${o.text}` : o.text));
        return {
          wordId: q.wordId,
          selectedIds: pickedIds,
          correctIds: q.correctIds,
          selectedText: pickedTexts.join('；') || '未作答',
          correctText: correctTexts.join('；') || q.correctSummary,
        };
      });

      const res = await invokeWordCommand<{
        ok: boolean;
        correctCount: number;
        totalCount: number;
        results: QuizGradeItem[];
        dashboard?: DashboardStats;
      }>('wordMemory.submitQuiz', {
        today: getLocalToday(),
        answers: payloadAnswers,
      });

      if (res?.dashboard) {
        onDashboardUpdate(res.dashboard);
      }
      setGradeReport({
        correctCount: res.correctCount,
        totalCount: res.totalCount,
        results: res.results ?? [],
      });
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  // Result Summary Screen
  if (gradeReport) {
    const accuracy = Math.round(
      (gradeReport.correctCount / Math.max(1, gradeReport.totalCount)) * 100,
    );
    return (
      <div className="wm-page-container">
        <div className="wm-panel">
          <div className="wm-score-hero">
            <div>
              <h2 className="wm-section-title">本轮测试完成</h2>
              <p className="wm-section-desc">
                答错的单词已自动记入错题本，后续学习中将随机穿插巩固。
              </p>
            </div>
            <div style={{ textAlign: 'right' }}>
              <div className="wm-score-num">
                {gradeReport.correctCount} / {gradeReport.totalCount}
              </div>
              <div className="wm-section-desc">正确率 {accuracy}%</div>
            </div>
          </div>

          <div className="wm-table-list">
            {gradeReport.results.map((item, idx) => (
              <div key={`${item.wordId}-${idx}`} className="wm-list-row">
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div className="wm-inline-word-row">
                    <strong style={{ fontSize: 15 }}>{item.word}</strong>
                    <button
                      type="button"
                      className={`wm-speak-btn wm-speak-btn-sm ${
                        speakingKey === `res-${item.wordId}` ? 'is-speaking' : ''
                      }`}
                      onClick={() => void playAudio(`res-${item.wordId}`, item.word)}
                      title="播放单词发音"
                      aria-label={`播放 ${item.word} 发音`}
                    >
                      <Volume2 size={13} />
                    </button>
                    {item.correct ? (
                      <span className="wm-status-ok">
                        <CheckCircle2 size={13} /> 正确
                      </span>
                    ) : (
                      <span className="wm-status-bad">
                        <XCircle size={13} /> 错误
                      </span>
                    )}
                  </div>
                  <div className="wm-section-desc" style={{ marginTop: 4 }}>
                    正确释义：{item.correctMeaning}
                  </div>
                  {!item.correct && (
                    <div
                      className="wm-section-desc"
                      style={{ marginTop: 2, color: 'var(--wm-danger)' }}
                    >
                      你的选择：{item.chosenMeaning}
                    </div>
                  )}
                </div>
              </div>
            ))}
          </div>

          <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 10 }}>
            <button
              type="button"
              className="wm-btn-primary"
              onClick={() => void startQuiz()}
              disabled={loading}
            >
              <RotateCcw size={14} />
              再来一轮测试
            </button>
          </div>
        </div>
      </div>
    );
  }

  // Lobby Screen (before quiz starts)
  if (!currentQuestion) {
    const noLearnedYet = learnedWords === 0 || emptyNotice;
    return (
      <div className="wm-page-container">
        <div className="wm-panel">
          <h2 className="wm-section-title">已学单词释义测试</h2>
          <p className="wm-section-desc">
            仅从已学过的单词中随机抽取最多 10 词进行单选或多选释义检验，答错的单词自动沉淀到错题本。
          </p>

          {noLearnedYet ? (
            <div className="wm-empty-state" style={{ padding: '20px 0 6px' }}>
              <div style={{ fontSize: 14.5, fontWeight: 600, color: 'var(--wb-text)' }}>
                当前暂无已学单词可供测试
              </div>
              <span className="wm-section-desc">
                请先在「学习」模式中学习一些单词后再来检验掌握情况。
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
          ) : (
            <>
              <div className="wm-quiz-pool-note">
                当前可测已学词库：<strong>{learnedWords}</strong> 词（本轮最多抽取{' '}
                <strong>{Math.min(10, learnedWords)}</strong> 题）
              </div>
              <div className="wm-quiz-mode-row">
                <div className="wm-segmented" role="radiogroup" aria-label="测试题型">
                  <button
                    type="button"
                    className={`wm-seg-btn ${quizMode === 'mixed' ? 'is-active' : ''}`}
                    onClick={() => setQuizMode('mixed')}
                  >
                    混合题型
                  </button>
                  <button
                    type="button"
                    className={`wm-seg-btn ${quizMode === 'single' ? 'is-active' : ''}`}
                    onClick={() => setQuizMode('single')}
                  >
                    仅单选
                  </button>
                  <button
                    type="button"
                    className={`wm-seg-btn ${quizMode === 'multiple' ? 'is-active' : ''}`}
                    onClick={() => setQuizMode('multiple')}
                  >
                    仅多选
                  </button>
                </div>

                <button
                  type="button"
                  className="wm-btn-primary"
                  onClick={() => void startQuiz()}
                  disabled={loading}
                >
                  <Play size={14} />
                  {loading ? '正在出题...' : `开始 ${Math.min(10, learnedWords)} 词测试`}
                </button>
              </div>
            </>
          )}
        </div>
      </div>
    );
  }

  const isLast = currentIndex === questions.length - 1;
  const isMulti = currentQuestion.questionType === 'multiple';
  const progressPct = Math.round(((currentIndex + 1) / questions.length) * 100);

  return (
    <div className="wm-study-stage">
      <div className="wm-progress-strip">
        <span>
          第 {currentIndex + 1} / {questions.length} 题 ·{' '}
          {isMulti ? '多选题（请选择所有正确释义）' : '单选题'}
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
        <div className="wm-progress-bar-fill" style={{ width: `${progressPct}%` }} />
      </div>

      <div className="wm-card">
        <div className="wm-card-top">
          <div className="wm-word-line">
            <span className="wm-word-text">{currentQuestion.word}</span>
            {currentQuestion.phonetic && (
              <span className="wm-phonetic">/{currentQuestion.phonetic}/</span>
            )}
            <button
              type="button"
              className={`wm-speak-btn ${
                speakingKey === `q-${currentQuestion.wordId}` ? 'is-speaking' : ''
              }`}
              onClick={() => void playAudio(`q-${currentQuestion.wordId}`, currentQuestion.word, currentQuestion.phonetic)}
              title="播放单词发音"
              aria-label={`播放 ${currentQuestion.word} 发音`}
            >
              <Volume2 size={14} />
            </button>
          </div>
          <span className="wm-rank-caption">
            {currentQuestion.wordlist} · #{currentQuestion.rank}
          </span>
        </div>

        <div className="wm-choice-list">
          {currentQuestion.options.map((opt) => {
            const checked = selectedIds.includes(opt.id);
            return (
              <button
                key={opt.id}
                type="button"
                className={`wm-choice-btn ${checked ? 'is-selected' : ''}`}
                onClick={() => toggleOption(opt.id)}
              >
                <span className={`wm-choice-marker ${isMulti ? '' : 'is-radio'}`}>
                  {checked ? <Check size={12} /> : null}
                </span>
                <span className="wm-choice-text">
                  {opt.pos && <span className="wm-choice-pos">{opt.pos}.</span>}
                  {opt.text}
                </span>
              </button>
            );
          })}
        </div>

        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            paddingTop: 6,
          }}
        >
          <button
            type="button"
            className="wm-btn-secondary"
            disabled={currentIndex === 0}
            onClick={() => {
              stopSpeech();
              setCurrentIndex((i) => Math.max(0, i - 1));
            }}
          >
            上一题
          </button>

          {isLast ? (
            <button
              type="button"
              className="wm-btn-primary"
              disabled={selectedIds.length === 0 || submitting}
              onClick={() => void handleFinish()}
            >
              {submitting ? '正在批改...' : '提交并查看成绩'}
            </button>
          ) : (
            <button
              type="button"
              className="wm-btn-primary"
              disabled={selectedIds.length === 0}
              onClick={() => {
                stopSpeech();
                setCurrentIndex((i) => Math.min(questions.length - 1, i + 1));
              }}
            >
              下一题
            </button>
          )}
        </div>
      </div>
    </div>
  );
};
