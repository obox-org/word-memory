import React, { useCallback, useEffect, useState } from 'react';
import { BookOpen, ClipboardCheck, Library, Sparkles, X } from 'lucide-react';
import type { DashboardStats, NavTab } from './types';
import {
  getLocalHHMM,
  getLocalToday,
  getLocalWeekdaySun0,
  invokeWordCommand,
  useOboxHost,
} from './hooks/useOboxHost';
import { StudyView } from './components/StudyView';
import { QuizView } from './components/QuizView';
import { LexiconView } from './components/LexiconView';

export const App: React.FC = () => {
  useOboxHost();

  const [tab, setTab] = useState<NavTab>('study');
  const [dashboard, setDashboard] = useState<DashboardStats | null>(null);
  const [notice, setNotice] = useState<{ type: 'ok' | 'error'; text: string } | null>(null);

  const loadDashboard = useCallback(async () => {
    try {
      const res = await invokeWordCommand<{ ok: boolean; dashboard: DashboardStats }>(
        'wordMemory.getDashboard',
        { today: getLocalToday() },
      );
      if (res?.dashboard) {
        setDashboard(res.dashboard);
      }
    } catch (err) {
      setNotice({
        type: 'error',
        text: err instanceof Error ? err.message : String(err),
      });
    }
  }, []);

  useEffect(() => {
    void loadDashboard();
    // Refresh dashboard & synced host settings whenever user returns from System Settings
    const onFocus = () => {
      void loadDashboard();
    };
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [loadDashboard]);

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

  const showError = useCallback((msg: string) => {
    setNotice({ type: 'error', text: msg });
  }, []);

  const showSuccess = useCallback((msg: string) => {
    setNotice({ type: 'ok', text: msg });
  }, []);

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
              {dashboard.pet && (
                <button
                  type="button"
                  className="wm-pet-top-btn"
                  title={`${dashboard.pet.name} · ${dashboard.pet.title}（成长值 ${dashboard.pet.exp}${dashboard.pet.level < dashboard.pet.maxLevel ? `/${dashboard.pet.nextLevelExp}` : ' 满级'}，点击唤出桌面宠物）`}
                  onClick={() => void invokeWordCommand('wordMemory.showPetWindow').catch(() => {})}
                >
                  <Sparkles size={12} />
                  <span>
                    {dashboard.pet.name} Lv.{dashboard.pet.level}
                  </span>
                </button>
              )}
            </div>
          )}
        </div>

        <nav className="wm-nav" aria-label="主导航">
          <button
            type="button"
            className={`wm-nav-btn ${tab === 'study' ? 'is-active' : ''}`}
            onClick={() => setTab('study')}
          >
            <BookOpen size={14} />
            学习
          </button>
          <button
            type="button"
            className={`wm-nav-btn ${tab === 'quiz' ? 'is-active' : ''}`}
            onClick={() => setTab('quiz')}
          >
            <ClipboardCheck size={14} />
            测试
          </button>
          <button
            type="button"
            className={`wm-nav-btn ${tab === 'lexicon' ? 'is-active' : ''}`}
            onClick={() => setTab('lexicon')}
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

        {/* Keep StudyView & QuizView mounted so switching tabs preserves state without destroying */}
        <div className={`wm-tab-pane ${tab === 'study' ? 'is-active' : ''}`}>
          <StudyView
            isActive={tab === 'study'}
            dashboard={dashboard}
            onDashboardUpdate={setDashboard}
            onError={showError}
          />
        </div>

        <div className={`wm-tab-pane ${tab === 'quiz' ? 'is-active' : ''}`}>
          <QuizView onDashboardUpdate={setDashboard} onError={showError} />
        </div>

        <div className={`wm-tab-pane ${tab === 'lexicon' ? 'is-active' : ''}`}>
          <LexiconView
            isActive={tab === 'lexicon'}
            totalWords={dashboard?.totalWords ?? 0}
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
