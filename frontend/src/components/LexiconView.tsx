import React, { useCallback, useEffect, useRef, useState } from 'react';
import { Check, RotateCcw, Search, Upload, Volume2 } from 'lucide-react';
import type {
  CsvImportResult,
  ErrorLogItem,
  SpeechAccent,
  SpeechEngineMode,
  WordSearchItem,
} from '../types';
import { invokeWordCommand } from '../hooks/useOboxHost';
import { speakText } from '../utils/speech';

interface LexiconViewProps {
  isActive: boolean;
  totalWords: number;
  accent: SpeechAccent;
  speechEngineMode: SpeechEngineMode;
  navSignal?: { seq: number; subTab?: 'errors' | 'words'; query?: string } | null;
  onSuccess: (msg: string) => void;
  onError: (msg: string) => void;
  onRefreshDashboard: () => void;
}

const SOURCE_LABELS: Record<string, string> = {
  study: '学习记录',
  spot_check: '随机抽查',
  quiz: '释义测试',
};

const STATE_LABELS: Record<string, string> = {
  new: '未学习',
  learning: '学习中',
  review: '已复习',
  relearning: '待巩固',
};

const REQUIRED_COLUMNS = [
  '词表', '排名', '单词', '音标',
  'n', 'v', 'adj', 'adv', 'prep', 'pron', 'conj', 'aux', 'art', 'num', 'interj', 'part', 'other',
  '英文简释',
  '英文·n', '英文·v', '英文·adj', '英文·adv', '英文·prep', '英文·pron', '英文·conj',
  '英文·aux', '英文·art', '英文·num', '英文·interj', '英文·part', '英文·other',
  '英文例句', '例句译文', '专业释义', '词形变化（ECDICT）', '例句来源',
];

