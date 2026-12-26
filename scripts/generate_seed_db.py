#!/usr/bin/env python3
"""
Pre-generate the SQLite3 vocabulary database (assets/vocab_seed.db)
from scripts/NGSL_TSL_1.2.csv for the obox Word Memory extension.
"""

from __future__ import annotations

import csv
import sqlite3
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CSV = ROOT / "scripts" / "NGSL_TSL_1.2.csv"
DEFAULT_DB = ROOT / "assets" / "vocab_seed.db"

REQUIRED_HEADERS = [
    "词表",
    "排名",
    "单词",
    "音标",
    "n",
    "v",
    "adj",
    "adv",
    "prep",
    "pron",
    "conj",
    "aux",
    "art",
    "num",
    "interj",
    "part",
    "other",
    "英文简释",
    "英文·n",
    "英文·v",
    "英文·adj",
    "英文·adv",
    "英文·prep",
    "英文·pron",
    "英文·conj",
    "英文·aux",
    "英文·art",
    "英文·num",
    "英文·interj",
    "英文·part",
    "英文·other",
    "英文例句",
    "例句译文",
    "专业释义",
    "词形变化（ECDICT）",
    "例句来源",
]

SCHEMA_SQL = """
PRAGMA journal_mode = DELETE;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS words (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    wordlist TEXT NOT NULL DEFAULT '',
    rank INTEGER NOT NULL DEFAULT 9999,
    word TEXT NOT NULL UNIQUE COLLATE NOCASE,
    phonetic TEXT NOT NULL DEFAULT '',
    pos_n TEXT NOT NULL DEFAULT '',
    pos_v TEXT NOT NULL DEFAULT '',
    pos_adj TEXT NOT NULL DEFAULT '',
    pos_adv TEXT NOT NULL DEFAULT '',
    pos_prep TEXT NOT NULL DEFAULT '',
    pos_pron TEXT NOT NULL DEFAULT '',
    pos_conj TEXT NOT NULL DEFAULT '',
    pos_aux TEXT NOT NULL DEFAULT '',
    pos_art TEXT NOT NULL DEFAULT '',
    pos_num TEXT NOT NULL DEFAULT '',
    pos_interj TEXT NOT NULL DEFAULT '',
    pos_part TEXT NOT NULL DEFAULT '',
    pos_other TEXT NOT NULL DEFAULT '',
    en_brief TEXT NOT NULL DEFAULT '',
    en_n TEXT NOT NULL DEFAULT '',
    en_v TEXT NOT NULL DEFAULT '',
    en_adj TEXT NOT NULL DEFAULT '',
    en_adv TEXT NOT NULL DEFAULT '',
    en_prep TEXT NOT NULL DEFAULT '',
    en_pron TEXT NOT NULL DEFAULT '',
    en_conj TEXT NOT NULL DEFAULT '',
    en_aux TEXT NOT NULL DEFAULT '',
    en_art TEXT NOT NULL DEFAULT '',
    en_num TEXT NOT NULL DEFAULT '',
    en_interj TEXT NOT NULL DEFAULT '',
    en_part TEXT NOT NULL DEFAULT '',
    en_other TEXT NOT NULL DEFAULT '',
    example_en TEXT NOT NULL DEFAULT '',
    example_zh TEXT NOT NULL DEFAULT '',
    domain_def TEXT NOT NULL DEFAULT '',
    inflection TEXT NOT NULL DEFAULT '',
    example_source TEXT NOT NULL DEFAULT '',
    updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_words_rank ON words(rank);
CREATE INDEX IF NOT EXISTS idx_words_wordlist_rank ON words(wordlist, rank);
CREATE INDEX IF NOT EXISTS idx_words_word ON words(word);

CREATE TABLE IF NOT EXISTS study_progress (
    word_id INTEGER PRIMARY KEY REFERENCES words(id) ON DELETE CASCADE,
    word TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'new',
    stability REAL NOT NULL DEFAULT 0.0,
    difficulty REAL NOT NULL DEFAULT 5.0,
    reps INTEGER NOT NULL DEFAULT 0,
    lapses INTEGER NOT NULL DEFAULT 0,
    last_rating INTEGER NOT NULL DEFAULT 0,
    scheduled_days REAL NOT NULL DEFAULT 0.0,
    due_at INTEGER NOT NULL DEFAULT 0,
    last_reviewed_at INTEGER NOT NULL DEFAULT 0,
    first_learned_date TEXT NOT NULL DEFAULT '',
    last_reviewed_date TEXT NOT NULL DEFAULT '',
    correct_streak INTEGER NOT NULL DEFAULT 0,
    wrong_count INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_progress_due ON study_progress(due_at);
CREATE INDEX IF NOT EXISTS idx_progress_last_date ON study_progress(last_reviewed_date);
CREATE INDEX IF NOT EXISTS idx_progress_state ON study_progress(state);

CREATE TABLE IF NOT EXISTS review_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    word_id INTEGER NOT NULL,
    word TEXT NOT NULL,
    mode TEXT NOT NULL,
    rating INTEGER NOT NULL,
    correct INTEGER NOT NULL,
    stability_after REAL NOT NULL DEFAULT 0.0,
    difficulty_after REAL NOT NULL DEFAULT 5.0,
    scheduled_days REAL NOT NULL DEFAULT 0.0,
    review_date TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_review_logs_date ON review_logs(review_date);
CREATE INDEX IF NOT EXISTS idx_review_logs_word ON review_logs(word_id);

CREATE TABLE IF NOT EXISTS error_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    word_id INTEGER NOT NULL,
    word TEXT NOT NULL,
    source_mode TEXT NOT NULL,
    chosen_meaning TEXT NOT NULL DEFAULT '',
    correct_meaning TEXT NOT NULL DEFAULT '',
    error_date TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    resolved INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_error_logs_resolved ON error_logs(resolved, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_error_logs_word ON error_logs(word_id);

CREATE TABLE IF NOT EXISTS daily_stats (
    stat_date TEXT PRIMARY KEY,
    new_learned INTEGER NOT NULL DEFAULT 0,
    reviewed INTEGER NOT NULL DEFAULT 0,
    spot_check_total INTEGER NOT NULL DEFAULT 0,
    spot_check_correct INTEGER NOT NULL DEFAULT 0,
    quiz_total INTEGER NOT NULL DEFAULT 0,
    quiz_correct INTEGER NOT NULL DEFAULT 0,
    error_count INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS reminder_history (
    remind_date TEXT NOT NULL,
    remind_time TEXT NOT NULL,
    sent_at INTEGER NOT NULL,
    PRIMARY KEY (remind_date, remind_time)
);
"""

