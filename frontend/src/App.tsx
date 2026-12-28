import React, { useCallback, useEffect, useRef, useState } from 'react';
import { BarChart3, BookOpen, ClipboardCheck, Library, Repeat, X } from 'lucide-react';
import type { DashboardStats, NavTab, NavigationIntent, SpeechAccent, SpeechEngineInfo } from './types';
import {
  getLocalHHMM,
  getLocalToday,
  getLocalWeekdaySun0,
  invokeWordCommand,
  useOboxHost,
} from './hooks/useOboxHost';
import { getSavedAccent, setSavedAccent, stopSpeech } from './utils/speech';
import { StudyView } from './components/StudyView';
import { ReviewView } from './components/ReviewView';
import { QuizView } from './components/QuizView';
import { ProgressView } from './components/ProgressView';
import { LexiconView } from './components/LexiconView';

export const App: React.FC = () => {
  useOboxHost();
  const [tab, setTab] = useState<NavTab>('study');
  const [dashboard, setDashboard] = useState<DashboardStats | null>(null);
  const [speechEngineInfo, setSpeechEngineInfo] = useState<SpeechEngineInfo | null>(null);
  const [accent, setAccent] = useState<SpeechAccent>(() => getSavedAccent());
  const [progressRefreshSignal, setProgressRefreshSignal] = useState<number>(0);
  const [notice, setNotice] = useState<{ type: 'ok' | 'error'; text: string } | null>(null);
  const [lexiconNavSignal, setLexiconNavSignal] = useState<{
    seq: number;
    subTab?: 'errors' | 'words';
    query?: string;
  } | null>(null);
  const lastNavSeqRef = useRef<number>(0);

  const handleAccentChange = useCallback((next: SpeechAccent) => {
    setAccent(next);
    setSavedAccent(next);
  }, []);

  const handleDashboardUpdate = useCallback((stats: DashboardStats) => {
    setDashboard(stats);
    setProgressRefreshSignal((n) => n + 1);
  }, []);

  const loadDashboard = useCallback(async () => {
    try {
      const [res, engRes] = await Promise.all([
        invokeWordCommand<{ ok: boolean; dashboard: DashboardStats }>(
          'wordMemory.getDashboard',
          { today: getLocalToday() },
        ),
        invokeWordCommand<{ ok: boolean; info?: SpeechEngineInfo }>(
          'wordMemory.getSpeechEngineInfo',
        ).catch(() => ({ ok: false, info: undefined })),
      ]);
      if (res?.dashboard) {
        setDashboard(res.dashboard);
      }
      if (engRes?.info) {
        setSpeechEngineInfo(engRes.info);
      }
    } catch (err) {
      setNotice({
        type: 'error',
        text: err instanceof Error ? err.message : String(err),
      });
    }
  }, []);

  const syncNavigationIntent = useCallback(async () => {
    try {
      const res = await invokeWordCommand<{ ok: boolean; intent?: NavigationIntent | null }>(
        'wordMemory.getNavigationIntent',
        { lastSeq: lastNavSeqRef.current },
      );
      const intent = res?.intent;
      if (!intent || intent.seq <= lastNavSeqRef.current) return;
      lastNavSeqRef.current = intent.seq;
      const validTabs: NavTab[] = ['study', 'review', 'quiz', 'progress', 'lexicon'];
      const nextTab: NavTab = validTabs.includes(intent.tab) ? intent.tab : 'study';
      stopSpeech();
      setTab(nextTab);
      if (nextTab === 'lexicon') {
        setLexiconNavSignal({
          seq: intent.seq,
          subTab: intent.subTab === 'errors' ? 'errors' : 'words',
          query: typeof intent.query === 'string' ? intent.query : undefined,
        });
      }
    } catch {
      // Ignore if extension host is not ready yet
    }
  }, []);

  useEffect(() => {
    void loadDashboard();
    void syncNavigationIntent();
    // Refresh dashboard & check deep-link navigation intent on focus / visibility / host activation
    const onFocus = () => {
      void loadDashboard();
      void syncNavigationIntent();
    };
    const onVisibility = () => {
      if (!document.hidden) {
        void syncNavigationIntent();
      }
    };
    const onHostMessage = (event: MessageEvent) => {
      const data = event.data as { type?: string } | null;
      if (data && data.type === 'obox:app-activated') {
        void loadDashboard();
        void syncNavigationIntent();
      }
    };
    window.addEventListener('focus', onFocus);
    document.addEventListener('visibilitychange', onVisibility);
    window.addEventListener('message', onHostMessage);
    return () => {
      window.removeEventListener('focus', onFocus);
      document.removeEventListener('visibilitychange', onVisibility);
      window.removeEventListener('message', onHostMessage);
    };
  }, [loadDashboard, syncNavigationIntent]);

  // Poll configured reminders every 30s (respects weekendRest & per-day dedup in SQLite)
  useEffect(() => {
    const checkReminders = () => {
      void invokeWordCommand('wordMemory.checkDueReminders', {
        today: getLocalToday(),
        nowTime: getLocalHHMM(),
        weekday: getLocalWeekdaySun0(),
      }).catch(() => {});
    };
    checkReminders();
    const timer = window.setInterval(checkReminders, 30_000);
    return () => window.clearInterval(timer);
  }, []);

  const handleSelectTab = useCallback((nextTab: NavTab) => {
    stopSpeech();
    setTab(nextTab);
  }, []);

  const showError = useCallback((msg: string) => {
    setNotice({ type: 'error', text: msg });
  }, []);

  const showSuccess = useCallback((msg: string) => {
    setNotice({ type: 'ok', text: msg });
  }, []);

  const learnedWords = dashboard?.learnedWords ?? 0;
  const speechEngineMode = dashboard?.settings.speechEngine ?? 'auto';

  return (
    <div className="wm-shell">
      <header className="wm-topbar">
        <div className="wm-brand">
          <span className="wm-brand-icon" aria-hidden="true">
            <BookOpen size={16} />
          </span>
          <span className="wm-brand-title">单词记忆</span>
          {dashboard && (
            <div className="wm-topbar-metrics">
              <span>
                今日 <strong>{dashboard.todayTotalDone}/{dashboard.settings.dailyGoal}</strong>
              </span>
              <span>
                已学 <strong>{dashboard.learnedWords}</strong>/{dashboard.totalWords}
              </span>
              <span>
                待复习 <strong>{dashboard.dueReviews}</strong>
              </span>
              {speechEngineInfo && (
                <span title={speechEngineInfo.statusText}>
                  语音{' '}
                  <strong>
                    {speechEngineInfo.effectiveEngine === 'os_tts' ? '系统离线' : '本地音标'}
                  </strong>
                </span>
              )}
            </div>
          )}
        </div>

        <nav className="wm-nav" aria-label="主导航">
          <button
            type="button"
            className={`wm-nav-btn ${tab === 'study' ? 'is-active' : ''}`}
            onClick={() => handleSelectTab('study')}
          >
            <BookOpen size={14} />
            学习
          </button>
          <button
            type="button"
            className={`wm-nav-btn ${tab === 'review' ? 'is-active' : ''}`}
            onClick={() => handleSelectTab('review')}
          >
            <Repeat size={14} />
            复习
          </button>
          <button
            type="button"
            className={`wm-nav-btn ${tab === 'quiz' ? 'is-active' : ''}`}
            onClick={() => handleSelectTab('quiz')}
          >
            <ClipboardCheck size={14} />
            测试
          </button>
          <button
            type="button"
            className={`wm-nav-btn ${tab === 'progress' ? 'is-active' : ''}`}
            onClick={() => handleSelectTab('progress')}
          >
            <BarChart3 size={14} />
            进度
          </button>
          <button
            type="button"
            className={`wm-nav-btn ${tab === 'lexicon' ? 'is-active' : ''}`}
            onClick={() => handleSelectTab('lexicon')}
          >
            <Library size={14} />
            错题与词库
            {dashboard && dashboard.unresolvedErrors > 0 && (
              <span className="wm-nav-count">{dashboard.unresolvedErrors}</span>
            )}
          </button>
        </nav>
      </header>

      <main className="wm-main">
        {notice && (
          <div
            className={`wm-banner ${notice.type === 'error' ? 'is-error' : 'is-ok'}`}
            role="status"
          >
            <span>{notice.text}</span>
            <button
              type="button"
              className="wm-time-del"
              aria-label="关闭提示"
              onClick={() => setNotice(null)}
            >
              <X size={14} />
            </button>
          </div>
        )}

        {/* Keep all primary views mounted so switching tabs preserves state without destroying */}
        <div className={`wm-tab-pane ${tab === 'study' ? 'is-active' : ''}`}>
          <StudyView
            isActive={tab === 'study'}
            dashboard={dashboard}
            accent={accent}
            onAccentChange={handleAccentChange}
            onDashboardUpdate={handleDashboardUpdate}
            onError={showError}
          />
        </div>

        <div className={`wm-tab-pane ${tab === 'review' ? 'is-active' : ''}`}>
          <ReviewView
            isActive={tab === 'review'}
            learnedWords={learnedWords}
            accent={accent}
            speechEngineMode={speechEngineMode}
            onAccentChange={handleAccentChange}
            onDashboardUpdate={handleDashboardUpdate}
            onError={showError}
            onNavigateTab={handleSelectTab}
          />
        </div>

        <div className={`wm-tab-pane ${tab === 'quiz' ? 'is-active' : ''}`}>
          <QuizView
            learnedWords={learnedWords}
            accent={accent}
            speechEngineMode={speechEngineMode}
            onAccentChange={handleAccentChange}
            onDashboardUpdate={handleDashboardUpdate}
            onError={showError}
            onNavigateTab={handleSelectTab}
          />
        </div>

        <div className={`wm-tab-pane ${tab === 'progress' ? 'is-active' : ''}`}>
          <ProgressView
            isActive={tab === 'progress'}
            accent={accent}
            speechEngineMode={speechEngineMode}
            refreshSignal={progressRefreshSignal}
            onError={showError}
          />
        </div>

        <div className={`wm-tab-pane ${tab === 'lexicon' ? 'is-active' : ''}`}>
          <LexiconView
            isActive={tab === 'lexicon'}
            totalWords={dashboard?.totalWords ?? 0}
            accent={accent}
            speechEngineMode={speechEngineMode}
            navSignal={lexiconNavSignal}
            onSuccess={showSuccess}
            onError={showError}
            onRefreshDashboard={() => void loadDashboard()}
          />
        </div>
      </main>
    </div>
  );
};

export default App;
