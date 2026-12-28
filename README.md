# 单词记忆 (Word Memory for obox)

基于 **Rust (`runtime: "rust"`) + SQLite3 + FSRS-5 科学记忆曲线 + React + Vite** 开发的 obox 独立用户扩展。

## 核心特性

- **三大内置词库与原始 CSV**：内置 `NGSL 1.2`（2,809 词）、`TSL 1.2`（1,250 词）与 `TOEIC 核心词汇`（1,465 词，源自 TOEIC 990 分核心词汇，重合词自动继承前两表的音标、释义与例句），三张词表原始 CSV 均存放在 `assets/` 目录（`NGSL_1.2.csv`、`TSL_1.2.csv`、`TOEIC_990.csv`），并预生成去重后的 `assets/vocab_seed.db`（共 4,900 个不重复核心词）。
- **跨词表去重学习**：不同词表间的重合词共享同一份学习进度，已学过的重复词切换词表后**不会作为新词重复学习，只会被复习与测试**。
- **FSRS-5 记忆曲线与三态卡片**：按词表词频加权随机抽词，支持 `隐藏` / `显示词性` / `全显示` 三态小卡片、随机复习、随机抽查、已学词单多选测试与每日/周/月进度统计。
- **纯离线本地发音（2+1 引擎）**：自动检测系统离线语音（Windows SAPI / Linux espeak-ng 等）并支持本地 IPA 音标共振峰合成兜底。
- **每日多时段提醒与 CSV 覆盖导入**：在系统设置中可视化选择提醒时间，支持严格校验全部 36 列的 CSV 上传覆盖导入。

## `obox://` 协议快捷跳转

支持通过系统 `obox://` 协议直接打开「单词记忆」微前端并跳转到对应界面：

- `obox://word-memory.chenzhi/study` — 跳转到**学习**界面
- `obox://word-memory.chenzhi/review` — 跳转到**复习**界面
- `obox://word-memory.chenzhi/quiz` — 跳转到**测试**界面
- `obox://word-memory.chenzhi/progress` — 跳转到**进度**界面
- `obox://word-memory.chenzhi/lexicon` — 跳转到**词库检索**界面（支持 `?q=关键词`）
- `obox://word-memory.chenzhi/errors` — 跳转到**错题本**界面
- `obox://word-memory.chenzhi/open?tab=study` — 跳转到指定界面
