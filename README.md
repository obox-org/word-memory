# 单词记忆 (Word Memory for obox)

基于 **Rust (`runtime: "rust"`) + SQLite3 + FSRS-5 科学记忆曲线 + React + Vite** 开发的 obox 独立用户扩展。

## 核心特性

- **预生成 SQLite3 核心词库**：内置基于 `NGSL 1.2 + TSL 1.2`（4,059 词）预生成的 `assets/vocab_seed.db`，首次启动自动复制到扩展 `storage/word_memory.db`，升级扩展不丢失学习数据。
- **独立分表存储**：词库（`words`）、记忆曲线进度（`study_progress`）、学习流水（`review_logs`）、错题记录（`error_logs`）、每日统计（`daily_stats`）、配置（`settings`）与提醒去重（`reminder_history`）分表索引。
- **FSRS-5 记忆曲线与词频加权随机**：按 `rank` 词频加权随机抽词，支持 `隐藏` / `显示词性`（点击单行骨架单独展开释义） / `全显示` 三态聚焦小卡片。
- **随机抽查与 10 词测试**：学习途中自动插入以今日词为主（兼顾历史词）的随机抽查；测试模式每次随机出 10 词，支持单选与多选释义，错题自动记入错题本。
- **每日多时段提醒与 CSV 覆盖导入**：支持配置每日学习目标、每日新词数、多时段定时提醒、周末休息不提醒，以及严格校验全部 36 列的 CSV 上传覆盖导入。
