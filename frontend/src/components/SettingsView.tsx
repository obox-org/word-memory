import React, { useEffect, useRef, useState } from 'react';
import { Bell, Plus, Save, Upload, X } from 'lucide-react';
import type { CsvImportResult, SettingsData } from '../types';
import { invokeWordCommand } from '../hooks/useOboxHost';

interface SettingsViewProps {
  settings: SettingsData | null;
  totalWords: number;
  onSettingsSaved: (next: SettingsData) => void;
  onCsvImported: (result: CsvImportResult) => void;
  onSuccess: (msg: string) => void;
  onError: (msg: string) => void;
}

const REQUIRED_COLUMNS = [
  '词表', '排名', '单词', '音标',
  'n', 'v', 'adj', 'adv', 'prep', 'pron', 'conj', 'aux', 'art', 'num', 'interj', 'part', 'other',
  '英文简释',
  '英文·n', '英文·v', '英文·adj', '英文·adv', '英文·prep', '英文·pron', '英文·conj',
  '英文·aux', '英文·art', '英文·num', '英文·interj', '英文·part', '英文·other',
  '英文例句', '例句译文', '专业释义', '词形变化（ECDICT）', '例句来源',
];

export const SettingsView: React.FC<SettingsViewProps> = ({
  settings,
  totalWords,
  onSettingsSaved,
  onCsvImported,
  onSuccess,
  onError,
}) => {
  const [dailyGoal, setDailyGoal] = useState<number>(settings?.dailyGoal ?? 30);
  const [dailyNewWords, setDailyNewWords] = useState<number>(settings?.dailyNewWords ?? 20);
  const [wordlistFilter, setWordlistFilter] = useState<string>(settings?.wordlistFilter ?? 'all');
  const [reminderTimes, setReminderTimes] = useState<string[]>(
    settings?.reminderTimes ?? ['09:00', '21:00'],
  );
  const [weekendRest, setWeekendRest] = useState<boolean>(settings?.weekendRest ?? true);
  const [newTimeInput, setNewTimeInput] = useState<string>('12:30');
  const [saving, setSaving] = useState<boolean>(false);
  const [testingNotify, setTestingNotify] = useState<boolean>(false);
  const [importing, setImporting] = useState<boolean>(false);
  const [showColumns, setShowColumns] = useState<boolean>(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!settings) return;
    setDailyGoal(settings.dailyGoal);
    setDailyNewWords(settings.dailyNewWords);
    setWordlistFilter(settings.wordlistFilter);
    setReminderTimes(settings.reminderTimes);
    setWeekendRest(settings.weekendRest);
  }, [settings]);

  const handleAddTime = () => {
    const t = newTimeInput.trim();
    if (!/^\d{2}:\d{2}$/.test(t)) return;
    if (reminderTimes.includes(t)) return;
    setReminderTimes((prev) => [...prev, t].sort());
  };

  const handleRemoveTime = (target: string) => {
    setReminderTimes((prev) => prev.filter((item) => item !== target));
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      const res = await invokeWordCommand<{ ok: boolean; settings: SettingsData }>(
        'wordMemory.updateSettings',
        {
          dailyGoal: Math.max(5, Math.min(500, Number(dailyGoal) || 30)),
          dailyNewWords: Math.max(1, Math.min(300, Number(dailyNewWords) || 20)),
          wordlistFilter,
          reminderTimes,
          weekendRest,
        },
      );
      if (res?.settings) {
        onSettingsSaved(res.settings);
        onSuccess('学习目标与提醒配置已保存。');
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleTestReminder = async () => {
    setTestingNotify(true);
    try {
      await invokeWordCommand('wordMemory.triggerTestReminder', {});
      onSuccess('已发送测试提醒通知。');
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setTestingNotify(false);
    }
  };

  const handleFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;

    setImporting(true);
    try {
      const csvText = await file.text();
      const res = await invokeWordCommand<{ ok: boolean; result: CsvImportResult }>(
        'wordMemory.importCsv',
        { csvText },
      );
      if (res?.result) {
        onCsvImported(res.result);
        onSuccess(
          `CSV 导入完成：新增 ${res.result.inserted} 词，覆盖更新 ${res.result.updated} 词，当前词库共 ${res.result.totalWords} 词。`,
        );
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setImporting(false);
    }
  };

  return (
    <div className="wm-page-container">
      {/* Daily Targets */}
      <section className="wm-panel">
        <h2 className="wm-section-title">每日学习计划</h2>
        <div className="wm-field-grid">
          <div className="wm-field">
            <label htmlFor="wm-daily-goal">每日目标总词数（新词 + 复习）</label>
            <input
              id="wm-daily-goal"
              type="number"
              min={5}
              max={500}
              className="wm-input"
              value={dailyGoal}
              onChange={(e) => setDailyGoal(Number(e.target.value))}
            />
          </div>
          <div className="wm-field">
            <label htmlFor="wm-daily-new">每日学习新词数</label>
            <input
              id="wm-daily-new"
              type="number"
              min={1}
              max={300}
              className="wm-input"
              value={dailyNewWords}
              onChange={(e) => setDailyNewWords(Number(e.target.value))}
            />
          </div>
          <div className="wm-field">
            <label htmlFor="wm-wordlist">优先学习词表</label>
            <select
              id="wm-wordlist"
              className="wm-select"
              value={wordlistFilter}
              onChange={(e) => setWordlistFilter(e.target.value)}
            >
              <option value="all">全部词库（NGSL 1.2 + TSL 1.2）</option>
              <option value="NGSL 1.2">仅 NGSL 1.2 通用核心词</option>
              <option value="TSL 1.2">仅 TSL 1.2 托业商务词</option>
            </select>
          </div>
        </div>
      </section>

      {/* Reminders */}
      <section className="wm-panel">
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
          <div>
            <h2 className="wm-section-title">
              <Bell size={15} />
              每日学习提醒
            </h2>
            <p className="wm-section-desc">
              支持配置多个提醒时段，到点自动弹出桌面提醒。
            </p>
          </div>
          <button
            type="button"
            className="wm-btn-secondary"
            disabled={testingNotify}
            onClick={() => void handleTestReminder()}
          >
            {testingNotify ? '发送中...' : '测试提醒'}
          </button>
        </div>

        <div className="wm-time-list">
          {reminderTimes.length === 0 ? (
            <span className="wm-section-desc">尚未设置提醒时间</span>
          ) : (
            reminderTimes.map((t) => (
              <span key={t} className="wm-time-chip">
                {t}
                <button
                  type="button"
                  className="wm-time-del"
                  aria-label={`删除 ${t}`}
                  onClick={() => handleRemoveTime(t)}
                >
                  <X size={13} />
                </button>
              </span>
            ))
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <input
            type="time"
            className="wm-input"
            style={{ width: 132 }}
            value={newTimeInput}
            onChange={(e) => setNewTimeInput(e.target.value)}
          />
          <button type="button" className="wm-btn-secondary" onClick={handleAddTime}>
            <Plus size={14} />
            添加提醒时间
          </button>
        </div>

        <div className="wm-switch-row">
          <div>
            <div style={{ fontSize: 13, fontWeight: 500 }}>周末休息不提醒</div>
            <div className="wm-section-desc">开启后，周六与周日将自动跳过定时提醒。</div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={weekendRest}
            className={`wm-switch ${weekendRest ? 'is-on' : ''}`}
            onClick={() => setWeekendRest((v) => !v)}
          >
            <span className="wm-switch-knob" />
          </button>
        </div>

        <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
          <button
            type="button"
            className="wm-btn-primary"
            disabled={saving}
            onClick={() => void handleSave()}
          >
            <Save size={14} />
            {saving ? '保存中...' : '保存设置'}
          </button>
        </div>
      </section>

      {/* CSV Upload */}
      <section className="wm-panel">
        <div>
          <h2 className="wm-section-title">
            <Upload size={15} />
            上传 CSV 词库（当前共 {totalWords} 词）
          </h2>
          <p className="wm-section-desc">
            严格校验全部 36 个标准列名；上传后自动写入 SQLite3 数据库，相同单词将覆盖更新释义与例句，并保留原有记忆曲线进度。
          </p>
        </div>

        <input
          ref={fileInputRef}
          type="file"
          accept=".csv,text/csv"
          style={{ display: 'none' }}
          onChange={(e) => void handleFileChange(e)}
        />

        <button
          type="button"
          className="wm-upload-box"
          disabled={importing}
          onClick={() => fileInputRef.current?.click()}
        >
          <Upload size={20} color="var(--wb-accent)" />
          <div style={{ fontSize: 13.5, fontWeight: 600 }}>
            {importing ? '正在校验并导入 SQLite3 数据库...' : '点击选择 CSV 文件上传并覆盖导入'}
          </div>
          <div className="wm-section-desc">UTF-8 / UTF-8 BOM 编码 · 须包含完整 36 列标准表头</div>
        </button>

        <div>
          <button
            type="button"
            className="wm-btn-secondary"
            onClick={() => setShowColumns((v) => !v)}
          >
            {showColumns ? '收起必需列名列表' : '查看全部 36 个必需列名'}
          </button>
          {showColumns && (
            <div
              style={{
                marginTop: 10,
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
              {REQUIRED_COLUMNS.join(' , ')}
            </div>
          )}
        </div>
      </section>
    </div>
  );
};