export const LexiconView: React.FC<LexiconViewProps> = ({
  isActive,
  totalWords,
  accent,
  speechEngineMode,
  navSignal,
  onSuccess,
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

  const [importing, setImporting] = useState<boolean>(false);
  const [showColumns, setShowColumns] = useState<boolean>(false);
  const [speakingKey, setSpeakingKey] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const lastNavSeqRef = useRef<number>(0);

  useEffect(() => {
    if (!navSignal || navSignal.seq <= lastNavSeqRef.current) return;
    lastNavSeqRef.current = navSignal.seq;
    if (navSignal.query !== undefined) {
      setQuery(navSignal.query);
    }
    if (navSignal.subTab) {
      setSubTab(navSignal.subTab);
    } else if (navSignal.query) {
      setSubTab('words');
    }
  }, [navSignal]);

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

  const loadErrors = useCallback(async () => {
    setLoadingErrors(true);
    try {
      const res = await invokeWordCommand<{
        ok: boolean;
        items?: ErrorLogItem[];
        errors?: ErrorLogItem[];
      }>('wordMemory.listErrors', { includeResolved, limit: 150 });
      setErrors(res?.items ?? res?.errors ?? []);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoadingErrors(false);
    }
  }, [includeResolved, onError]);

  const loadWords = useCallback(async () => {
    setLoadingWords(true);
    try {
      const res = await invokeWordCommand<{
        ok: boolean;
        items?: WordSearchItem[];
        words?: WordSearchItem[];
      }>('wordMemory.searchWords', { query, wordlist, limit: 60 });
      setWords(res?.items ?? res?.words ?? []);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoadingWords(false);
    }
  }, [onError, query, wordlist]);

  useEffect(() => {
    if (isActive && subTab === 'errors') {
      void loadErrors();
    }
  }, [isActive, loadErrors, subTab]);

  useEffect(() => {
    if (!isActive || subTab !== 'words') return;
    const timer = window.setTimeout(() => {
      void loadWords();
    }, 160);
    return () => window.clearTimeout(timer);
  }, [isActive, loadWords, subTab]);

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

  const handleCsvUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setImporting(true);
    try {
      const csvText = await file.text();
      const res = await invokeWordCommand<{
        ok: boolean;
        summary?: CsvImportResult;
        result?: CsvImportResult;
      }>('wordMemory.importCsv', { csvText });
      const info = res?.summary ?? res?.result;
      if (info) {
        onSuccess(
          `CSV 导入完成：新增 ${info.inserted} 词，覆盖更新 ${info.updated} 词，当前词库共 ${info.totalWords} 词。`,
        );
        onRefreshDashboard();
        if (subTab === 'words') {
          void loadWords();
        }
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setImporting(false);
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
            gap: 10,
            flexWrap: 'wrap',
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
              词库检索（{totalWords}）
            </button>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <input
              ref={fileInputRef}
              type="file"
              accept=".csv,text/csv"
              style={{ display: 'none' }}
              onChange={(e) => void handleCsvUpload(e)}
            />
            <button
              type="button"
              className="wm-btn-secondary"
              disabled={importing}
              onClick={() => fileInputRef.current?.click()}
              title="上传标准 36 列 CSV 文件，相同单词将覆盖更新"
            >
              <Upload size={13} />
              {importing ? '导入中...' : '上传 CSV 词库'}
            </button>
            <button
              type="button"
              className="wm-btn-secondary"
              onClick={() => setShowColumns((v) => !v)}
            >
              {showColumns ? '收起列名要求' : 'CSV 列名要求'}
            </button>
          </div>
        </div>

        {showColumns && (
          <div
            style={{
              padding: 10,
              borderRadius: 8,
              background: 'var(--wb-surface-elevated)',
              border: '1px solid var(--wb-border)',
              fontFamily: 'var(--wm-mono)',
              fontSize: 11.5,
              lineHeight: 1.7,
              color: 'var(--wb-text-secondary)',
              wordBreak: 'break-all',
            }}
          >
            上传 CSV 须包含全部 36 个必需列（相同单词覆盖更新，保留原学习进度）：
            <br />
            {REQUIRED_COLUMNS.join(' , ')}
          </div>
        )}

        {subTab === 'errors' ? (
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10 }}>
            <span className="wm-section-desc">
              未掌握的错题会在日常学习中按概率随机穿插巩固。
            </span>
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
          </div>
        ) : (
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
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
              <option value="TOEIC 核心词汇">TOEIC 核心词汇</option>
            </select>
          </div>
        )}

        {subTab === 'errors' ? (
          loadingErrors ? (
            <div className="wm-empty-state">加载错题记录中...</div>
          ) : errors.length === 0 ? (
            <div className="wm-empty-state">
              <div>当前没有待巩固的错题记录</div>
              <span className="wm-section-desc">
                在随机抽查或已学词测试中答错的单词会自动记录在此处。
              </span>
            </div>
          ) : (
            <div className="wm-table-list">
              {errors.map((item) => (
                <div key={item.id} className="wm-list-row">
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
                          speakingKey === `err-${item.id}` ? 'is-speaking' : ''
                        }`}
                        onClick={() => void playAudio(`err-${item.id}`, item.word, item.phonetic)}
                        title="播放单词发音"
                        aria-label={`播放 ${item.word} 发音`}
                      >
                        <Volume2 size={13} />
                      </button>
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
                        错误选择：{item.chosenMeaning}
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
                        speakingKey === `word-${item.id}` ? 'is-speaking' : ''
                      }`}
                      onClick={() => void playAudio(`word-${item.id}`, item.word, item.phonetic)}
                      title="播放单词发音"
                      aria-label={`播放 ${item.word} 发音`}
                    >
                      <Volume2 size={13} />
                    </button>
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
                    <div className="wm-example-en-row" style={{ marginTop: 4 }}>
                      <div className="wm-section-desc">
                        {item.exampleEn}
                        {item.exampleZh ? ` — ${item.exampleZh}` : ''}
                      </div>
                      <button
                        type="button"
                        className={`wm-speak-btn wm-speak-btn-sm ${
                          speakingKey === `lex-ex-${item.id}` ? 'is-speaking' : ''
                        }`}
                        onClick={() => void playAudio(`lex-ex-${item.id}`, item.exampleEn)}
                        title="播放例句发音"
                        aria-label="播放例句发音"
                      >
                        <Volume2 size={12} />
                      </button>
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
