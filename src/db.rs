use crate::fsrs::{preview_all_ratings, retrievability, schedule, FsrsState, RatingPreview};
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveTime, Timelike};
use rand::seq::SliceRandom;
use rand::Rng;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const STORAGE_DIR_NAME: &str = "storage";
pub const DB_FILE_NAME: &str = "word_memory.db";
pub const SEED_DB_REL_PATH: &str = "assets/vocab_seed.db";

pub const REQUIRED_CSV_HEADERS: [&str; 36] = [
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
];

const SCHEMA_SQL: &str = r#"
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

CREATE TABLE IF NOT EXISTS word_wordlists (
    word_id INTEGER NOT NULL REFERENCES words(id) ON DELETE CASCADE,
    wordlist TEXT NOT NULL,
    rank INTEGER NOT NULL DEFAULT 9999,
    PRIMARY KEY (word_id, wordlist)
);
CREATE INDEX IF NOT EXISTS idx_word_wordlists_list_rank ON word_wordlists(wordlist, rank);
CREATE INDEX IF NOT EXISTS idx_word_wordlists_word ON word_wordlists(word_id);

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

"#;

pub fn now_sec() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn local_today_str() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn local_hhmm_str() -> String {
    Local::now().format("%H:%M").to_string()
}

pub fn local_weekday_num() -> u32 {
    // 0 = Sunday, 1 = Monday .. 6 = Saturday
    Local::now().weekday().num_days_from_sunday()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosDefinition {
    pub pos: String,
    pub zh: String,
    pub en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordCard {
    pub id: i64,
    pub wordlist: String,
    pub rank: i64,
    pub word: String,
    pub phonetic: String,
    pub definitions: Vec<PosDefinition>,
    pub en_brief: String,
    pub example_en: String,
    pub example_zh: String,
    pub domain_def: String,
    pub inflection: String,
    pub example_source: String,
    pub summary_meaning: String,
    pub state: String,
    pub stability: f64,
    pub difficulty: f64,
    pub reps: i64,
    pub lapses: i64,
    pub retrievability: i32,
    pub previews: Vec<RatingPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceOption {
    pub id: String,
    pub pos: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NextCardResponse {
    pub is_spot_check: bool,
    pub spot_check_source: Option<String>, // "today" | "history"
    pub card_source: String,               // "new" | "review" | "error_book" | "spot_check"
    pub card: WordCard,
    pub choices: Vec<ChoiceOption>,
    pub correct_option_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizQuestion {
    pub word_id: i64,
    pub word: String,
    pub phonetic: String,
    pub wordlist: String,
    pub rank: i64,
    pub question_type: String, // "single" | "multiple"
    pub options: Vec<ChoiceOption>,
    pub correct_ids: Vec<String>,
    pub correct_summary: String,
    pub example_en: String,
    pub example_zh: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizAnswerInput {
    pub word_id: i64,
    pub selected_ids: Vec<String>,
    pub correct_ids: Vec<String>,
    pub selected_text: String,
    pub correct_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizGradeItem {
    pub word_id: i64,
    pub word: String,
    pub correct: bool,
    pub chosen_meaning: String,
    pub correct_meaning: String,
}

fn default_speech_engine() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsData {
    pub daily_goal: i64,
    pub daily_new_words: i64,
    pub reminder_times: Vec<String>,
    pub weekend_rest: bool,
    pub wordlist_filter: String,
    pub error_review_probability: i64,
    #[serde(default = "default_speech_engine")]
    pub speech_engine: String,
}

pub fn parse_reminder_times_str(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in raw.split(|c: char| c == ',' || c == '，' || c == ';' || c == '；' || c.is_whitespace()) {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        // Normalize H:MM to HH:MM if valid
        let normalized = if t.len() == 4 && t.as_bytes()[1] == b':' {
            format!("0{t}")
        } else {
            t.to_string()
        };
        if NaiveTime::parse_from_str(&normalized, "%H:%M").is_ok()
            && !out.iter().any(|x| x == &normalized)
        {
            out.push(normalized);
        }
    }
    out.sort();
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardStats {
    pub today: String,
    pub total_words: i64,
    pub learned_words: i64,
    pub mastered_words: i64,
    pub due_reviews: i64,
    pub today_new_learned: i64,
    pub today_reviewed: i64,
    pub today_total_done: i64,
    pub today_spot_total: i64,
    pub today_spot_correct: i64,
    pub today_quiz_total: i64,
    pub today_quiz_correct: i64,
    pub unresolved_errors: i64,
    pub streak_days: i64,
    pub settings: SettingsData,
    pub db_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressBucket {
    pub key: String,
    pub label: String,
    pub sub_label: String,
    pub new_learned: i64,
    pub reviewed: i64,
    pub total_studied: i64,
    pub error_count: i64,
    pub checks_total: i64,
    pub checks_correct: i64,
    pub accuracy_percent: f64,
    pub goal_met: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressErrorWord {
    pub word_id: i64,
    pub word: String,
    pub phonetic: String,
    pub wordlist: String,
    pub summary_meaning: String,
    pub wrong_count: i64,
    pub last_wrong_at: i64,
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressStats {
    pub period: String,
    pub today: String,
    pub range_start: String,
    pub range_end: String,
    pub daily_goal: i64,
    pub total_new_learned: i64,
    pub total_reviewed: i64,
    pub total_studied: i64,
    pub total_errors: i64,
    pub total_checks: i64,
    pub total_correct: i64,
    pub accuracy_percent: f64,
    pub active_days: i64,
    pub goal_met_days: i64,
    pub streak_days: i64,
    pub total_words: i64,
    pub learned_words: i64,
    pub mastered_words: i64,
    pub unresolved_errors: i64,
    pub buckets: Vec<ProgressBucket>,
    pub recent_errors: Vec<ProgressErrorWord>,
}


#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorLogItem {
    pub id: i64,
    pub word_id: i64,
    pub word: String,
    pub phonetic: String,
    pub wordlist: String,
    pub rank: i64,
    pub source_mode: String,
    pub chosen_meaning: String,
    pub correct_meaning: String,
    pub error_date: String,
    pub created_at: i64,
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordSearchItem {
    pub id: i64,
    pub wordlist: String,
    pub rank: i64,
    pub word: String,
    pub phonetic: String,
    pub definitions: Vec<PosDefinition>,
    pub example_en: String,
    pub example_zh: String,
    pub state: String,
    pub reps: i64,
    pub lapses: i64,
    pub stability: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CsvImportResult {
    pub inserted: i64,
    pub updated: i64,
    pub total_processed: i64,
    pub total_words: i64,
}

#[derive(Debug, Clone)]
struct RawWordRow {
    id: i64,
    wordlist: String,
    rank: i64,
    word: String,
    phonetic: String,
    pos_vals: [String; 13],
    en_vals: [String; 13],
    en_brief: String,
    example_en: String,
    example_zh: String,
    domain_def: String,
    inflection: String,
    example_source: String,
}

const POS_LABELS: [&str; 13] = [
    "n", "v", "adj", "adv", "prep", "pron", "conj", "aux", "art", "num", "interj", "part", "other",
];

impl RawWordRow {
    fn to_definitions(&self) -> Vec<PosDefinition> {
        let mut defs = Vec::new();
        for i in 0..13 {
            let zh = self.pos_vals[i].trim();
            let en = self.en_vals[i].trim();
            if !zh.is_empty() {
                defs.push(PosDefinition {
                    pos: POS_LABELS[i].to_string(),
                    zh: zh.to_string(),
                    en: en.to_string(),
                });
            }
        }
        if defs.is_empty() && !self.en_brief.trim().is_empty() {
            defs.push(PosDefinition {
                pos: "def".to_string(),
                zh: self.en_brief.trim().to_string(),
                en: self.en_brief.trim().to_string(),
            });
        }
        defs
    }

    fn summary_meaning(&self) -> String {
        let defs = self.to_definitions();
        let parts: Vec<String> = defs
            .iter()
            .take(2)
            .map(|d| format!("{}. {}", d.pos, truncate_meaning(&d.zh, 26)))
            .collect();
        if parts.is_empty() {
            truncate_meaning(&self.en_brief, 32)
        } else {
            parts.join("；")
        }
    }

    /// Extract distinct atomic meaning choices for multi-select questions.
    fn atomic_meanings(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let defs = self.to_definitions();

        // First collect one crisp meaning per POS
        for d in &defs {
            let clean = truncate_meaning(&d.zh, 28);
            let key = clean.to_lowercase();
            if !clean.is_empty() && seen.insert(key) {
                out.push((d.pos.clone(), clean));
            }
        }

        // If only 1 POS exists, split by Chinese/English semicolon to extract multiple distinct senses
        if out.len() < 2 {
            if let Some(first) = defs.first() {
                let segments: Vec<&str> = first
                    .zh
                    .split(|c| c == '；' || c == ';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                if segments.len() >= 2 {
                    out.clear();
                    seen.clear();
                    for seg in segments.into_iter().take(3) {
                        let clean = truncate_meaning(seg, 24);
                        let key = clean.to_lowercase();
                        if !clean.is_empty() && seen.insert(key) {
                            out.push((first.pos.clone(), clean));
                        }
                    }
                }
            }
        }
        out
    }
}

fn truncate_meaning(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    format!("{prefix}…")
}

pub struct WordMemoryStore {
    pub db_path: PathBuf,
    conn: Connection,
    cards_since_spot_check: u32,
    next_spot_check_threshold: u32,
    last_served_word_id: Option<i64>,
}

impl WordMemoryStore {
    pub fn open_at(base_dir: &Path) -> Result<Self, String> {
        let storage_dir = base_dir.join(STORAGE_DIR_NAME);
        fs::create_dir_all(&storage_dir)
            .map_err(|e| format!("Failed to create storage directory: {e}"))?;

        let db_path = storage_dir.join(DB_FILE_NAME);
        if !db_path.is_file() {
            let seed_path = base_dir.join(SEED_DB_REL_PATH);
            if seed_path.is_file() {
                fs::copy(&seed_path, &db_path)
                    .map_err(|e| format!("Failed to copy seed SQLite database: {e}"))?;
            }
        }

        let conn = Connection::open(&db_path)
            .map_err(|e| format!("Failed to open SQLite database: {e}"))?;

        // Low-memory, WAL-enabled SQLite pragmas (respects obox <300MB RAM ceiling)
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA cache_size = -1024;
             PRAGMA mmap_size = 0;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(|e| format!("Failed to apply SQLite PRAGMAs: {e}"))?;

        conn.execute_batch(SCHEMA_SQL)
            .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))?;

        let defaults = [
            ("daily_goal", "30"),
            ("daily_new_words", "20"),
            ("reminder_times", r#"["09:00","21:00"]"#),
            ("weekend_rest", "true"),
            ("wordlist_filter", "all"),
            ("error_review_probability", "25"),
        ];
        for (k, v) in defaults {
            conn.execute(
                "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
                params![k, v],
            )
            .map_err(|e| format!("Failed to seed setting {k}: {e}"))?;
        }

        // Ensure word_wordlists is populated for legacy DBs and merge new wordlists (e.g., TOEIC 核心词汇)
        // from assets/vocab_seed.db without ever touching existing study_progress or logs.
        Self::ensure_wordlists_synced(&conn, &base_dir.join(SEED_DB_REL_PATH))?;

        let mut rng = rand::thread_rng();
        Ok(Self {
            db_path,
            conn,
            cards_since_spot_check: 0,
            next_spot_check_threshold: rng.gen_range(3..=5),
            last_served_word_id: None,
        })
    }

    fn ensure_wordlists_synced(conn: &Connection, seed_path: &Path) -> Result<(), String> {
        // Backfill simple single-wordlist rows into word_wordlists if missing
        let _ = conn.execute(
            "INSERT OR IGNORE INTO word_wordlists (word_id, wordlist, rank)
             SELECT id, wordlist, rank FROM words
             WHERE TRIM(wordlist) != '' AND wordlist NOT LIKE '%·%'",
            [],
        );

        let seed_ver: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'seed_version'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or_default();

        let has_toeic: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM word_wordlists WHERE wordlist = 'TOEIC 核心词汇'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        if seed_ver == "2" && has_toeic > 0 {
            return Ok(());
        }
        if !seed_path.is_file() {
            return Ok(());
        }

        let seed_str = seed_path.to_string_lossy().to_string();
        conn.execute("ATTACH DATABASE ?1 AS seed", params![seed_str])
            .map_err(|e| format!("Failed to attach seed DB for upgrade: {e}"))?;

        let merge_result = conn.execute_batch(
            "BEGIN IMMEDIATE;
             INSERT OR IGNORE INTO main.words (
                 wordlist, rank, word, phonetic,
                 pos_n, pos_v, pos_adj, pos_adv, pos_prep, pos_pron, pos_conj, pos_aux, pos_art, pos_num, pos_interj, pos_part, pos_other,
                 en_brief, en_n, en_v, en_adj, en_adv, en_prep, en_pron, en_conj, en_aux, en_art, en_num, en_interj, en_part, en_other,
                 example_en, example_zh, domain_def, inflection, example_source, updated_at
             )
             SELECT
                 wordlist, rank, word, phonetic,
                 pos_n, pos_v, pos_adj, pos_adv, pos_prep, pos_pron, pos_conj, pos_aux, pos_art, pos_num, pos_interj, pos_part, pos_other,
                 en_brief, en_n, en_v, en_adj, en_adv, en_prep, en_pron, en_conj, en_aux, en_art, en_num, en_interj, en_part, en_other,
                 example_en, example_zh, domain_def, inflection, example_source, updated_at
             FROM seed.words;

             INSERT OR REPLACE INTO main.word_wordlists (word_id, wordlist, rank)
             SELECT mw.id, swl.wordlist, swl.rank
             FROM seed.word_wordlists swl
             INNER JOIN seed.words sw ON sw.id = swl.word_id
             INNER JOIN main.words mw ON LOWER(mw.word) = LOWER(sw.word);

             UPDATE main.words
             SET wordlist = (
                 SELECT sw.wordlist
                 FROM seed.words sw
                 WHERE LOWER(sw.word) = LOWER(main.words.word)
                 LIMIT 1
             )
             WHERE EXISTS (
                 SELECT 1 FROM seed.words sw WHERE LOWER(sw.word) = LOWER(main.words.word)
             );

             INSERT INTO main.settings (key, value) VALUES ('seed_version', '2')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value;
             COMMIT;",
        );

        if merge_result.is_err() {
            let _ = conn.execute_batch("ROLLBACK;");
        }
        let _ = conn.execute("DETACH DATABASE seed", []);
        merge_result.map_err(|e| format!("Failed to merge seed wordlists: {e}"))
    }

    pub fn get_settings(&self) -> Result<SettingsData, String> {
        let mut map: HashMap<String, String> = HashMap::new();
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM settings")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        for row in rows {
            if let Ok((k, v)) = row {
                map.insert(k, v);
            }
        }

        let daily_goal = map
            .get("daily_goal")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(30)
            .clamp(5, 500);
        let daily_new_words = map
            .get("daily_new_words")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(20)
            .clamp(1, 300);
        let reminder_times: Vec<String> = map
            .get("reminder_times")
            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
            .unwrap_or_else(|| vec!["09:00".to_string(), "21:00".to_string()]);
        let weekend_rest = map
            .get("weekend_rest")
            .map(|s| s == "true" || s == "1")
            .unwrap_or(true);
        let wordlist_filter = map
            .get("wordlist_filter")
            .cloned()
            .unwrap_or_else(|| "all".to_string());
        let error_review_probability = map
            .get("error_review_probability")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(25)
            .clamp(0, 60);
        let speech_engine = match map.get("speech_engine").map(|s| s.as_str()) {
            Some("os_tts") => "os_tts".to_string(),
            Some("ipa_synth") => "ipa_synth".to_string(),
            _ => "auto".to_string(),
        };

        Ok(SettingsData {
            daily_goal,
            daily_new_words,
            reminder_times,
            weekend_rest,
            wordlist_filter,
            error_review_probability,
            speech_engine,
        })
    }

    pub fn update_settings(&self, input: &SettingsData) -> Result<SettingsData, String> {
        let daily_goal = input.daily_goal.clamp(5, 500);
        let daily_new_words = input.daily_new_words.clamp(1, 300);

        let mut clean_times: Vec<String> = Vec::new();
        for t in &input.reminder_times {
            let trimmed = t.trim();
            if NaiveTime::parse_from_str(trimmed, "%H:%M").is_ok()
                && !clean_times.iter().any(|x| x == trimmed)
            {
                clean_times.push(trimmed.to_string());
            }
        }
        clean_times.sort();

        let wordlist_filter = match input.wordlist_filter.as_str() {
            "NGSL 1.2" | "TSL 1.2" | "TOEIC 核心词汇" => input.wordlist_filter.clone(),
            _ => "all".to_string(),
        };
        let speech_engine = match input.speech_engine.as_str() {
            "os_tts" => "os_tts".to_string(),
            "ipa_synth" => "ipa_synth".to_string(),
            _ => "auto".to_string(),
        };

        let times_json =
            serde_json::to_string(&clean_times).unwrap_or_else(|_| "[]".to_string());
        let pairs = [
            ("daily_goal", daily_goal.to_string()),
            ("daily_new_words", daily_new_words.to_string()),
            ("reminder_times", times_json),
            (
                "weekend_rest",
                if input.weekend_rest {
                    "true".to_string()
                } else {
                    "false".to_string()
                },
            ),
            ("wordlist_filter", wordlist_filter.clone()),
            (
                "error_review_probability",
                input.error_review_probability.clamp(0, 60).to_string(),
            ),
            ("speech_engine", speech_engine.clone()),
        ];

        for (k, v) in pairs {
            self.conn
                .execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![k, v],
                )
                .map_err(|e| format!("Failed to save setting {k}: {e}"))?;
        }

        self.get_settings()
    }

    /// Look up the authentic IPA phonetic transcription for an English word from SQLite.
    pub fn lookup_word_phonetic(&self, word: &str) -> Option<String> {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.conn
            .query_row(
                "SELECT phonetic FROM words WHERE LOWER(word) = LOWER(?1) AND TRIM(phonetic) != '' LIMIT 1",
                params![trimmed],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn get_dashboard(&self, today: &str) -> Result<DashboardStats, String> {
        let settings = self.get_settings()?;
        let now = now_sec();

        let (total_words, learned_words, mastered_words, due_reviews): (i64, i64, i64, i64) =
            if settings.wordlist_filter == "all" {
                let t = self
                    .conn
                    .query_row("SELECT COUNT(*) FROM words", [], |r| r.get(0))
                    .unwrap_or(0);
                let l = self
                    .conn
                    .query_row("SELECT COUNT(*) FROM study_progress WHERE reps > 0", [], |r| {
                        r.get(0)
                    })
                    .unwrap_or(0);
                let m = self
                    .conn
                    .query_row(
                        "SELECT COUNT(*) FROM study_progress WHERE state = 'review' AND stability >= 14.0",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let d = self
                    .conn
                    .query_row(
                        "SELECT COUNT(*) FROM study_progress WHERE reps > 0 AND due_at <= ?1",
                        params![now],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                (t, l, m, d)
            } else {
                let wl = &settings.wordlist_filter;
                let t = self
                    .conn
                    .query_row(
                        "SELECT COUNT(*) FROM word_wordlists WHERE wordlist = ?1",
                        params![wl],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let l = self
                    .conn
                    .query_row(
                        "SELECT COUNT(*) FROM study_progress sp
                         INNER JOIN word_wordlists ww ON ww.word_id = sp.word_id
                         WHERE ww.wordlist = ?1 AND sp.reps > 0",
                        params![wl],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let m = self
                    .conn
                    .query_row(
                        "SELECT COUNT(*) FROM study_progress sp
                         INNER JOIN word_wordlists ww ON ww.word_id = sp.word_id
                         WHERE ww.wordlist = ?1 AND sp.state = 'review' AND sp.stability >= 14.0",
                        params![wl],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let d = self
                    .conn
                    .query_row(
                        "SELECT COUNT(*) FROM study_progress sp
                         INNER JOIN word_wordlists ww ON ww.word_id = sp.word_id
                         WHERE ww.wordlist = ?1 AND sp.reps > 0 AND sp.due_at <= ?2",
                        params![wl, now],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                (t, l, m, d)
            };
        let unresolved_errors: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM error_logs WHERE resolved = 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let (today_new, today_rev, spot_tot, spot_ok, quiz_tot, quiz_ok) = self
            .conn
            .query_row(
                "SELECT new_learned, reviewed, spot_check_total, spot_check_correct, quiz_total, quiz_correct
                 FROM daily_stats WHERE stat_date = ?1",
                params![today],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?
            .unwrap_or((0, 0, 0, 0, 0, 0));

        let streak_days = self.compute_streak_days(today);

        Ok(DashboardStats {
            today: today.to_string(),
            total_words,
            learned_words,
            mastered_words,
            due_reviews,
            today_new_learned: today_new,
            today_reviewed: today_rev,
            today_total_done: today_new + today_rev,
            today_spot_total: spot_tot,
            today_spot_correct: spot_ok,
            today_quiz_total: quiz_tot,
            today_quiz_correct: quiz_ok,
            unresolved_errors,
            streak_days,
            settings,
            db_path: self.db_path.to_string_lossy().into_owned(),
        })
    }

    fn compute_streak_days(&self, today: &str) -> i64 {
        let mut stmt = match self.conn.prepare(
            "SELECT stat_date FROM daily_stats
             WHERE (new_learned + reviewed + quiz_total + spot_check_total) > 0
             ORDER BY stat_date DESC LIMIT 365",
        ) {
            Ok(s) => s,
            Err(_) => return 0,
        };
        let dates: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .collect();
        if dates.is_empty() {
            return 0;
        }
        let date_set: HashSet<String> = dates.into_iter().collect();
        let Ok(mut cursor) = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d") else {
            return 0;
        };
        if !date_set.contains(&cursor.format("%Y-%m-%d").to_string()) {
            if let Some(prev) = cursor.pred_opt() {
                cursor = prev;
            }
        }
        let mut streak = 0i64;
        while date_set.contains(&cursor.format("%Y-%m-%d").to_string()) {
            streak += 1;
            match cursor.pred_opt() {
                Some(prev) => cursor = prev,
                None => break,
            }
        }
        streak
    }

    fn load_raw_word(&self, word_id: i64) -> Result<RawWordRow, String> {
        self.conn
            .query_row(
                "SELECT id, wordlist, rank, word, phonetic,
                        pos_n, pos_v, pos_adj, pos_adv, pos_prep, pos_pron, pos_conj,
                        pos_aux, pos_art, pos_num, pos_interj, pos_part, pos_other,
                        en_brief,
                        en_n, en_v, en_adj, en_adv, en_prep, en_pron, en_conj,
                        en_aux, en_art, en_num, en_interj, en_part, en_other,
                        example_en, example_zh, domain_def, inflection, example_source
                 FROM words WHERE id = ?1",
                params![word_id],
                Self::map_raw_word,
            )
            .map_err(|e| format!("Word not found (id={word_id}): {e}"))
    }

    fn map_raw_word(r: &rusqlite::Row<'_>) -> rusqlite::Result<RawWordRow> {
        Ok(RawWordRow {
            id: r.get(0)?,
            wordlist: r.get(1)?,
            rank: r.get(2)?,
            word: r.get(3)?,
            phonetic: r.get(4)?,
            pos_vals: [
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
                r.get(11)?,
                r.get(12)?,
                r.get(13)?,
                r.get(14)?,
                r.get(15)?,
                r.get(16)?,
                r.get(17)?,
            ],
            en_brief: r.get(18)?,
            en_vals: [
                r.get(19)?,
                r.get(20)?,
                r.get(21)?,
                r.get(22)?,
                r.get(23)?,
                r.get(24)?,
                r.get(25)?,
                r.get(26)?,
                r.get(27)?,
                r.get(28)?,
                r.get(29)?,
                r.get(30)?,
                r.get(31)?,
            ],
            example_en: r.get(32)?,
            example_zh: r.get(33)?,
            domain_def: r.get(34)?,
            inflection: r.get(35)?,
            example_source: r.get(36)?,
        })
    }

    fn load_progress(&self, word_id: i64) -> Result<(FsrsState, i64), String> {
        let row = self
            .conn
            .query_row(
                "SELECT state, stability, difficulty, reps, lapses, last_reviewed_at
                 FROM study_progress WHERE word_id = ?1",
                params![word_id],
                |r| {
                    Ok((
                        FsrsState {
                            state: r.get(0)?,
                            stability: r.get(1)?,
                            difficulty: r.get(2)?,
                            reps: r.get(3)?,
                            lapses: r.get(4)?,
                        },
                        r.get::<_, i64>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;

        Ok(row.unwrap_or((
            FsrsState {
                state: "new".to_string(),
                stability: 0.0,
                difficulty: 5.0,
                reps: 0,
                lapses: 0,
            },
            0,
        )))
    }

    fn build_word_card(&self, word_id: i64) -> Result<WordCard, String> {
        let raw = self.load_raw_word(word_id)?;
        let (fsrs_state, last_reviewed_at) = self.load_progress(word_id)?;
        let now = now_sec();
        let elapsed_days = if last_reviewed_at > 0 && now > last_reviewed_at {
            (now - last_reviewed_at) as f64 / 86400.0
        } else {
            0.0
        };
        let ret = if fsrs_state.reps > 0 && fsrs_state.stability > 0.0 {
            (retrievability(elapsed_days, fsrs_state.stability) * 100.0).round() as i32
        } else {
            0
        };
        let previews = preview_all_ratings(&fsrs_state, elapsed_days);

        Ok(WordCard {
            id: raw.id,
            wordlist: raw.wordlist.clone(),
            rank: raw.rank,
            word: raw.word.clone(),
            phonetic: raw.phonetic.clone(),
            definitions: raw.to_definitions(),
            en_brief: raw.en_brief.clone(),
            example_en: raw.example_en.clone(),
            example_zh: raw.example_zh.clone(),
            domain_def: raw.domain_def.clone(),
            inflection: raw.inflection.clone(),
            example_source: raw.example_source.clone(),
            summary_meaning: raw.summary_meaning(),
            state: fsrs_state.state,
            stability: fsrs_state.stability,
            difficulty: fsrs_state.difficulty,
            reps: fsrs_state.reps,
            lapses: fsrs_state.lapses,
            retrievability: ret,
            previews,
        })
    }

    /// Rank-weighted random selection: lower rank (higher frequency) gets much higher weight.
    fn pick_weighted_id(candidates: &[(i64, i64)]) -> Option<i64> {
        if candidates.is_empty() {
            return None;
        }
        let mut rng = rand::thread_rng();
        let weights: Vec<f64> = candidates
            .iter()
            .map(|(_, rank)| 1.0 / ((*rank).max(1) as f64 + 12.0).powf(0.85))
            .collect();
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            return Some(candidates[0].0);
        }
        let mut target = rng.gen::<f64>() * total;
        for (i, w) in weights.iter().enumerate() {
            target -= *w;
            if target <= 0.0 {
                return Some(candidates[i].0);
            }
        }
        candidates.last().map(|(id, _)| *id)
    }

    fn pick_rank_weighted_word(
        &self,
        wordlist_filter: &str,
        unlearned_only: bool,
        exclude_id: Option<i64>,
    ) -> Result<Option<i64>, String> {
        let excl = exclude_id.unwrap_or(-1);
        let mut candidates: Vec<(i64, i64)> = Vec::new();

        if unlearned_only {
            if wordlist_filter == "all" {
                let mut stmt = self
                    .conn
                    .prepare(
                        "SELECT w.id, w.rank FROM words w
                         LEFT JOIN study_progress p ON p.word_id = w.id
                         WHERE (p.word_id IS NULL OR p.reps = 0) AND w.id != ?1",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![excl], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
                    .map_err(|e| e.to_string())?;
                for r in rows.flatten() {
                    candidates.push(r);
                }
            } else {
                let mut stmt = self
                    .conn
                    .prepare(
                        "SELECT w.id, ww.rank FROM word_wordlists ww
                         INNER JOIN words w ON w.id = ww.word_id
                         LEFT JOIN study_progress p ON p.word_id = w.id
                         WHERE ww.wordlist = ?1 AND (p.word_id IS NULL OR p.reps = 0) AND w.id != ?2",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![wordlist_filter, excl], |r| {
                        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
                    })
                    .map_err(|e| e.to_string())?;
                for r in rows.flatten() {
                    candidates.push(r);
                }
            }
        } else if wordlist_filter == "all" {
            let mut stmt = self
                .conn
                .prepare("SELECT id, rank FROM words WHERE id != ?1")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![excl], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                candidates.push(r);
            }
        } else {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT ww.word_id, ww.rank FROM word_wordlists ww
                     WHERE ww.wordlist = ?1 AND ww.word_id != ?2",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![wordlist_filter, excl], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
                })
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                candidates.push(r);
            }
        }

        Ok(Self::pick_weighted_id(&candidates))
    }

    fn pick_error_book_word(&self, exclude_id: Option<i64>) -> Result<Option<i64>, String> {
        let excl = exclude_id.unwrap_or(-1);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT DISTINCT word_id FROM error_logs
                 WHERE resolved = 0 AND word_id != ?1
                 ORDER BY created_at DESC LIMIT 80",
            )
            .map_err(|e| e.to_string())?;
        let ids: Vec<i64> = stmt
            .query_map(params![excl], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        if ids.is_empty() {
            return Ok(None);
        }
        let mut rng = rand::thread_rng();
        Ok(ids.choose(&mut rng).copied())
    }

    /// Record a studied word when user advances via Next without manual FSRS button grading.
    pub fn mark_studied(&mut self, word_id: i64, today: &str) -> Result<WordCard, String> {
        let raw = self.load_raw_word(word_id)?;
        let (current_state, _) = self.load_progress(word_id)?;
        let now = now_sec();
        let is_first_time = current_state.reps == 0;

        let already_studied_today: bool = self
            .conn
            .query_row(
                "SELECT 1 FROM review_logs WHERE word_id = ?1 AND review_date = ?2 AND mode = 'study' LIMIT 1",
                params![word_id, today],
                |_| Ok(true),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or(false);

        if is_first_time {
            self.conn
                .execute(
                    "INSERT INTO study_progress (
                        word_id, word, state, stability, difficulty, reps, lapses, last_rating,
                        scheduled_days, due_at, last_reviewed_at, first_learned_date, last_reviewed_date,
                        correct_streak, wrong_count
                     ) VALUES (?1, ?2, 'learning', 1.0, 5.0, 1, 0, 3, 1.0, ?3, ?4, ?5, ?5, 0, 0)
                     ON CONFLICT(word_id) DO UPDATE SET
                        last_reviewed_at = excluded.last_reviewed_at,
                        last_reviewed_date = excluded.last_reviewed_date",
                    params![word_id, raw.word, now + 86400, now, today],
                )
                .map_err(|e| format!("Failed to mark word studied: {e}"))?;
        } else {
            self.conn
                .execute(
                    "UPDATE study_progress
                     SET last_reviewed_at = ?1, last_reviewed_date = ?2
                     WHERE word_id = ?3",
                    params![now, today, word_id],
                )
                .map_err(|e| format!("Failed to update study timestamp: {e}"))?;
        }

        self.conn
            .execute(
                "INSERT INTO review_logs (
                    word_id, word, mode, rating, correct, stability_after, difficulty_after,
                    scheduled_days, review_date, created_at
                 ) VALUES (?1, ?2, 'study', 3, 1, ?3, ?4, 1.0, ?5, ?6)",
                params![
                    word_id,
                    raw.word,
                    if is_first_time { 1.0 } else { current_state.stability },
                    current_state.difficulty,
                    today,
                    now,
                ],
            )
            .map_err(|e| format!("Failed to log study pass: {e}"))?;

        self.conn
            .execute(
                "INSERT OR IGNORE INTO daily_stats (stat_date) VALUES (?1)",
                params![today],
            )
            .map_err(|e| e.to_string())?;

        if is_first_time {
            self.conn
                .execute(
                    "UPDATE daily_stats SET new_learned = new_learned + 1 WHERE stat_date = ?1",
                    params![today],
                )
                .map_err(|e| e.to_string())?;
        } else if !already_studied_today {
            self.conn
                .execute(
                    "UPDATE daily_stats SET reviewed = reviewed + 1 WHERE stat_date = ?1",
                    params![today],
                )
                .map_err(|e| e.to_string())?;
        }

        self.cards_since_spot_check = self.cards_since_spot_check.saturating_add(1);
        self.build_word_card(word_id)
    }

    /// Return ordered chronological history of words studied today for Previous-card recall.
    pub fn get_today_history(&self, today: &str) -> Result<Vec<WordCard>, String> {
        let ids: Vec<i64> = {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT word_id FROM review_logs
                     WHERE review_date = ?1 AND mode = 'study'
                     ORDER BY id ASC",
                )
                .map_err(|e| e.to_string())?;
            let out: Vec<i64> = stmt
                .query_map(params![today], |r| r.get::<_, i64>(0))
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            out
        };

        // Keep chronological order while deduplicating consecutive/repeat visits (keeping latest order)
        let mut dedup: Vec<i64> = Vec::new();
        for id in ids {
            if let Some(pos) = dedup.iter().position(|x| *x == id) {
                dedup.remove(pos);
            }
            dedup.push(id);
        }

        let mut cards: Vec<WordCard> = Vec::new();
        for id in dedup {
            if let Ok(card) = self.build_word_card(id) {
                cards.push(card);
            }
        }
        Ok(cards)
    }

    fn pick_due_review_word(
        &self,
        wordlist_filter: &str,
        exclude_id: Option<i64>,
    ) -> Result<Option<i64>, String> {
        let now = now_sec();
        let excl = exclude_id.unwrap_or(-1);
        let ids: Vec<i64> = if wordlist_filter == "all" {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT word_id FROM study_progress
                     WHERE reps > 0 AND due_at <= ?1 AND word_id != ?2
                     ORDER BY due_at ASC LIMIT 12",
                )
                .map_err(|e| e.to_string())?;
            let out: Vec<i64> = stmt
                .query_map(params![now, excl], |r| r.get::<_, i64>(0))
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            out
        } else {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT sp.word_id FROM study_progress sp
                     INNER JOIN word_wordlists ww ON ww.word_id = sp.word_id
                     WHERE ww.wordlist = ?1 AND sp.reps > 0 AND sp.due_at <= ?2 AND sp.word_id != ?3
                     ORDER BY sp.due_at ASC LIMIT 12",
                )
                .map_err(|e| e.to_string())?;
            let out: Vec<i64> = stmt
                .query_map(params![wordlist_filter, now, excl], |r| r.get::<_, i64>(0))
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            out
        };
        if ids.is_empty() {
            return Ok(None);
        }
        let mut rng = rand::thread_rng();
        Ok(ids.choose(&mut rng).copied())
    }

    fn build_spot_check_choices(
        &self,
        target: &RawWordRow,
    ) -> Result<(Vec<ChoiceOption>, String), String> {
        let correct_id = format!("opt-{}", target.id);
        let correct_text = target.summary_meaning();
        let mut options = vec![ChoiceOption {
            id: correct_id.clone(),
            pos: String::new(),
            text: correct_text.clone(),
        }];

        let mut seen_texts: HashSet<String> = HashSet::new();
        seen_texts.insert(correct_text.to_lowercase());

        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, wordlist, rank, word, phonetic,
                        pos_n, pos_v, pos_adj, pos_adv, pos_prep, pos_pron, pos_conj,
                        pos_aux, pos_art, pos_num, pos_interj, pos_part, pos_other,
                        en_brief,
                        en_n, en_v, en_adj, en_adv, en_prep, en_pron, en_conj,
                        en_aux, en_art, en_num, en_interj, en_part, en_other,
                        example_en, example_zh, domain_def, inflection, example_source
                 FROM words WHERE id != ?1 ORDER BY RANDOM() LIMIT 18",
            )
            .map_err(|e| e.to_string())?;
        let distractors: Vec<RawWordRow> = stmt
            .query_map(params![target.id], Self::map_raw_word)
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        for d in distractors {
            if options.len() >= 4 {
                break;
            }
            let summary = d.summary_meaning();
            if !summary.is_empty() && seen_texts.insert(summary.to_lowercase()) {
                options.push(ChoiceOption {
                    id: format!("opt-{}", d.id),
                    pos: String::new(),
                    text: summary,
                });
            }
        }

        let mut rng = rand::thread_rng();
        options.shuffle(&mut rng);
        Ok((options, correct_id))
    }

    /// Fetch the next study card OR trigger a random spot-check (heavily weighted to today's words).
    pub fn next_card(
        &mut self,
        today: &str,
        force_refresh: bool,
        exclude_word_id: Option<i64>,
    ) -> Result<NextCardResponse, String> {
        let settings = self.get_settings()?;
        let excl = exclude_word_id.or(self.last_served_word_id);
        let mut rng = rand::thread_rng();

        // 1. Check whether to trigger an inline random spot-check during study
        if !force_refresh && self.cards_since_spot_check >= self.next_spot_check_threshold {
            let today_ids: Vec<i64> = {
                let mut stmt = self
                    .conn
                    .prepare(
                        "SELECT word_id FROM study_progress
                         WHERE last_reviewed_date = ?1 AND word_id != ?2",
                    )
                    .map_err(|e| e.to_string())?;
                let out: Vec<i64> = stmt
                    .query_map(params![today, excl.unwrap_or(-1)], |r| r.get(0))
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .collect();
                out
            };

            let history_ids: Vec<i64> = {
                let mut stmt = self
                    .conn
                    .prepare(
                        "SELECT word_id FROM study_progress
                         WHERE last_reviewed_date != '' AND last_reviewed_date < ?1 AND word_id != ?2",
                    )
                    .map_err(|e| e.to_string())?;
                let out: Vec<i64> = stmt
                    .query_map(params![today, excl.unwrap_or(-1)], |r| r.get(0))
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .collect();
                out
            };

            // Weighted heavily toward today's words (75% today / 25% history)
            let picked: Option<(i64, &'static str)> = match (today_ids.is_empty(), history_ids.is_empty()) {
                (false, false) => {
                    if rng.gen_bool(0.75) {
                        today_ids.choose(&mut rng).copied().map(|id| (id, "today"))
                    } else {
                        history_ids.choose(&mut rng).copied().map(|id| (id, "history"))
                    }
                }
                (false, true) => today_ids.choose(&mut rng).copied().map(|id| (id, "today")),
                (true, false) => history_ids.choose(&mut rng).copied().map(|id| (id, "history")),
                (true, true) => None,
            };

            if let Some((word_id, source)) = picked {
                self.cards_since_spot_check = 0;
                self.next_spot_check_threshold = rng.gen_range(4..=6);
                self.last_served_word_id = Some(word_id);
                let raw = self.load_raw_word(word_id)?;
                let (choices, correct_id) = self.build_spot_check_choices(&raw)?;
                let card = self.build_word_card(word_id)?;
                return Ok(NextCardResponse {
                    is_spot_check: true,
                    spot_check_source: Some(source.to_string()),
                    card_source: "spot_check".to_string(),
                    card,
                    choices,
                    correct_option_id: Some(correct_id),
                });
            }
        }

        // 2. Regular study card selection
        let today_new: i64 = self
            .conn
            .query_row(
                "SELECT new_learned FROM daily_stats WHERE stat_date = ?1",
                params![today],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or(0);

        let (chosen_id, card_source) = if force_refresh {
            // Explicit refresh -> fresh rank-weighted random word (still allows small chance of error book)
            let err_hit = settings.error_review_probability > 0
                && rng.gen_range(0..100) < (settings.error_review_probability / 2).max(1);
            if err_hit {
                if let Some(eid) = self.pick_error_book_word(excl)? {
                    (Some(eid), "error_book".to_string())
                } else if let Some(nid) =
                    self.pick_rank_weighted_word(&settings.wordlist_filter, true, excl)?
                {
                    (Some(nid), "new".to_string())
                } else {
                    // All words in this wordlist (including duplicates learned in other lists) are already learned -> review only!
                    let wid = self
                        .pick_due_review_word(&settings.wordlist_filter, excl)?
                        .or(self.pick_rank_weighted_word(&settings.wordlist_filter, false, excl)?)
                        .or(self.pick_rank_weighted_word("all", false, None)?);
                    (wid, "review".to_string())
                }
            } else if let Some(nid) =
                self.pick_rank_weighted_word(&settings.wordlist_filter, true, excl)?
            {
                (Some(nid), "new".to_string())
            } else {
                let wid = self
                    .pick_due_review_word(&settings.wordlist_filter, excl)?
                    .or(self.pick_rank_weighted_word(&settings.wordlist_filter, false, excl)?)
                    .or(self.pick_rank_weighted_word("all", false, None)?);
                (wid, "review".to_string())
            }
        } else {
            // Randomly inject unresolved words from error_logs according to configured probability
            let inject_error = settings.error_review_probability > 0
                && rng.gen_range(0..100) < settings.error_review_probability;
            let error_pick = if inject_error {
                self.pick_error_book_word(excl)?
            } else {
                None
            };

            if let Some(eid) = error_pick {
                (Some(eid), "error_book".to_string())
            } else {
                let due_id = self.pick_due_review_word(&settings.wordlist_filter, excl)?;
                let want_due = due_id.is_some()
                    && (today_new >= settings.daily_new_words || rng.gen_bool(0.5));
                if want_due {
                    (due_id, "review".to_string())
                } else if let Some(nid) =
                    self.pick_rank_weighted_word(&settings.wordlist_filter, true, excl)?
                {
                    (Some(nid), "new".to_string())
                } else if let Some(did) = due_id {
                    (Some(did), "review".to_string())
                } else {
                    // All words in this wordlist are already learned (including duplicates from other wordlists) -> review only!
                    let wid = self
                        .pick_rank_weighted_word(&settings.wordlist_filter, false, excl)?
                        .or(self.pick_rank_weighted_word("all", false, None)?);
                    (wid, "review".to_string())
                }
            }
        };

        let word_id = chosen_id.ok_or_else(|| "词库为空，请先导入 CSV 词库文件。".to_string())?;
        self.last_served_word_id = Some(word_id);
        let card = self.build_word_card(word_id)?;

        Ok(NextCardResponse {
            is_spot_check: false,
            spot_check_source: None,
            card_source,
            card,
            choices: Vec::new(),
            correct_option_id: None,
        })
    }

    fn apply_fsrs_record(
        &self,
        word_id: i64,
        mode: &str,
        rating: i32,
        correct: bool,
        chosen_meaning: &str,
        correct_meaning: &str,
        today: &str,
    ) -> Result<(), String> {
        let raw = self.load_raw_word(word_id)?;
        let (current_state, last_reviewed_at) = self.load_progress(word_id)?;
        let is_first_time = current_state.reps == 0;
        let now = now_sec();
        let elapsed_days = if last_reviewed_at > 0 && now > last_reviewed_at {
            (now - last_reviewed_at) as f64 / 86400.0
        } else {
            0.0
        };

        let outcome = schedule(&current_state, rating, elapsed_days);
        let due_at = now + outcome.interval_seconds;

        let (first_date, prev_streak, prev_wrong): (String, i64, i64) = self
            .conn
            .query_row(
                "SELECT first_learned_date, correct_streak, wrong_count FROM study_progress WHERE word_id = ?1",
                params![word_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or_else(|| (today.to_string(), 0, 0));

        let final_first_date = if first_date.is_empty() {
            today.to_string()
        } else {
            first_date
        };
        let new_streak = if correct { prev_streak + 1 } else { 0 };
        let new_wrong = if correct { prev_wrong } else { prev_wrong + 1 };

        self.conn
            .execute(
                "INSERT INTO study_progress (
                    word_id, word, state, stability, difficulty, reps, lapses, last_rating,
                    scheduled_days, due_at, last_reviewed_at, first_learned_date, last_reviewed_date,
                    correct_streak, wrong_count
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                 ON CONFLICT(word_id) DO UPDATE SET
                    word = excluded.word,
                    state = excluded.state,
                    stability = excluded.stability,
                    difficulty = excluded.difficulty,
                    reps = excluded.reps,
                    lapses = excluded.lapses,
                    last_rating = excluded.last_rating,
                    scheduled_days = excluded.scheduled_days,
                    due_at = excluded.due_at,
                    last_reviewed_at = excluded.last_reviewed_at,
                    last_reviewed_date = excluded.last_reviewed_date,
                    correct_streak = excluded.correct_streak,
                    wrong_count = excluded.wrong_count",
                params![
                    word_id,
                    raw.word,
                    outcome.state,
                    outcome.stability,
                    outcome.difficulty,
                    outcome.reps,
                    outcome.lapses,
                    rating,
                    outcome.scheduled_days,
                    due_at,
                    now,
                    final_first_date,
                    today,
                    new_streak,
                    new_wrong,
                ],
            )
            .map_err(|e| format!("Failed to update study_progress: {e}"))?;

        self.conn
            .execute(
                "INSERT INTO review_logs (
                    word_id, word, mode, rating, correct, stability_after, difficulty_after,
                    scheduled_days, review_date, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    word_id,
                    raw.word,
                    mode,
                    rating,
                    if correct { 1 } else { 0 },
                    outcome.stability,
                    outcome.difficulty,
                    outcome.scheduled_days,
                    today,
                    now,
                ],
            )
            .map_err(|e| format!("Failed to insert review_logs: {e}"))?;

        // Update daily_stats row
        self.conn
            .execute(
                "INSERT OR IGNORE INTO daily_stats (stat_date) VALUES (?1)",
                params![today],
            )
            .map_err(|e| e.to_string())?;

        match mode {
            "study" => {
                if is_first_time {
                    self.conn
                        .execute(
                            "UPDATE daily_stats SET new_learned = new_learned + 1 WHERE stat_date = ?1",
                            params![today],
                        )
                        .map_err(|e| e.to_string())?;
                } else {
                    self.conn
                        .execute(
                            "UPDATE daily_stats SET reviewed = reviewed + 1 WHERE stat_date = ?1",
                            params![today],
                        )
                        .map_err(|e| e.to_string())?;
                }
            }
            "spot_check" => {
                self.conn
                    .execute(
                        "UPDATE daily_stats SET spot_check_total = spot_check_total + 1,
                         spot_check_correct = spot_check_correct + ?2 WHERE stat_date = ?1",
                        params![today, if correct { 1 } else { 0 }],
                    )
                    .map_err(|e| e.to_string())?;
            }
            "quiz" => {
                self.conn
                    .execute(
                        "UPDATE daily_stats SET quiz_total = quiz_total + 1,
                         quiz_correct = quiz_correct + ?2 WHERE stat_date = ?1",
                        params![today, if correct { 1 } else { 0 }],
                    )
                    .map_err(|e| e.to_string())?;
            }
            _ => {}
        }

        if !correct {
            let final_correct = if correct_meaning.trim().is_empty() {
                raw.summary_meaning()
            } else {
                correct_meaning.to_string()
            };
            self.conn
                .execute(
                    "INSERT INTO error_logs (
                        word_id, word, source_mode, chosen_meaning, correct_meaning,
                        error_date, created_at, resolved
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
                    params![
                        word_id,
                        raw.word,
                        mode,
                        chosen_meaning,
                        final_correct,
                        today,
                        now,
                    ],
                )
                .map_err(|e| format!("Failed to insert error_logs: {e}"))?;

            self.conn
                .execute(
                    "UPDATE daily_stats SET error_count = error_count + 1 WHERE stat_date = ?1",
                    params![today],
                )
                .map_err(|e| e.to_string())?;
        }

        Ok(())
    }

    pub fn submit_review(&mut self, word_id: i64, rating: i32, today: &str) -> Result<(), String> {
        let rating = rating.clamp(1, 4);
        let correct = rating >= 2;
        let chosen = if correct { "" } else { "忘记（学习中标记）" };
        self.apply_fsrs_record(word_id, "study", rating, correct, chosen, "", today)?;
        self.cards_since_spot_check = self.cards_since_spot_check.saturating_add(1);
        Ok(())
    }

    pub fn submit_spot_check(
        &mut self,
        word_id: i64,
        correct: bool,
        chosen_meaning: &str,
        correct_meaning: &str,
        today: &str,
    ) -> Result<(), String> {
        let rating = if correct { 3 } else { 1 };
        self.apply_fsrs_record(
            word_id,
            "spot_check",
            rating,
            correct,
            chosen_meaning,
            correct_meaning,
            today,
        )
    }

    /// Generate a test STRICTLY from already learned words (`study_progress.reps > 0`).
    /// Distractor options are sampled from the full dictionary so questions always have 4-5 choices.
    pub fn generate_quiz(&self, mode: &str, count: usize) -> Result<(Vec<QuizQuestion>, i64), String> {
        let target_count = count.clamp(1, 30);
        let mut rng = rand::thread_rng();
        let settings = self.get_settings()?;

        let learned_ids: Vec<i64> = {
            let sql = if settings.wordlist_filter == "all" {
                "SELECT sp.word_id
                 FROM study_progress sp
                 INNER JOIN words w ON w.id = sp.word_id
                 WHERE sp.reps > 0
                 ORDER BY RANDOM()"
            } else {
                "SELECT sp.word_id
                 FROM study_progress sp
                 INNER JOIN word_wordlists ww ON ww.word_id = sp.word_id
                 WHERE sp.reps > 0 AND ww.wordlist = ?1
                 ORDER BY RANDOM()"
            };
            let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
            let out: Vec<i64> = if settings.wordlist_filter == "all" {
                stmt.query_map([], |r| r.get(0))
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .collect()
            } else {
                stmt.query_map(params![settings.wordlist_filter], |r| r.get(0))
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .collect()
            };
            out
        };

        let learned_count = learned_ids.len() as i64;
        if learned_ids.is_empty() {
            return Ok((Vec::new(), 0));
        }

        let mut chosen_ids: Vec<i64> = Vec::new();
        let mut used: HashSet<i64> = HashSet::new();

        // First pass: for multiple-choice mode prefer learned words with >= 2 atomic meanings
        if mode == "multiple" {
            for &id in &learned_ids {
                if chosen_ids.len() >= target_count {
                    break;
                }
                if let Ok(raw) = self.load_raw_word(id) {
                    if raw.atomic_meanings().len() >= 2 && used.insert(id) {
                        chosen_ids.push(id);
                    }
                }
            }
        }

        // Second pass: fill remaining slots STRICTLY from other learned words
        for &id in &learned_ids {
            if chosen_ids.len() >= target_count {
                break;
            }
            if used.insert(id) {
                chosen_ids.push(id);
            }
        }

        // Load a pool of random distractor rows in one query
        let distractor_pool: Vec<RawWordRow> = {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, wordlist, rank, word, phonetic,
                            pos_n, pos_v, pos_adj, pos_adv, pos_prep, pos_pron, pos_conj,
                            pos_aux, pos_art, pos_num, pos_interj, pos_part, pos_other,
                            en_brief,
                            en_n, en_v, en_adj, en_adv, en_prep, en_pron, en_conj,
                            en_aux, en_art, en_num, en_interj, en_part, en_other,
                            example_en, example_zh, domain_def, inflection, example_source
                     FROM words ORDER BY RANDOM() LIMIT 120",
                )
                .map_err(|e| e.to_string())?;
            let out: Vec<RawWordRow> = stmt
                .query_map([], Self::map_raw_word)
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            out
        };

        let mut questions: Vec<QuizQuestion> = Vec::new();
        for (q_idx, word_id) in chosen_ids.into_iter().enumerate() {
            let raw = self.load_raw_word(word_id)?;
            let atomics = raw.atomic_meanings();
            let want_multi = match mode {
                "multiple" => atomics.len() >= 2,
                "single" => false,
                _ => atomics.len() >= 2 && (q_idx % 2 == 1 || rng.gen_bool(0.45)),
            };

            let mut options: Vec<ChoiceOption> = Vec::new();
            let mut correct_ids: Vec<String> = Vec::new();
            let mut seen_texts: HashSet<String> = HashSet::new();

            let question_type = if want_multi {
                let take_n = atomics.len().min(3);
                for (i, (pos, txt)) in atomics.iter().take(take_n).enumerate() {
                    let opt_id = format!("q{q_idx}-c{i}");
                    seen_texts.insert(txt.to_lowercase());
                    correct_ids.push(opt_id.clone());
                    options.push(ChoiceOption {
                        id: opt_id,
                        pos: pos.clone(),
                        text: txt.clone(),
                    });
                }
                let mut d_idx = 0;
                for d in &distractor_pool {
                    if options.len() >= 5 {
                        break;
                    }
                    if d.id == raw.id {
                        continue;
                    }
                    let d_atomics = d.atomic_meanings();
                    if let Some((pos, txt)) = d_atomics.first() {
                        if seen_texts.insert(txt.to_lowercase()) {
                            options.push(ChoiceOption {
                                id: format!("q{q_idx}-d{d_idx}"),
                                pos: pos.clone(),
                                text: txt.clone(),
                            });
                            d_idx += 1;
                        }
                    }
                }
                "multiple".to_string()
            } else {
                let correct_text = raw.summary_meaning();
                let opt_id = format!("q{q_idx}-c0");
                seen_texts.insert(correct_text.to_lowercase());
                correct_ids.push(opt_id.clone());
                options.push(ChoiceOption {
                    id: opt_id,
                    pos: String::new(),
                    text: correct_text,
                });
                let mut d_idx = 0;
                for d in &distractor_pool {
                    if options.len() >= 4 {
                        break;
                    }
                    if d.id == raw.id {
                        continue;
                    }
                    let summary = d.summary_meaning();
                    if !summary.is_empty() && seen_texts.insert(summary.to_lowercase()) {
                        options.push(ChoiceOption {
                            id: format!("q{q_idx}-d{d_idx}"),
                            pos: String::new(),
                            text: summary,
                        });
                        d_idx += 1;
                    }
                }
                "single".to_string()
            };

            options.shuffle(&mut rng);
            questions.push(QuizQuestion {
                word_id: raw.id,
                word: raw.word.clone(),
                phonetic: raw.phonetic.clone(),
                wordlist: raw.wordlist.clone(),
                rank: raw.rank,
                question_type,
                options,
                correct_ids,
                correct_summary: raw.summary_meaning(),
                example_en: raw.example_en.clone(),
                example_zh: raw.example_zh.clone(),
            });
        }

        Ok((questions, learned_count))
    }

    pub fn submit_quiz(
        &self,
        answers: &[QuizAnswerInput],
        today: &str,
    ) -> Result<(usize, usize, Vec<QuizGradeItem>), String> {
        let mut results: Vec<QuizGradeItem> = Vec::new();
        let mut correct_count = 0usize;

        for ans in answers {
            let sel_set: HashSet<&String> = ans.selected_ids.iter().collect();
            let cor_set: HashSet<&String> = ans.correct_ids.iter().collect();
            let is_correct = !cor_set.is_empty() && sel_set == cor_set;
            if is_correct {
                correct_count += 1;
            }
            let raw = self.load_raw_word(ans.word_id)?;
            let rating = if is_correct { 3 } else { 1 };
            self.apply_fsrs_record(
                ans.word_id,
                "quiz",
                rating,
                is_correct,
                &ans.selected_text,
                &ans.correct_text,
                today,
            )?;
            let fallback_meaning = raw.summary_meaning();
            results.push(QuizGradeItem {
                word_id: ans.word_id,
                word: raw.word,
                correct: is_correct,
                chosen_meaning: ans.selected_text.clone(),
                correct_meaning: if ans.correct_text.is_empty() {
                    fallback_meaning
                } else {
                    ans.correct_text.clone()
                },
            });
        }

        Ok((correct_count, answers.len(), results))
    }

    pub fn list_errors(&self, include_resolved: bool, limit: i64) -> Result<Vec<ErrorLogItem>, String> {
        let sql = if include_resolved {
            "SELECT e.id, e.word_id, e.word, COALESCE(w.phonetic, ''), COALESCE(w.wordlist, ''),
                    COALESCE(w.rank, 0), e.source_mode, e.chosen_meaning, e.correct_meaning,
                    e.error_date, e.created_at, e.resolved
             FROM error_logs e
             LEFT JOIN words w ON w.id = e.word_id
             ORDER BY e.resolved ASC, e.created_at DESC
             LIMIT ?1"
        } else {
            "SELECT e.id, e.word_id, e.word, COALESCE(w.phonetic, ''), COALESCE(w.wordlist, ''),
                    COALESCE(w.rank, 0), e.source_mode, e.chosen_meaning, e.correct_meaning,
                    e.error_date, e.created_at, e.resolved
             FROM error_logs e
             LEFT JOIN words w ON w.id = e.word_id
             WHERE e.resolved = 0
             ORDER BY e.created_at DESC
             LIMIT ?1"
        };

        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let items: Vec<ErrorLogItem> = stmt
            .query_map(params![limit.clamp(1, 500)], |r| {
                Ok(ErrorLogItem {
                    id: r.get(0)?,
                    word_id: r.get(1)?,
                    word: r.get(2)?,
                    phonetic: r.get(3)?,
                    wordlist: r.get(4)?,
                    rank: r.get(5)?,
                    source_mode: r.get(6)?,
                    chosen_meaning: r.get(7)?,
                    correct_meaning: r.get(8)?,
                    error_date: r.get(9)?,
                    created_at: r.get(10)?,
                    resolved: r.get::<_, i64>(11)? != 0,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        Ok(items)
    }

    pub fn resolve_error(&self, error_id: i64, resolved: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE error_logs SET resolved = ?1 WHERE id = ?2",
                params![if resolved { 1 } else { 0 }, error_id],
            )
            .map_err(|e| format!("Failed to update error_logs: {e}"))?;
        Ok(())
    }

    pub fn search_words(
        &self,
        query: &str,
        wordlist: &str,
        limit: i64,
    ) -> Result<Vec<WordSearchItem>, String> {
        let q = query.trim();
        let like = format!("%{q}%");
        let lim = limit.clamp(1, 100);

        let sql = if q.is_empty() && wordlist == "all" {
            "SELECT w.id, w.wordlist, w.rank, w.word, w.phonetic,
                    w.pos_n, w.pos_v, w.pos_adj, w.pos_adv, w.pos_prep, w.pos_pron, w.pos_conj,
                    w.pos_aux, w.pos_art, w.pos_num, w.pos_interj, w.pos_part, w.pos_other,
                    w.en_brief,
                    w.en_n, w.en_v, w.en_adj, w.en_adv, w.en_prep, w.en_pron, w.en_conj,
                    w.en_aux, w.en_art, w.en_num, w.en_interj, w.en_part, w.en_other,
                    w.example_en, w.example_zh, w.domain_def, w.inflection, w.example_source,
                    COALESCE(p.state, 'new'), COALESCE(p.reps, 0), COALESCE(p.lapses, 0), COALESCE(p.stability, 0.0)
             FROM words w
             LEFT JOIN study_progress p ON p.word_id = w.id
             ORDER BY w.rank ASC, w.id ASC
             LIMIT ?1"
        } else if q.is_empty() {
            "SELECT w.id, w.wordlist, ww.rank, w.word, w.phonetic,
                    w.pos_n, w.pos_v, w.pos_adj, w.pos_adv, w.pos_prep, w.pos_pron, w.pos_conj,
                    w.pos_aux, w.pos_art, w.pos_num, w.pos_interj, w.pos_part, w.pos_other,
                    w.en_brief,
                    w.en_n, w.en_v, w.en_adj, w.en_adv, w.en_prep, w.en_pron, w.en_conj,
                    w.en_aux, w.en_art, w.en_num, w.en_interj, w.en_part, w.en_other,
                    w.example_en, w.example_zh, w.domain_def, w.inflection, w.example_source,
                    COALESCE(p.state, 'new'), COALESCE(p.reps, 0), COALESCE(p.lapses, 0), COALESCE(p.stability, 0.0)
             FROM word_wordlists ww
             INNER JOIN words w ON w.id = ww.word_id
             LEFT JOIN study_progress p ON p.word_id = w.id
             WHERE ww.wordlist = ?1
             ORDER BY ww.rank ASC, w.id ASC
             LIMIT ?2"
        } else if wordlist == "all" {
            "SELECT w.id, w.wordlist, w.rank, w.word, w.phonetic,
                    w.pos_n, w.pos_v, w.pos_adj, w.pos_adv, w.pos_prep, w.pos_pron, w.pos_conj,
                    w.pos_aux, w.pos_art, w.pos_num, w.pos_interj, w.pos_part, w.pos_other,
                    w.en_brief,
                    w.en_n, w.en_v, w.en_adj, w.en_adv, w.en_prep, w.en_pron, w.en_conj,
                    w.en_aux, w.en_art, w.en_num, w.en_interj, w.en_part, w.en_other,
                    w.example_en, w.example_zh, w.domain_def, w.inflection, w.example_source,
                    COALESCE(p.state, 'new'), COALESCE(p.reps, 0), COALESCE(p.lapses, 0), COALESCE(p.stability, 0.0)
             FROM words w
             LEFT JOIN study_progress p ON p.word_id = w.id
             WHERE w.word LIKE ?1 OR w.pos_n LIKE ?1 OR w.pos_v LIKE ?1 OR w.pos_adj LIKE ?1 OR w.pos_adv LIKE ?1
             ORDER BY CASE WHEN LOWER(w.word) = LOWER(?2) THEN 0 WHEN LOWER(w.word) LIKE LOWER(?3) THEN 1 ELSE 2 END, w.rank ASC
             LIMIT ?4"
        } else {
            "SELECT w.id, w.wordlist, ww.rank, w.word, w.phonetic,
                    w.pos_n, w.pos_v, w.pos_adj, w.pos_adv, w.pos_prep, w.pos_pron, w.pos_conj,
                    w.pos_aux, w.pos_art, w.pos_num, w.pos_interj, w.pos_part, w.pos_other,
                    w.en_brief,
                    w.en_n, w.en_v, w.en_adj, w.en_adv, w.en_prep, w.en_pron, w.en_conj,
                    w.en_aux, w.en_art, w.en_num, w.en_interj, w.en_part, w.en_other,
                    w.example_en, w.example_zh, w.domain_def, w.inflection, w.example_source,
                    COALESCE(p.state, 'new'), COALESCE(p.reps, 0), COALESCE(p.lapses, 0), COALESCE(p.stability, 0.0)
             FROM word_wordlists ww
             INNER JOIN words w ON w.id = ww.word_id
             LEFT JOIN study_progress p ON p.word_id = w.id
             WHERE ww.wordlist = ?1 AND (w.word LIKE ?2 OR w.pos_n LIKE ?2 OR w.pos_v LIKE ?2 OR w.pos_adj LIKE ?2 OR w.pos_adv LIKE ?2)
             ORDER BY CASE WHEN LOWER(w.word) = LOWER(?3) THEN 0 WHEN LOWER(w.word) LIKE LOWER(?4) THEN 1 ELSE 2 END, ww.rank ASC
             LIMIT ?5"
        };

        let prefix = format!("{q}%");
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<WordSearchItem> {
            let raw = Self::map_raw_word(r)?;
            Ok(WordSearchItem {
                id: raw.id,
                wordlist: raw.wordlist.clone(),
                rank: raw.rank,
                word: raw.word.clone(),
                phonetic: raw.phonetic.clone(),
                definitions: raw.to_definitions(),
                example_en: raw.example_en.clone(),
                example_zh: raw.example_zh.clone(),
                state: r.get(37)?,
                reps: r.get(38)?,
                lapses: r.get(39)?,
                stability: r.get(40)?,
            })
        };

        let rows: Vec<WordSearchItem> = if q.is_empty() && wordlist == "all" {
            stmt.query_map(params![lim], mapper)
                .map_err(|e| e.to_string())?
                .flatten()
                .collect()
        } else if q.is_empty() {
            stmt.query_map(params![wordlist, lim], mapper)
                .map_err(|e| e.to_string())?
                .flatten()
                .collect()
        } else if wordlist == "all" {
            stmt.query_map(params![like, q, prefix, lim], mapper)
                .map_err(|e| e.to_string())?
                .flatten()
                .collect()
        } else {
            stmt.query_map(params![wordlist, like, q, prefix, lim], mapper)
                .map_err(|e| e.to_string())?
                .flatten()
                .collect()
        };

        Ok(rows)
    }

    /// Strict CSV validation (all 36 required headers must exist) + transactional upsert.
    pub fn import_csv(&mut self, csv_text: &str) -> Result<CsvImportResult, String> {
        let cleaned = csv_text.strip_prefix('\u{feff}').unwrap_or(csv_text);
        if cleaned.trim().is_empty() {
            return Err("上传的 CSV 内容为空。".to_string());
        }

        let mut reader = csv::ReaderBuilder::new()
            .has_headers(true)
            .flexible(true)
            .from_reader(cleaned.as_bytes());

        let headers_rec = reader
            .headers()
            .map_err(|e| format!("无法解析 CSV 表头: {e}"))?
            .clone();

        let headers: Vec<String> = headers_rec
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let s = if i == 0 {
                    h.strip_prefix('\u{feff}').unwrap_or(h)
                } else {
                    h
                };
                s.trim().to_string()
            })
            .collect();

        let mut col_idx: HashMap<&str, usize> = HashMap::new();
        let mut missing: Vec<&str> = Vec::new();
        for req in REQUIRED_CSV_HEADERS {
            if let Some(pos) = headers.iter().position(|h| h == req) {
                col_idx.insert(req, pos);
            } else {
                missing.push(req);
            }
        }

        if !missing.is_empty() {
            return Err(format!(
                "CSV 表头不完整，缺少必需列（共 {} 项）：{}",
                missing.len(),
                missing.join("、")
            ));
        }

        let mut parsed_rows: Vec<[String; 36]> = Vec::new();
        for rec_res in reader.records() {
            let rec = rec_res.map_err(|e| format!("CSV 数据行解析失败: {e}"))?;
            let mut vals: [String; 36] = std::array::from_fn(|_| String::new());
            for (slot, req) in REQUIRED_CSV_HEADERS.iter().enumerate() {
                if let Some(&idx) = col_idx.get(req) {
                    vals[slot] = rec.get(idx).unwrap_or("").trim().to_string();
                }
            }
            if vals[2].is_empty() {
                continue;
            }
            parsed_rows.push(vals);
        }

        if parsed_rows.is_empty() {
            return Err("CSV 中未找到有效的单词记录。".to_string());
        }

        let now = now_sec();
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to begin SQLite transaction: {e}"))?;

        let mut inserted = 0i64;
        let mut updated = 0i64;

        {
            let mut check_stmt = tx
                .prepare("SELECT id FROM words WHERE word = ?1")
                .map_err(|e| e.to_string())?;
            let mut upsert_stmt = tx
                .prepare(
                    "INSERT INTO words (
                        wordlist, rank, word, phonetic,
                        pos_n, pos_v, pos_adj, pos_adv, pos_prep, pos_pron, pos_conj, pos_aux, pos_art, pos_num, pos_interj, pos_part, pos_other,
                        en_brief, en_n, en_v, en_adj, en_adv, en_prep, en_pron, en_conj, en_aux, en_art, en_num, en_interj, en_part, en_other,
                        example_en, example_zh, domain_def, inflection, example_source, updated_at
                    ) VALUES (
                        ?1, ?2, ?3, ?4,
                        ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                        ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31,
                        ?32, ?33, ?34, ?35, ?36, ?37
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
                        updated_at = excluded.updated_at",
                )
                .map_err(|e| e.to_string())?;

            let mut wl_upsert_stmt = tx
                .prepare(
                    "INSERT OR REPLACE INTO word_wordlists (word_id, wordlist, rank)
                     VALUES (?1, ?2, ?3)",
                )
                .map_err(|e| e.to_string())?;
            let mut wl_label_stmt = tx
                .prepare(
                    "UPDATE words
                     SET wordlist = COALESCE(
                         (SELECT GROUP_CONCAT(wordlist, ' · ')
                          FROM (SELECT wordlist FROM word_wordlists WHERE word_id = ?1 ORDER BY wordlist ASC)),
                         wordlist
                     )
                     WHERE id = ?1",
                )
                .map_err(|e| e.to_string())?;

            for row in &parsed_rows {
                let exists: Option<i64> = check_stmt
                    .query_row(params![&row[2]], |r| r.get(0))
                    .optional()
                    .map_err(|e| e.to_string())?;
                let rank = row[1].parse::<i64>().unwrap_or(9999);
                upsert_stmt
                    .execute(params![
                        &row[0], rank, &row[2], &row[3],
                        &row[4], &row[5], &row[6], &row[7], &row[8], &row[9], &row[10], &row[11], &row[12], &row[13], &row[14], &row[15], &row[16],
                        &row[17], &row[18], &row[19], &row[20], &row[21], &row[22], &row[23], &row[24], &row[25], &row[26], &row[27], &row[28], &row[29], &row[30],
                        &row[31], &row[32], &row[33], &row[34], &row[35], now,
                    ])
                    .map_err(|e| format!("写入单词 '{}' 失败: {e}", row[2]))?;
                let wid: i64 = match exists {
                    Some(id) => {
                        updated += 1;
                        id
                    }
                    None => {
                        inserted += 1;
                        check_stmt
                            .query_row(params![&row[2]], |r| r.get(0))
                            .map_err(|e| e.to_string())?
                    }
                };
                if !row[0].trim().is_empty() {
                    let _ = wl_upsert_stmt.execute(params![wid, row[0].trim(), rank]);
                    let _ = wl_label_stmt.execute(params![wid]);
                }
            }
        }

        tx.commit()
            .map_err(|e| format!("Failed to commit CSV import: {e}"))?;

        let total_words: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM words", [], |r| r.get(0))
            .unwrap_or(0);

        Ok(CsvImportResult {
            inserted,
            updated,
            total_processed: inserted + updated,
            total_words,
        })
    }

    /// Check configured reminder times and return due HH:MM entries (marking them sent for today).
    pub fn claim_due_reminders(
        &self,
        today: &str,
        now_hhmm: &str,
        weekday_sun0: u32,
    ) -> Result<(Vec<String>, bool, i64, i64), String> {
        let settings = self.get_settings()?;
        // 0 = Sunday, 6 = Saturday
        if settings.weekend_rest && (weekday_sun0 == 0 || weekday_sun0 == 6) {
            return Ok((Vec::new(), true, 0, settings.daily_goal));
        }

        let Ok(now_t) = NaiveTime::parse_from_str(now_hhmm, "%H:%M") else {
            return Ok((Vec::new(), false, 0, settings.daily_goal));
        };
        let now_mins = (now_t.hour() * 60 + now_t.minute()) as i32;

        let mut due_times = Vec::new();
        for t_str in &settings.reminder_times {
            let Ok(cfg_t) = NaiveTime::parse_from_str(t_str.trim(), "%H:%M") else {
                continue;
            };
            let cfg_mins = (cfg_t.hour() * 60 + cfg_t.minute()) as i32;
            let diff = now_mins - cfg_mins;
            if !(0..=15).contains(&diff) {
                continue;
            }

            let already: Option<i64> = self
                .conn
                .query_row(
                    "SELECT sent_at FROM reminder_history WHERE remind_date = ?1 AND remind_time = ?2",
                    params![today, t_str],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if already.is_none() {
                self.conn
                    .execute(
                        "INSERT OR IGNORE INTO reminder_history (remind_date, remind_time, sent_at)
                         VALUES (?1, ?2, ?3)",
                        params![today, t_str, now_sec()],
                    )
                    .map_err(|e| e.to_string())?;
                due_times.push(t_str.clone());
            }
        }

        let today_done: i64 = self
            .conn
            .query_row(
                "SELECT new_learned + reviewed FROM daily_stats WHERE stat_date = ?1",
                params![today],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or(0);

        Ok((due_times, false, today_done, settings.daily_goal))
    }

    // -------------------------------------------------------------------------
    // Random Review of Learned Words & Daily / Weekly / Monthly Progress Stats
    // -------------------------------------------------------------------------

    /// Pick a random already-learned word (`study_progress.reps > 0`).
    /// Avoids immediate repetition of `exclude_word_id` whenever more than 1 word has been learned.
    pub fn next_random_learned_word(
        &self,
        exclude_word_id: Option<i64>,
    ) -> Result<(Option<WordCard>, i64), String> {
        let settings = self.get_settings()?;
        let learned_count: i64 = if settings.wordlist_filter == "all" {
            self.conn
                .query_row(
                    "SELECT COUNT(*) FROM study_progress sp
                     INNER JOIN words w ON w.id = sp.word_id
                     WHERE sp.reps > 0",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0)
        } else {
            self.conn
                .query_row(
                    "SELECT COUNT(*) FROM study_progress sp
                     INNER JOIN word_wordlists ww ON ww.word_id = sp.word_id
                     WHERE sp.reps > 0 AND ww.wordlist = ?1",
                    params![settings.wordlist_filter],
                    |r| r.get(0),
                )
                .unwrap_or(0)
        };

        if learned_count == 0 {
            return Ok((None, 0));
        }

        let exclude_id = if learned_count > 1 {
            exclude_word_id.unwrap_or(-1)
        } else {
            -1
        };

        let picked_id: Option<i64> = if settings.wordlist_filter == "all" {
            self.conn
                .query_row(
                    "SELECT sp.word_id
                     FROM study_progress sp
                     INNER JOIN words w ON w.id = sp.word_id
                     WHERE sp.reps > 0 AND sp.word_id != ?1
                     ORDER BY RANDOM()
                     LIMIT 1",
                    params![exclude_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
        } else {
            self.conn
                .query_row(
                    "SELECT sp.word_id
                     FROM study_progress sp
                     INNER JOIN word_wordlists ww ON ww.word_id = sp.word_id
                     WHERE sp.reps > 0 AND ww.wordlist = ?1 AND sp.word_id != ?2
                     ORDER BY RANDOM()
                     LIMIT 1",
                    params![settings.wordlist_filter, exclude_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
        };

        match picked_id {
            Some(id) => {
                let card = self.build_word_card(id)?;
                Ok((Some(card), learned_count))
            }
            None => Ok((None, learned_count)),
        }
    }

    /// Record a completed card in Random Review mode so it counts toward daily/weekly/monthly progress.
    pub fn record_free_review(&self, word_id: i64, today: &str) -> Result<(), String> {
        let now = now_sec();
        let _ = self.conn.execute(
            "UPDATE study_progress SET last_review_at = ?1 WHERE word_id = ?2",
            params![now, word_id],
        );
        self.conn
            .execute(
                "INSERT INTO daily_stats (stat_date, new_learned, reviewed, spot_check_total, spot_check_correct, quiz_total, quiz_correct, error_count)
                 VALUES (?1, 0, 1, 0, 0, 0, 0, 0)
                 ON CONFLICT(stat_date) DO UPDATE SET reviewed = reviewed + 1",
                params![today],
            )
            .map_err(|e| format!("Failed to update daily_stats for review: {e}"))?;
        let _ = self.conn.execute(
            "INSERT INTO review_logs (word_id, mode, rating, correct, elapsed_days, scheduled_days, reviewed_at)
             VALUES (?1, 'free_review', 3, 1, 0.0, 0.0, ?2)",
            params![word_id, now],
        );
        Ok(())
    }

    fn shift_month_start(year: i32, month: u32, delta_months: i32) -> (i32, u32) {
        let total = year * 12 + (month as i32 - 1) + delta_months;
        let new_year = total.div_euclid(12);
        let new_month = (total.rem_euclid(12) + 1) as u32;
        (new_year, new_month)
    }

    fn weekday_zh(wd: chrono::Weekday) -> &'static str {
        match wd {
            chrono::Weekday::Mon => "周一",
            chrono::Weekday::Tue => "周二",
            chrono::Weekday::Wed => "周三",
            chrono::Weekday::Thu => "周四",
            chrono::Weekday::Fri => "周五",
            chrono::Weekday::Sat => "周六",
            chrono::Weekday::Sun => "周日",
        }
    }

    /// Aggregate daily / weekly / monthly study progress, review counts, test accuracy, and errors.
    pub fn get_progress_stats(&self, today: &str, period: &str) -> Result<ProgressStats, String> {
        let norm_period = match period {
            "week" => "week",
            "month" => "month",
            _ => "day",
        };
        let settings = self.get_settings()?;
        let daily_goal = settings.daily_goal.max(1);
        let today_date = NaiveDate::parse_from_str(today, "%Y-%m-%d")
            .unwrap_or_else(|_| Local::now().date_naive());

        // Build ordered time buckets & date range
        struct BucketDef {
            key: String,
            label: String,
            sub_label: String,
            start: NaiveDate,
            end: NaiveDate,
        }

        let mut defs: Vec<BucketDef> = Vec::new();
        match norm_period {
            "day" => {
                // Last 14 days
                for offset in (0..14).rev() {
                    let d = today_date - Duration::days(offset);
                    let key = d.format("%Y-%m-%d").to_string();
                    let label = d.format("%m-%d").to_string();
                    let sub_label = if offset == 0 {
                        "今天".to_string()
                    } else if offset == 1 {
                        "昨天".to_string()
                    } else {
                        Self::weekday_zh(d.weekday()).to_string()
                    };
                    defs.push(BucketDef {
                        key,
                        label,
                        sub_label,
                        start: d,
                        end: d,
                    });
                }
            }
            "week" => {
                // Last 8 Monday-to-Sunday weeks
                let days_from_mon = today_date.weekday().num_days_from_monday() as i64;
                let this_mon = today_date - Duration::days(days_from_mon);
                for w_back in (0..8).rev() {
                    let start = this_mon - Duration::days(w_back * 7);
                    let end = start + Duration::days(6);
                    let key = start.format("%Y-%m-%d").to_string();
                    let label = format!("{}-{}", start.format("%m/%d"), end.format("%m/%d"));
                    let sub_label = if w_back == 0 {
                        "本周".to_string()
                    } else if w_back == 1 {
                        "上周".to_string()
                    } else {
                        format!("{w_back}周前")
                    };
                    defs.push(BucketDef {
                        key,
                        label,
                        sub_label,
                        start,
                        end,
                    });
                }
            }
            _ => {
                // Last 6 calendar months
                for m_back in (0..6).rev() {
                    let (y, m) =
                        Self::shift_month_start(today_date.year(), today_date.month(), -m_back);
                    let start = NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(today_date);
                    let (ny, nm) = Self::shift_month_start(y, m, 1);
                    let next_start = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap_or(today_date);
                    let end = next_start - Duration::days(1);
                    let key = format!("{y:04}-{m:02}");
                    let label = format!("{m}月");
                    let sub_label = if m_back == 0 {
                        "本月".to_string()
                    } else if m_back == 1 {
                        "上月".to_string()
                    } else {
                        format!("{y}年")
                    };
                    defs.push(BucketDef {
                        key,
                        label,
                        sub_label,
                        start,
                        end,
                    });
                }
            }
        }

        let range_start = defs
            .first()
            .map(|d| d.start.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| today.to_string());
        let range_end = defs
            .last()
            .map(|d| d.end.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| today.to_string());

        // Fetch all daily_stats rows inside [range_start, range_end]
        #[derive(Default, Clone, Copy)]
        struct DayRow {
            new_learned: i64,
            reviewed: i64,
            spot_total: i64,
            spot_correct: i64,
            quiz_total: i64,
            quiz_correct: i64,
            error_count: i64,
        }

        let mut day_map: HashMap<String, DayRow> = HashMap::new();
        {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT stat_date, new_learned, reviewed, spot_check_total, spot_check_correct,
                            quiz_total, quiz_correct, error_count
                     FROM daily_stats
                     WHERE stat_date >= ?1 AND stat_date <= ?2",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![range_start, range_end], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        DayRow {
                            new_learned: r.get(1)?,
                            reviewed: r.get(2)?,
                            spot_total: r.get(3)?,
                            spot_correct: r.get(4)?,
                            quiz_total: r.get(5)?,
                            quiz_correct: r.get(6)?,
                            error_count: r.get(7)?,
                        },
                    ))
                })
                .map_err(|e| e.to_string())?;
            for item in rows.flatten() {
                day_map.insert(item.0, item.1);
            }
        }

        let mut total_new_learned = 0i64;
        let mut total_reviewed = 0i64;
        let mut total_errors = 0i64;
        let mut total_checks = 0i64;
        let mut total_correct = 0i64;
        let mut active_days = 0i64;
        let mut goal_met_days = 0i64;
        let mut buckets: Vec<ProgressBucket> = Vec::with_capacity(defs.len());

        for def in &defs {
            let mut b_new = 0i64;
            let mut b_rev = 0i64;
            let mut b_err = 0i64;
            let mut b_chk_tot = 0i64;
            let mut b_chk_ok = 0i64;
            let mut b_goal_days = 0i64;

            let mut cursor = def.start;
            while cursor <= def.end {
                let ds = cursor.format("%Y-%m-%d").to_string();
                if let Some(row) = day_map.get(&ds) {
                    let day_done = row.new_learned + row.reviewed;
                    b_new += row.new_learned;
                    b_rev += row.reviewed;
                    b_err += row.error_count;
                    b_chk_tot += row.spot_total + row.quiz_total;
                    b_chk_ok += row.spot_correct + row.quiz_correct;
                    if day_done > 0 || row.spot_total > 0 || row.quiz_total > 0 {
                        active_days += 1;
                    }
                    if day_done >= daily_goal {
                        goal_met_days += 1;
                        b_goal_days += 1;
                    }
                }
                cursor += Duration::days(1);
            }

            let b_studied = b_new + b_rev;
            let b_acc = if b_chk_tot > 0 {
                ((b_chk_ok as f64 / b_chk_tot as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };

            total_new_learned += b_new;
            total_reviewed += b_rev;
            total_errors += b_err;
            total_checks += b_chk_tot;
            total_correct += b_chk_ok;

            buckets.push(ProgressBucket {
                key: def.key.clone(),
                label: def.label.clone(),
                sub_label: def.sub_label.clone(),
                new_learned: b_new,
                reviewed: b_rev,
                total_studied: b_studied,
                error_count: b_err,
                checks_total: b_chk_tot,
                checks_correct: b_chk_ok,
                accuracy_percent: b_acc,
                goal_met: b_goal_days > 0,
            });
        }

        // Compute start epoch for recent error words in this period
        let start_epoch = defs
            .first()
            .and_then(|d| d.start.and_hms_opt(0, 0, 0))
            .map(|dt| dt.and_utc().timestamp() - 86_400)
            .unwrap_or(0);

        let recent_errors: Vec<ProgressErrorWord> = {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT e.word_id, e.word, COALESCE(w.phonetic, ''), COALESCE(w.wordlist, ''),
                            COALESCE(MAX(e.correct_meaning), ''), COUNT(*) AS wrong_count,
                            MAX(e.created_at) AS last_wrong_at, MIN(e.resolved) AS all_resolved
                     FROM error_logs e
                     LEFT JOIN words w ON w.id = e.word_id
                     WHERE e.created_at >= ?1
                     GROUP BY e.word_id
                     ORDER BY wrong_count DESC, last_wrong_at DESC
                     LIMIT 30",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![start_epoch], |r| {
                    Ok(ProgressErrorWord {
                        word_id: r.get(0)?,
                        word: r.get(1)?,
                        phonetic: r.get(2)?,
                        wordlist: r.get(3)?,
                        summary_meaning: r.get(4)?,
                        wrong_count: r.get(5)?,
                        last_wrong_at: r.get(6)?,
                        resolved: r.get::<_, i64>(7)? != 0,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.flatten().collect()
        };

        let total_words: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM words", [], |r| r.get(0))
            .unwrap_or(0);
        let learned_words: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM study_progress WHERE reps > 0", [], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        let mastered_words: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM study_progress WHERE state = 'review' AND stability >= 14.0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let unresolved_errors: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM error_logs WHERE resolved = 0", [], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        let streak_days = self.compute_streak_days(today);
        let total_studied = total_new_learned + total_reviewed;
        let accuracy_percent = if total_checks > 0 {
            ((total_correct as f64 / total_checks as f64) * 1000.0).round() / 10.0
        } else {
            0.0
        };

        Ok(ProgressStats {
            period: norm_period.to_string(),
            today: today.to_string(),
            range_start,
            range_end,
            daily_goal,
            total_new_learned,
            total_reviewed,
            total_studied,
            total_errors,
            total_checks,
            total_correct,
            accuracy_percent,
            active_days,
            goal_met_days,
            streak_days,
            total_words,
            learned_words,
            mastered_words,
            unresolved_errors,
            buckets,
            recent_errors,
        })
    }
}


#[cfg(test)]
mod multi_wordlist_tests {
    use super::*;

    #[test]
    fn duplicate_words_are_not_relearned_only_reviewed_and_tested() {
        let tmp = std::env::temp_dir().join(format!(
            "obox_wm_wl_test_{}_{}",
            std::process::id(),
            now_sec()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("assets")).unwrap();
        let seed_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/vocab_seed.db");
        fs::copy(&seed_src, tmp.join("assets/vocab_seed.db")).unwrap();

        let mut store = WordMemoryStore::open_at(&tmp).unwrap();

        // Pick a known shared word between NGSL 1.2 and TOEIC 核心词汇 (e.g. "account")
        let account_id: i64 = store
            .conn
            .query_row(
                "SELECT id FROM words WHERE LOWER(word) = 'account'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        let lists: Vec<String> = {
            let mut stmt = store
                .conn
                .prepare("SELECT wordlist FROM word_wordlists WHERE word_id = ?1 ORDER BY wordlist")
                .unwrap();
            stmt.query_map(params![account_id], |r| r.get(0))
                .unwrap()
                .flatten()
                .collect()
        };
        assert!(lists.contains(&"NGSL 1.2".to_string()));
        assert!(lists.contains(&"TOEIC 核心词汇".to_string()));

        // Learn "account" under NGSL 1.2
        store.mark_studied(account_id, "2026-12-27").unwrap();

        // Switch active wordlist to TOEIC 核心词汇
        let mut s = store.get_settings().unwrap();
        s.wordlist_filter = "TOEIC 核心词汇".to_string();
        store.update_settings(&s).unwrap();

        // 1) "account" MUST NOT appear among unlearned TOEIC words!
        let unlearned_has_account: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM word_wordlists ww
                 LEFT JOIN study_progress p ON p.word_id = ww.word_id
                 WHERE ww.wordlist = 'TOEIC 核心词汇' AND (p.word_id IS NULL OR p.reps = 0) AND ww.word_id = ?1",
                params![account_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unlearned_has_account, 0);

        // 2) "account" MUST appear in TOEIC Random Review!
        let (rev_card, learned_cnt) = store.next_random_learned_word(None).unwrap();
        assert_eq!(learned_cnt, 1);
        assert_eq!(rev_card.unwrap().id, account_id);

        // 3) "account" MUST appear in TOEIC Quiz!
        let (quiz_qs, quiz_learned) = store.generate_quiz("single", 10).unwrap();
        assert_eq!(quiz_learned, 1);
        assert_eq!(quiz_qs.len(), 1);
        assert_eq!(quiz_qs[0].word_id, account_id);

        let _ = fs::remove_dir_all(&tmp);
    }
}