UPSERT_SQL = """
INSERT INTO words (
    wordlist, rank, word, phonetic,
    pos_n, pos_v, pos_adj, pos_adv, pos_prep, pos_pron, pos_conj, pos_aux, pos_art, pos_num, pos_interj, pos_part, pos_other,
    en_brief, en_n, en_v, en_adj, en_adv, en_prep, en_pron, en_conj, en_aux, en_art, en_num, en_interj, en_part, en_other,
    example_en, example_zh, domain_def, inflection, example_source, updated_at
) VALUES (
    ?, ?, ?, ?,
    ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
    ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
    ?, ?, ?, ?, ?, ?
)
ON CONFLICT(word) DO UPDATE SET
    wordlist = excluded.wordlist,
    rank = excluded.rank,
    phonetic = excluded.phonetic,
    pos_n = excluded.pos_n,
    pos_v = excluded.pos_v,
    pos_adj = excluded.pos_adj,
    pos_adv = excluded.pos_adv,
    pos_prep = excluded.pos_prep,
    pos_pron = excluded.pos_pron,
    pos_conj = excluded.pos_conj,
    pos_aux = excluded.pos_aux,
    pos_art = excluded.pos_art,
    pos_num = excluded.pos_num,
    pos_interj = excluded.pos_interj,
    pos_part = excluded.pos_part,
    pos_other = excluded.pos_other,
    en_brief = excluded.en_brief,
    en_n = excluded.en_n,
    en_v = excluded.en_v,
    en_adj = excluded.en_adj,
    en_adv = excluded.en_adv,
    en_prep = excluded.en_prep,
    en_pron = excluded.en_pron,
    en_conj = excluded.en_conj,
    en_aux = excluded.en_aux,
    en_art = excluded.en_art,
    en_num = excluded.en_num,
    en_interj = excluded.en_interj,
    en_part = excluded.en_part,
    en_other = excluded.en_other,
    example_en = excluded.example_en,
    example_zh = excluded.example_zh,
    domain_def = excluded.domain_def,
    inflection = excluded.inflection,
    example_source = excluded.example_source,
    updated_at = excluded.updated_at;
"""


