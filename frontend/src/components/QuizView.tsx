import React, { useCallback, useState } from 'react';
import { Check, CheckCircle2, Play, RotateCcw, Sparkles, XCircle } from 'lucide-react';
import type { DashboardStats, PetRewardResult, QuizGradeItem, QuizMode, QuizQuestion } from '../types';
import { getLocalToday, invokeWordCommand } from '../hooks/useOboxHost';

interface QuizViewProps {
  onDashboardUpdate: (stats: DashboardStats) => void;
  onError: (msg: string) => void;
}

export const QuizView: React.FC<QuizViewProps> = ({ onDashboardUpdate, onError }) => {
  const [quizMode, setQuizMode] = useState<QuizMode>('mixed');
  const [questions, setQuestions] = useState<QuizQuestion[]>([]);
  const [currentIndex, setCurrentIndex] = useState<number>(0);
  const [answersMap, setAnswersMap] = useState<Record<number, string[]>>({});
  const [loading, setLoading] = useState<boolean>(false);
  const [submitting, setSubmitting] = useState<boolean>(false);
  const [gradeReport, setGradeReport] = useState<{
    correctCount: number;
    totalCount: number;
    results: QuizGradeItem[];
    petReward?: PetRewardResult;
  } | null>(null);

  const startQuiz = useCallback(async () => {
    setLoading(true);
    setGradeReport(null);
    setAnswersMap({});
    setCurrentIndex(0);
    try {
      const res = await invokeWordCommand<{ ok: boolean; questions: QuizQuestion[] }>(
        'wordMemory.generateQuiz',
        { mode: quizMode, count: 10 },
      );
      setQuestions(res?.questions ?? []);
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
        petReward?: PetRewardResult;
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
        petReward: res.petReward,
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

          {gradeReport.petReward && (
            <div className="wm-pet-reward-line">
              <Sparkles size={14} />
              <span>
                {gradeReport.petReward.leveledUp
                  ? `小咲升到 Lv.${gradeReport.petReward.newLevel}（${gradeReport.petReward.state.title}）！解锁新动作与对话`
                  : `小咲获得 +${gradeReport.petReward.expDelta} 成长值（当前 Lv.${gradeReport.petReward.newLevel} · ${gradeReport.petReward.state.exp}/${gradeReport.petReward.state.nextLevelExp}）`}
              </span>
            </div>
          )}

          <div className="wm-table-list">
            {gradeReport.results.map((item, idx) => (
              <div key={`${item.wordId}-${idx}`} className="wm-list-row">
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                    <strong style={{ fontSize: 15 }}>{item.word}</strong>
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
              再来 10 题
            </button>
          </div>
        </div>
      </div>
    );
  }

  // Lobby Screen (before quiz starts)
  if (!currentQuestion) {
    return (
      <div className="wm-page-container">
        <div className="wm-panel">
          <h2 className="wm-section-title">随机 10 词释义测试</h2>
          <p className="wm-section-desc">
            每次随机抽取 10 个单词（优先已学与高频词），支持单选与多选释义检验，错题自动沉淀到错题本。
          </p>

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
              {loading ? '正在出题...' : '开始 10 词测试'}
            </button>
          </div>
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
          第 {currentIndex + 1} / {questions.length} 题
        </span>
        <span className="wm-quiz-type-tag">
          {isMulti ? '多选题（请选择所有正确释义）' : '单选题'}
        </span>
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
            onClick={() => setCurrentIndex((i) => Math.max(0, i - 1))}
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
              onClick={() => setCurrentIndex((i) => Math.min(questions.length - 1, i + 1))}
            >
              下一题
            </button>
          )}
        </div>
      </div>
    </div>
  );
};
