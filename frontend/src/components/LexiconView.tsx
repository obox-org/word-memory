import React, { useCallback, useEffect, useState } from 'react';
import { Check, RotateCcw, Search } from 'lucide-react';
import type { ErrorLogItem, WordSearchItem } from '../types';
import { invokeWordCommand } from '../hooks/useOboxHost';

interface LexiconViewProps {
  onError: (msg: string) => void;
  onRefreshDashboard: () => void;
}

const SOURCE_LABELS: Record<string, string> = {
  study: '学习遗忘',
  spot_check: '随机抽查',
  quiz: '释义测试',
};

const STATE_LABELS: Record<string, string> = {
  new: '未学习',
  learning: '学习中',
  review: '已复习',
  relearning: '重学中',
};

export const LexiconView: React.FC<LexiconViewProps> = ({
  onError,
  onRefreshDashboard,
}) => {
  const [subTab, setSubTab] = useState<'errors' | 'words'>('errors');
  const [includeResolved, setIncludeResolved] = useState<boolean>(false);
  const [errors, setErrors] = useState<ErrorLogItem[]>([]);
  const [loadingErrors, setLoadingErrors] = useState<boolean>(false);

  const [query, setQuery] = useState<string>('');
  const [wordlist, setWordlist] = useState<string>('all');
  const [words, setWords] = useState<WordSearchItem[]>([]);
  const [loadingWords, setLoadingWords] = useState<boolean>(false);

  const loadErrors = useCallback(async () => {
    setLoadingErrors(true);
    try {
      const res = await invokeWordCommand<{ ok: boolean; errors: ErrorLogItem[] }>(
        'wordMemory.listErrors',
        { includeResolved, limit: 150 },
      );
      setErrors(res?.errors ?? []);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoadingErrors(false);
    }
  }, [includeResolved, onError]);

  const loadWords = useCallback(async () => {
    setLoadingWords(true);
    try {
      const res = await invokeWordCommand<{ ok: boolean; words: WordSearchItem[] }>(
        'wordMemory.searchWords',
        { query, wordlist, limit: 60 },
      );
      setWords(res?.words ?? []);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoadingWords(false);
    }
  }, [onError, query, wordlist]);

  useEffect(() => {
    if (subTab === 'errors') {
      void loadErrors();
    }
  }, [loadErrors, subTab]);

  useEffect(() => {
    if (subTab !== 'words') return;
    const timer = window.setTimeout(() => {
      void loadWords();
    }, 160);
    return () => window.clearTimeout(timer);
  }, [loadWords, subTab]);

  const handleToggleResolve = async (item: ErrorLogItem) => {
    try {
      await invokeWordCommand('wordMemory.resolveError', {
        id: item.id,
        resolved: !item.resolved,
      });
      await loadErrors();
      onRefreshDashboard();
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="wm-page-container">
      <div className="wm-panel">
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 12,
          }}
        >
          <div className="wm-segmented" style={{ gridTemplateColumns: 'repeat(2, auto)' }}>
            <button
              type="button"
              className={`wm-seg-btn ${subTab === 'errors' ? 'is-active' : ''}`}
              onClick={() => setSubTab('errors')}
            >
              错题记录
            </button>
            <button
              type="button"
              className={`wm-seg-btn ${subTab === 'words' ? 'is-active' : ''}`}
              onClick={() => setSubTab('words')}
            >
              SQLite 词库检索
            </button>
          </div>

          {subTab === 'errors' ? (
            <label
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                fontSize: 12.5,
                color: 'var(--wb-text-secondary)',
                cursor: 'pointer',
              }}
            >
              <input
                type="checkbox"
                checked={includeResolved}
                onChange={(e) => setIncludeResolved(e.target.checked)}
              />
              显示已掌握错题
            </label>
          ) : (
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flex: '1 1 320px', maxWidth: 440 }}>
              <div style={{ position: 'relative', flex: 1 }}>
                <Search
                  size={14}
                  style={{
                    position: 'absolute',
                    left: 10,
                    top: '50%',
                    transform: 'translateY(-50%)',
                    color: 'var(--wb-text-muted)',
                  }}
                />
                <input
                  type="text"
                  className="wm-input"
                  style={{ width: '100%', paddingLeft: 30 }}
                  placeholder="搜索英文单词或中文释义..."
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                />
              </div>
              <select
                className="wm-select"
                value={wordlist}
                onChange={(e) => setWordlist(e.target.value)}
              >
                <option value="all">全部词表</option>
                <option value="NGSL 1.2">NGSL 1.2</option>
                <option value="TSL 1.2">TSL 1.2</option>
              </select>
            </div>
          )}
        </div>

        {subTab === 'errors' ? (
          loadingErrors ? (
            <div className="wm-empty-state">加载错题记录中...</div>
          ) : errors.length === 0 ? (
            <div className="wm-empty-state">
              <div>当前没有待巩固的错题记录</div>
              <span className="wm-section-desc">
                在学习标记“忘记”、随机抽查答错或测试答错后，单词会自动记录在此处。
              </span>
            </div>
          ) : (
            <div className="wm-table-list">
              {errors.map((item) => (
                <div key={item.id} className="wm-list-row">
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <div style={{ display: 'flex', alignItems: 'baseline', gap: 8, flexWrap: 'wrap' }}>
                      <strong style={{ fontSize: 15 }}>{item.word}</strong>
                      {item.phonetic && (
                        <span className="wm-phonetic" style={{ fontSize: 12 }}>
                          /{item.phonetic}/
                        </span>
                      )}
                      <span className="wm-rank-caption">
                        {SOURCE_LABELS[item.sourceMode] ?? item.sourceMode} · {item.errorDate}
                      </span>
                    </div>
                    <div className="wm-section-desc" style={{ marginTop: 4 }}>
                      正确释义：{item.correctMeaning}
                    </div>
                    {item.chosenMeaning && (
                      <div
                        className="wm-section-desc"
                        style={{ marginTop: 2, color: 'var(--wm-danger)' }}
                      >
                        记录错误：{item.chosenMeaning}
                      </div>
                    )}
                  </div>
                  <button
                    type="button"
                    className="wm-btn-secondary"
                    onClick={() => void handleToggleResolve(item)}
                  >
                    {item.resolved ? <RotateCcw size={13} /> : <Check size={13} />}
                    {item.resolved ? '恢复待练' : '标为已掌握'}
                  </button>
                </div>
              ))}
            </div>
          )
        ) : loadingWords ? (
          <div className="wm-empty-state">检索词库中...</div>
        ) : words.length === 0 ? (
          <div className="wm-empty-state">未匹配到符合条件的单词</div>
        ) : (
          <div className="wm-table-list">
            {words.map((item) => (
              <div key={item.id} className="wm-list-row">
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ display: 'flex', alignItems: 'baseline', gap: 8, flexWrap: 'wrap' }}>
                    <strong style={{ fontSize: 15 }}>{item.word}</strong>
                    {item.phonetic && (
                      <span className="wm-phonetic" style={{ fontSize: 12 }}>
                        /{item.phonetic}/
                      </span>
                    )}
                    <span className="wm-rank-caption">
                      {item.wordlist} · #{item.rank} · {STATE_LABELS[item.state] ?? item.state}
                    </span>
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 2, marginTop: 5 }}>
                    {item.definitions.map((d, idx) => (
                      <div key={`${d.pos}-${idx}`} style={{ fontSize: 13, lineHeight: 1.45 }}>
                        <span className="wm-pos-label" style={{ marginRight: 6 }}>
                          {d.pos}.
                        </span>
                        <span>{d.zh}</span>
                      </div>
                    ))}
                  </div>
                  {item.exampleEn && (
                    <div className="wm-section-desc" style={{ marginTop: 4 }}>
                      {item.exampleEn}
                      {item.exampleZh ? ` — ${item.exampleZh}` : ''}
                    </div>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