def build_seed_db(csv_path: Path, db_path: Path) -> None:
    if not csv_path.is_file():
        raise FileNotFoundError(f"CSV file not found: {csv_path}")

    db_path.parent.mkdir(parents=True, exist_ok=True)
    if db_path.exists():
        db_path.unlink()

    now_sec = int(time.time())
    conn = sqlite3.connect(str(db_path))
    try:
        conn.executescript(SCHEMA_SQL)

        with csv_path.open("r", encoding="utf-8-sig", newline="") as f:
            reader = csv.reader(f)
            headers = [h.strip() for h in next(reader)]
            missing = [h for h in REQUIRED_HEADERS if h not in headers]
            if missing:
                raise ValueError(f"Missing required CSV headers: {missing}")

            idx = {h: headers.index(h) for h in REQUIRED_HEADERS}
            rows_to_insert = []
            for row in reader:
                if not row or all(not cell.strip() for cell in row):
                    continue
                def col(name: str) -> str:
                    i = idx[name]
                    return row[i].strip() if i < len(row) else ""

                word = col("单词")
                if not word:
                    continue
                try:
                    rank = int(col("排名") or "9999")
                except ValueError:
                    rank = 9999

                rows_to_insert.append((
                    col("词表"), rank, word, col("音标"),
                    col("n"), col("v"), col("adj"), col("adv"), col("prep"), col("pron"),
                    col("conj"), col("aux"), col("art"), col("num"), col("interj"), col("part"), col("other"),
                    col("英文简释"), col("英文·n"), col("英文·v"), col("英文·adj"), col("英文·adv"),
                    col("英文·prep"), col("英文·pron"), col("英文·conj"), col("英文·aux"), col("英文·art"),
                    col("英文·num"), col("英文·interj"), col("英文·part"), col("英文·other"),
                    col("英文例句"), col("例句译文"), col("专业释义"), col("词形变化（ECDICT）"), col("例句来源"),
                    now_sec,
                ))

        with conn:
            conn.executemany(UPSERT_SQL, rows_to_insert)
            conn.executemany(
                "INSERT OR IGNORE INTO settings (key, value) VALUES (?, ?)",
                [
                    ("daily_goal", "30"),
                    ("daily_new_words", "20"),
                    ("reminder_times", '["09:00","21:00"]'),
                    ("weekend_rest", "true"),
                    ("wordlist_filter", "all"),
                ],
            )

        conn.execute("VACUUM")
        count = conn.execute("SELECT COUNT(*) FROM words").fetchone()[0]
        print(f"Generated {db_path} with {count} words ({db_path.stat().st_size} bytes)")
    finally:
        conn.close()


if __name__ == "__main__":
    csv_arg = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_CSV
    db_arg = Path(sys.argv[2]) if len(sys.argv) > 2 else DEFAULT_DB
    build_seed_db(csv_arg, db_arg)
