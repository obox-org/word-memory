mod db;
mod fsrs;
mod tts;

use db::{
    local_hhmm_str, local_today_str, local_weekday_num, parse_reminder_times_str, QuizAnswerInput,
    SettingsData, WordMemoryStore,
};
use obox_ext_sdk::{obox_export_extension, ExtensionContext, OboxApi, ShowNotificationOptions};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

const EXT_ID: &str = "word-memory.chenzhi";
const APP_ID: &str = "word-memory.app";

#[derive(Clone, Debug)]
struct NavigationIntent {
    seq: u64,
    tab: String,
    sub_tab: Option<String>,
    query: Option<String>,
}

struct NavigationState {
    next_seq: u64,
    latest: Option<NavigationIntent>,
}

impl NavigationState {
    fn new() -> Self {
        Self {
            next_seq: 0,
            latest: None,
        }
    }

    fn set_intent(
        &mut self,
        tab: &str,
        sub_tab: Option<String>,
        query: Option<String>,
    ) -> NavigationIntent {
        self.next_seq += 1;
        let intent = NavigationIntent {
            seq: self.next_seq,
            tab: tab.to_string(),
            sub_tab,
            query,
        };
        self.latest = Some(intent.clone());
        intent
    }

    fn get_if_newer(&self, last_seq: u64) -> Option<NavigationIntent> {
        self.latest
            .as_ref()
            .filter(|intent| intent.seq > last_seq)
            .cloned()
    }
}

fn normalize_nav_target(
    raw_tab: &str,
    raw_sub_tab: Option<&str>,
) -> (&'static str, Option<String>) {
    match raw_tab.trim().to_ascii_lowercase().as_str() {
        "review" => ("review", None),
        "quiz" | "test" => ("quiz", None),
        "progress" | "stats" => ("progress", None),
        "errors" | "mistakes" => ("lexicon", Some("errors".to_string())),
        "lexicon" | "words" | "vocab" => {
            let sub = match raw_sub_tab.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
                Some("errors") => Some("errors".to_string()),
                _ => Some("words".to_string()),
            };
            ("lexicon", sub)
        }
        _ => ("study", None),
    }
}

fn lock_store(
    shared: &Arc<Mutex<WordMemoryStore>>,
) -> Result<MutexGuard<'_, WordMemoryStore>, String> {
    shared
        .lock()
        .map_err(|_| "Word memory store mutex poisoned".to_string())
}

fn str_arg<'a>(payload: &'a Value, key: &str) -> Option<&'a str> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn value_as_i64(val: &Value) -> Option<i64> {
    val.as_i64()
        .or_else(|| val.as_f64().map(|f| f.round() as i64))
        .or_else(|| val.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

/// Sync extension settings configured in obox Settings > Extensions > Word Memory into SQLite.
fn sync_host_settings(obox: &OboxApi, store: &WordMemoryStore) {
    let Ok(mut cur) = store.get_settings() else {
        return;
    };
    let mut changed = false;

    if let Some(v) = obox.workspace.get_configuration("wordMemory.dailyGoal") {
        if let Some(n) = value_as_i64(&v) {
            let clamped = n.clamp(5, 500);
            if clamped != cur.daily_goal {
                cur.daily_goal = clamped;
                changed = true;
            }
        }
    }
    if let Some(v) = obox.workspace.get_configuration("wordMemory.dailyNewWords") {
        if let Some(n) = value_as_i64(&v) {
            let clamped = n.clamp(1, 300);
            if clamped != cur.daily_new_words {
                cur.daily_new_words = clamped;
                changed = true;
            }
        }
    }
    if let Some(v) = obox.workspace.get_configuration("wordMemory.wordlistFilter") {
        if let Some(s) = v.as_str() {
            let next = match s.trim() {
                "NGSL 1.2" => "NGSL 1.2".to_string(),
                "TSL 1.2" => "TSL 1.2".to_string(),
                "TOEIC 核心词汇" => "TOEIC 核心词汇".to_string(),
                _ => "all".to_string(),
            };
            if next != cur.wordlist_filter {
                cur.wordlist_filter = next;
                changed = true;
            }
        }
    }
    if let Some(v) = obox.workspace.get_configuration("wordMemory.errorReviewProbability") {
        if let Some(n) = value_as_i64(&v) {
            let clamped = n.clamp(0, 60);
            if clamped != cur.error_review_probability {
                cur.error_review_probability = clamped;
                changed = true;
            }
        }
    }
    if let Some(v) = obox.workspace.get_configuration("wordMemory.reminderTimes") {
        if let Some(raw) = v.as_str() {
            let parsed = parse_reminder_times_str(raw);
            if parsed != cur.reminder_times {
                cur.reminder_times = parsed;
                changed = true;
            }
        }
    }
    if let Some(v) = obox.workspace.get_configuration("wordMemory.weekendRest") {
        if let Some(b) = v.as_bool() {
            if b != cur.weekend_rest {
                cur.weekend_rest = b;
                changed = true;
            }
        }
    }

    if let Some(v) = obox.workspace.get_configuration("wordMemory.speechEngine") {
        if let Some(raw) = v.as_str() {
            let next = tts::normalize_engine_mode(raw);
            if next != cur.speech_engine {
                cur.speech_engine = next;
                changed = true;
            }
        }
    }

    if changed {
        let _ = store.update_settings(&cur);
    }

    // Keep the read-only speech engine status in obox Settings synchronized with auto-detection
    let engine_info = tts::build_engine_info(&cur.speech_engine);
    let current_status = obox
        .workspace
        .get_configuration("wordMemory.speechEngineStatus")
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    if current_status != engine_info.status_text {
        let _ = obox
            .workspace
            .update_configuration("wordMemory.speechEngineStatus", json!(engine_info.status_text));
    }
}

fn activate_ext(ctx: &mut ExtensionContext, obox: &OboxApi) -> Result<Value, String> {
    let base_dir = if !ctx.extension_path.trim().is_empty() {
        PathBuf::from(ctx.extension_path.trim())
    } else if !ctx.global_storage_path.trim().is_empty() {
        PathBuf::from(ctx.global_storage_path.trim())
    } else {
        std::env::temp_dir().join("obox-word-memory")
    };

    let initial_store = WordMemoryStore::open_at(&base_dir)?;
    sync_host_settings(obox, &initial_store);
    let db_path_str = initial_store.db_path.to_string_lossy().into_owned();
    let audio_cache_dir = base_dir.join(db::STORAGE_DIR_NAME).join("audio_cache");
    ctx.logger.info(&format!(
        "Word Memory Rust backend activated (sqlite: {db_path_str})"
    ));

    let shared = Arc::new(Mutex::new(initial_store));

    // 1. wordMemory.getDashboard
    let st = Arc::clone(&shared);
    let api_dash = obox.clone();
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.getDashboard", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let today = str_arg(&p, "today")
                .map(str::to_string)
                .unwrap_or_else(local_today_str);
            let guard = lock_store(&st)?;
            sync_host_settings(&api_dash, &guard);
            let stats = guard.get_dashboard(&today)?;
            Ok(json!({ "ok": true, "dashboard": stats }))
        }));

    // 2. wordMemory.nextCard
    let st = Arc::clone(&shared);
    let api_next = obox.clone();
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.nextCard", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let today = str_arg(&p, "today")
                .map(str::to_string)
                .unwrap_or_else(local_today_str);
            let refresh = p.get("refresh").and_then(Value::as_bool).unwrap_or(false);
            let exclude_id = p.get("excludeWordId").and_then(Value::as_i64);
            let mut guard = lock_store(&st)?;
            sync_host_settings(&api_next, &guard);
            let res = guard.next_card(&today, refresh, exclude_id)?;
            Ok(json!({ "ok": true, "data": res }))
        }));

    // 3. wordMemory.markStudied
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.markStudied", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let word_id = p
                .get("wordId")
                .and_then(Value::as_i64)
                .ok_or_else(|| "Missing wordId".to_string())?;
            let today = str_arg(&p, "today")
                .map(str::to_string)
                .unwrap_or_else(local_today_str);
            let mut guard = lock_store(&st)?;
            let card = guard.mark_studied(word_id, &today)?;
            let stats = guard.get_dashboard(&today)?;
            Ok(json!({ "ok": true, "card": card, "dashboard": stats }))
        }));

    // 4. wordMemory.getTodayHistory
    let st = Arc::clone(&shared);
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.getTodayHistory", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let today = str_arg(&p, "today")
                    .map(str::to_string)
                    .unwrap_or_else(local_today_str);
                let guard = lock_store(&st)?;
                let cards = guard.get_today_history(&today)?;
                Ok(json!({ "ok": true, "cards": cards }))
            }),
    );

    // 5. wordMemory.submitReview
    let st = Arc::clone(&shared);
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.submitReview", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let word_id = p
                    .get("wordId")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| "Missing wordId".to_string())?;
                let rating = p.get("rating").and_then(Value::as_i64).unwrap_or(3) as i32;
                let today = str_arg(&p, "today")
                    .map(str::to_string)
                    .unwrap_or_else(local_today_str);
                let mut guard = lock_store(&st)?;
                guard.submit_review(word_id, rating, &today)?;
                let stats = guard.get_dashboard(&today)?;
                Ok(json!({ "ok": true, "dashboard": stats }))
            }),
    );

    // 6. wordMemory.submitSpotCheck
    let st = Arc::clone(&shared);
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.submitSpotCheck", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let word_id = p
                    .get("wordId")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| "Missing wordId".to_string())?;
                let correct = p.get("correct").and_then(Value::as_bool).unwrap_or(false);
                let chosen = str_arg(&p, "chosenMeaning").unwrap_or("");
                let expected = str_arg(&p, "correctMeaning").unwrap_or("");
                let today = str_arg(&p, "today")
                    .map(str::to_string)
                    .unwrap_or_else(local_today_str);
                let mut guard = lock_store(&st)?;
                guard.submit_spot_check(word_id, correct, chosen, expected, &today)?;
                let stats = guard.get_dashboard(&today)?;
                Ok(json!({ "ok": true, "dashboard": stats }))
            }),
    );

    // 7. wordMemory.generateQuiz (STRICTLY learned words only)
    let st = Arc::clone(&shared);
    let api_quiz = obox.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.generateQuiz", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let mode = str_arg(&p, "mode").unwrap_or("mixed");
                let count = p.get("count").and_then(Value::as_u64).unwrap_or(10) as usize;
                let guard = lock_store(&st)?;
                sync_host_settings(&api_quiz, &guard);
                let (questions, learned_count) = guard.generate_quiz(mode, count)?;
                Ok(json!({
                    "ok": true,
                    "questions": questions,
                    "learnedCount": learned_count
                }))
            }),
    );

    // 8. wordMemory.submitQuiz
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.submitQuiz", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let today = str_arg(&p, "today")
                .map(str::to_string)
                .unwrap_or_else(local_today_str);
            let raw_answers = p
                .get("answers")
                .cloned()
                .ok_or_else(|| "Missing answers array".to_string())?;
            let answers: Vec<QuizAnswerInput> = serde_json::from_value(raw_answers)
                .map_err(|e| format!("Invalid answers payload: {e}"))?;
            let guard = lock_store(&st)?;
            let (correct_count, total_count, results) = guard.submit_quiz(&answers, &today)?;
            let stats = guard.get_dashboard(&today)?;
            Ok(json!({
                "ok": true,
                "correctCount": correct_count,
                "totalCount": total_count,
                "results": results,
                "dashboard": stats
            }))
        }));

    // 9. wordMemory.nextRandomLearnedWord (Random Review mode)
    let st = Arc::clone(&shared);
    let api_rev_rand = obox.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.nextRandomLearnedWord", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let exclude_id = p.get("excludeWordId").and_then(Value::as_i64);
                let guard = lock_store(&st)?;
                sync_host_settings(&api_rev_rand, &guard);
                let (word, learned_count) = guard.next_random_learned_word(exclude_id)?;
                Ok(json!({
                    "ok": true,
                    "word": word,
                    "learnedCount": learned_count
                }))
            }),
    );

    // 10. wordMemory.recordFreeReview
    let st = Arc::clone(&shared);
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.recordFreeReview", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let word_id = p
                    .get("wordId")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| "Missing wordId".to_string())?;
                let today = str_arg(&p, "today")
                    .map(str::to_string)
                    .unwrap_or_else(local_today_str);
                let guard = lock_store(&st)?;
                guard.record_free_review(word_id, &today)?;
                let stats = guard.get_dashboard(&today)?;
                Ok(json!({ "ok": true, "dashboard": stats }))
            }),
    );

    // 11. wordMemory.getProgressStats (Daily / Weekly / Monthly progress & error analytics)
    let st = Arc::clone(&shared);
    let api_prog = obox.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.getProgressStats", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let today = str_arg(&p, "today")
                    .map(str::to_string)
                    .unwrap_or_else(local_today_str);
                let period = str_arg(&p, "period").unwrap_or("day");
                let guard = lock_store(&st)?;
                sync_host_settings(&api_prog, &guard);
                let progress = guard.get_progress_stats(&today, period)?;
                Ok(json!({ "ok": true, "progress": progress }))
            }),
    );

    // 12. wordMemory.getSpeechAudio (100% Offline 2+1 Local Speech Engine: OS TTS + IPA Formant Synth)
    let st = Arc::clone(&shared);
    let api_audio = obox.clone();
    let cache_dir_audio = audio_cache_dir.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.getSpeechAudio", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let raw_text = str_arg(&p, "text").ok_or_else(|| "Missing text".to_string())?;
                let phonetic = str_arg(&p, "phonetic");
                let accent = match str_arg(&p, "accent") {
                    Some("uk") | Some("gb") => "uk",
                    _ => "us",
                };
                let guard = lock_store(&st)?;
                sync_host_settings(&api_audio, &guard);
                let settings = guard.get_settings()?;
                let mode = str_arg(&p, "mode")
                    .map(tts::normalize_engine_mode)
                    .unwrap_or(settings.speech_engine);

                let play_native = p
                    .get("playNative")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                match tts::synthesize_local_speech(
                    raw_text,
                    phonetic,
                    accent,
                    &mode,
                    &cache_dir_audio,
                    |w| guard.lookup_word_phonetic(w),
                ) {
                    Ok(audio) => {
                        let duration_ms = tts::wav_duration_ms(&audio.wav_bytes);
                        let probe = tts::detect_os_tts();
                        let played_natively =
                            play_native && tts::play_wav_natively(&audio.wav_bytes);
                        if played_natively {
                            Ok(json!({
                                "ok": true,
                                "playedNatively": true,
                                "durationMs": duration_ms,
                                "engine": audio.engine,
                                "engineLabel": audio.engine_label,
                                "fallbackUsed": audio.fallback_used,
                                "cached": audio.cached,
                                "osTtsAvailable": probe.available
                            }))
                        } else {
                            let b64 = tts::encode_base64(&audio.wav_bytes);
                            Ok(json!({
                                "ok": true,
                                "playedNatively": false,
                                "durationMs": duration_ms,
                                "dataUrl": format!("data:audio/wav;base64,{b64}"),
                                "engine": audio.engine,
                                "engineLabel": audio.engine_label,
                                "fallbackUsed": audio.fallback_used,
                                "cached": audio.cached,
                                "osTtsAvailable": probe.available
                            }))
                        }
                    }
                    Err(err) => Ok(json!({ "ok": false, "error": err })),
                }
            }),
    );

    // 12a. wordMemory.stopSpeech (Stop any active native OS audio playback)
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.stopSpeech", move |_args| {
                tts::stop_native_playback();
                Ok(json!({ "ok": true }))
            }),
    );

    // 12b. wordMemory.getSpeechEngineInfo (Auto-detection status for Scheme 2 + active engine)
    let st = Arc::clone(&shared);
    let api_eng = obox.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.getSpeechEngineInfo", move |_args| {
                let guard = lock_store(&st)?;
                sync_host_settings(&api_eng, &guard);
                let settings = guard.get_settings()?;
                let info = tts::build_engine_info(&settings.speech_engine);
                Ok(json!({ "ok": true, "info": info }))
            }),
    );

    // 13. wordMemory.getSettings
    let st = Arc::clone(&shared);
    let api_get_set = obox.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.getSettings", move |_args| {
                let guard = lock_store(&st)?;
                sync_host_settings(&api_get_set, &guard);
                let settings = guard.get_settings()?;
                Ok(json!({ "ok": true, "settings": settings }))
            }),
    );

    // 14. wordMemory.updateSettings
    let st = Arc::clone(&shared);
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.updateSettings", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let settings: SettingsData = serde_json::from_value(p)
                    .map_err(|e| format!("Invalid settings payload: {e}"))?;
                let guard = lock_store(&st)?;
                let saved = guard.update_settings(&settings)?;
                Ok(json!({ "ok": true, "settings": saved }))
            }),
    );

    // 15. wordMemory.listErrors
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.listErrors", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let include_resolved = p
                .get("includeResolved")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(100);
            let guard = lock_store(&st)?;
            let items = guard.list_errors(include_resolved, limit)?;
            Ok(json!({ "ok": true, "items": items }))
        }));

    // 16. wordMemory.resolveError
    let st = Arc::clone(&shared);
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.resolveError", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let id = p
                    .get("id")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| "Missing error id".to_string())?;
                let resolved = p.get("resolved").and_then(Value::as_bool).unwrap_or(true);
                let guard = lock_store(&st)?;
                guard.resolve_error(id, resolved)?;
                Ok(json!({ "ok": true }))
            }),
    );

    // 17. wordMemory.searchWords
    let st = Arc::clone(&shared);
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.searchWords", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let query = str_arg(&p, "query").unwrap_or("");
                let wordlist = str_arg(&p, "wordlist").unwrap_or("all");
                let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(50);
                let guard = lock_store(&st)?;
                let items = guard.search_words(query, wordlist, limit)?;
                let total = items.len();
                Ok(json!({ "ok": true, "items": items, "total": total }))
            }),
    );

    // 18. wordMemory.importCsv
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.importCsv", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let csv_text = p
                .get("csvText")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing csvText".to_string())?;
            let mut guard = lock_store(&st)?;
            let summary = guard.import_csv(csv_text)?;
            let stats = guard.get_dashboard(&local_today_str())?;
            Ok(json!({ "ok": true, "summary": summary, "dashboard": stats }))
        }));

    // 19. wordMemory.checkDueReminders (obox native desktop notification)
    let st = Arc::clone(&shared);
    let api_check = obox.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.checkDueReminders", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let today = str_arg(&p, "today")
                    .map(str::to_string)
                    .unwrap_or_else(local_today_str);
                let now_time = str_arg(&p, "nowTime")
                    .map(str::to_string)
                    .unwrap_or_else(local_hhmm_str);
                let weekday = p
                    .get("weekday")
                    .and_then(Value::as_u64)
                    .map(|n| n as u32)
                    .unwrap_or_else(local_weekday_num);

                let (due_times, skipped_weekend, today_done, daily_goal) = {
                    let guard = lock_store(&st)?;
                    sync_host_settings(&api_check, &guard);
                    guard.claim_due_reminders(&today, &now_time, weekday)?
                };

                let mut triggered = 0u32;
                for remind_time in &due_times {
                    let body = if today_done >= daily_goal {
                        format!(
                            "今日已完成 {today_done}/{daily_goal} 词，可以随机复习或进行 10 词测试巩固记忆。"
                        )
                    } else {
                        let remain = daily_goal - today_done;
                        format!(
                            "今日已学 {today_done}/{daily_goal} 词，还差 {remain} 词达成每日目标，趁现在背一组吧！"
                        )
                    };
                    let opts = ShowNotificationOptions {
                        id: Some(format!("word-memory-remind:{today}@{remind_time}")),
                        title: Some("单词记忆 · 学习提醒".to_string()),
                        subtitle: Some(format!("{today} {remind_time}")),
                        body: Some(body),
                        tone: Some("info".to_string()),
                        icon: Some("BookOpen".to_string()),
                        duration_ms: Some(12_000),
                        source: Some(EXT_ID.to_string()),
                        ..Default::default()
                    };
                    let _ = api_check.window.show_notification(&opts);
                    triggered += 1;
                }

                Ok(json!({
                    "ok": true,
                    "triggered": triggered,
                    "skippedWeekend": skipped_weekend,
                    "times": due_times
                }))
            }),
    );

    // 20. wordMemory.triggerTestReminder
    let st = Arc::clone(&shared);
    let api_test = obox.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.triggerTestReminder", move |_args| {
                let today = local_today_str();
                let stats = {
                    let guard = lock_store(&st)?;
                    sync_host_settings(&api_test, &guard);
                    guard.get_dashboard(&today)?
                };
                let opts = ShowNotificationOptions {
                    id: Some(format!("word-memory-test:{}", db::now_sec())),
                    title: Some("单词记忆 · 测试提醒".to_string()),
                    subtitle: Some(format!(
                        "今日进度 {}/{}",
                        stats.today_total_done, stats.settings.daily_goal
                    )),
                    body: Some("定时提醒工作正常，坚持每日背词巩固记忆！".to_string()),
                    tone: Some("info".to_string()),
                    icon: Some("BookOpen".to_string()),
                    duration_ms: Some(8_000),
                    source: Some(EXT_ID.to_string()),
                    ..Default::default()
                };
                let _ = api_test.window.show_notification(&opts);
                Ok(json!({ "ok": true }))
            }),
    );

    // Navigation deep-link commands (`obox://word-memory.chenzhi/{command}`)
    let nav_state = Arc::new(Mutex::new(NavigationState::new()));

    let nav_routes: [(&str, &str, Option<&str>); 6] = [
        ("study", "study", None),
        ("review", "review", None),
        ("quiz", "quiz", None),
        ("progress", "progress", None),
        ("lexicon", "lexicon", Some("words")),
        ("errors", "lexicon", Some("errors")),
    ];

    for (cmd_name, default_tab, default_sub) in nav_routes {
        let nav_ref = Arc::clone(&nav_state);
        let api_nav = obox.clone();
        ctx.subscriptions.push(
            obox.commands.register_command(cmd_name, move |args| {
                let payload = args.first().cloned().unwrap_or(Value::Null);
                let query = str_arg(&payload, "q")
                    .or_else(|| str_arg(&payload, "query"))
                    .or_else(|| str_arg(&payload, "word"))
                    .map(|s| s.chars().take(120).collect::<String>());
                let sub_tab = if default_tab == "lexicon" {
                    if let Some(explicit_sub) = str_arg(&payload, "subTab").or_else(|| str_arg(&payload, "sub_tab")) {
                        if explicit_sub.eq_ignore_ascii_case("errors") {
                            Some("errors".to_string())
                        } else {
                            Some("words".to_string())
                        }
                    } else if query.is_some() {
                        Some("words".to_string())
                    } else {
                        default_sub.map(|s| s.to_string())
                    }
                } else {
                    default_sub.map(|s| s.to_string())
                };
                let intent = {
                    let mut guard = nav_ref
                        .lock()
                        .map_err(|_| "Navigation state mutex poisoned".to_string())?;
                    guard.set_intent(default_tab, sub_tab, query)
                };
                api_nav.apps.open(APP_ID, None);
                Ok(json!({
                    "ok": true,
                    "seq": intent.seq,
                    "tab": intent.tab,
                    "subTab": intent.sub_tab,
                    "query": intent.query
                }))
            }),
        );
    }

    // Generic `open` command (`obox://word-memory.chenzhi/open?tab=...`)
    let nav_open = Arc::clone(&nav_state);
    let api_open = obox.clone();
    ctx.subscriptions.push(
        obox.commands.register_command("open", move |args| {
            let payload = args.first().cloned().unwrap_or(Value::Null);
            let raw_tab = str_arg(&payload, "tab").unwrap_or("study");
            let raw_sub = str_arg(&payload, "subTab").or_else(|| str_arg(&payload, "sub_tab"));
            let query = str_arg(&payload, "q")
                .or_else(|| str_arg(&payload, "query"))
                .or_else(|| str_arg(&payload, "word"))
                .map(|s| s.chars().take(120).collect::<String>());
            let (tab, mut sub_tab) = normalize_nav_target(raw_tab, raw_sub);
            if tab == "lexicon" && query.is_some() && raw_sub.is_none() {
                sub_tab = Some("words".to_string());
            }
            let intent = {
                let mut guard = nav_open
                    .lock()
                    .map_err(|_| "Navigation state mutex poisoned".to_string())?;
                guard.set_intent(tab, sub_tab, query)
            };
            api_open.apps.open(APP_ID, None);
            Ok(json!({
                "ok": true,
                "seq": intent.seq,
                "tab": intent.tab,
                "subTab": intent.sub_tab,
                "query": intent.query
            }))
        }),
    );

    // Micro-frontend queries latest pending navigation intent (`lastSeq`)
    let nav_poll = Arc::clone(&nav_state);
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.getNavigationIntent", move |args| {
                let payload = args.first().cloned().unwrap_or(Value::Null);
                let last_seq = payload
                    .get("lastSeq")
                    .and_then(value_as_i64)
                    .map(|n| n.max(0) as u64)
                    .unwrap_or(0);
                let guard = nav_poll
                    .lock()
                    .map_err(|_| "Navigation state mutex poisoned".to_string())?;
                if let Some(intent) = guard.get_if_newer(last_seq) {
                    Ok(json!({
                        "ok": true,
                        "intent": {
                            "seq": intent.seq,
                            "tab": intent.tab,
                            "subTab": intent.sub_tab,
                            "query": intent.query
                        }
                    }))
                } else {
                    Ok(json!({
                        "ok": true,
                        "intent": Value::Null
                    }))
                }
            }),
    );

    Ok(json!({
        "ok": true,
        "dbPath": db_path_str
    }))
}

fn deactivate_ext() {
    tts::stop_native_playback();
}

obox_export_extension!(activate_ext, deactivate_ext);

#[cfg(test)]
mod tests {
    use super::db::{WordMemoryStore, REQUIRED_CSV_HEADERS};
    use super::fsrs::{schedule, FsrsState};
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn fsrs_intervals_progress_scientifically() {
        let s0 = FsrsState {
            state: "new".to_string(),
            stability: 0.0,
            difficulty: 0.0,
            reps: 0,
            lapses: 0,
        };
        let o1 = schedule(&s0, 3, 0.0);
        assert!(o1.scheduled_days >= 1.0 && o1.stability > 0.0);
        let s1 = FsrsState {
            state: o1.state.clone(),
            stability: o1.stability,
            difficulty: o1.difficulty,
            reps: o1.reps,
            lapses: o1.lapses,
        };
        let o2 = schedule(&s1, 3, o1.scheduled_days);
        assert!(o2.scheduled_days > o1.scheduled_days);
        let s2 = FsrsState {
            state: o2.state.clone(),
            stability: o2.stability,
            difficulty: o2.difficulty,
            reps: o2.reps,
            lapses: o2.lapses,
        };
        let o3 = schedule(&s2, 1, o2.scheduled_days);
        assert!(o3.scheduled_days <= o2.scheduled_days);
        assert_eq!(o3.lapses, 1);
    }

    #[test]
    fn sqlite_seed_learned_quiz_random_review_and_progress_work() {
        let tmp = std::env::temp_dir().join(format!(
            "obox-wm-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::create_dir_all(tmp.join("assets"));
        let seed_src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/vocab_seed.db");
        if seed_src.exists() {
            fs::copy(&seed_src, tmp.join("assets/vocab_seed.db")).expect("copy seed db");
        } else {
            return;
        }

        let mut store = WordMemoryStore::open_at(&tmp).expect("open store");
        let today = "2026-12-27";

        // 1. Quiz strictly returns 0 questions when no words are learned yet
        let (empty_q, empty_learned) = store.generate_quiz("mixed", 10).expect("empty quiz");
        assert_eq!(empty_learned, 0);
        assert!(empty_q.is_empty());

        // 2. Random review returns None when no words are learned yet
        let (no_rev, no_cnt) = store.next_random_learned_word(None).expect("empty review");
        assert_eq!(no_cnt, 0);
        assert!(no_rev.is_none());

        // 3. Study 5 words
        let mut learned_ids = Vec::new();
        for _ in 0..5 {
            let next = store.next_card(today, false, None).expect("next_card");
            if !next.is_spot_check {
                store.mark_studied(next.card.id, today).expect("mark_studied");
                learned_ids.push(next.card.id);
            }
        }
        assert!(!learned_ids.is_empty());

        // 4. Quiz now strictly tests ONLY learned words
        let (quiz_qs, learned_cnt) = store.generate_quiz("mixed", 10).expect("learned quiz");
        assert_eq!(learned_cnt as usize, learned_ids.len());
        assert_eq!(quiz_qs.len(), learned_ids.len());
        for q in &quiz_qs {
            assert!(learned_ids.contains(&q.word_id));
        }

        // 5. Random learned review + free review logging
        let (rev_word, rev_cnt) = store.next_random_learned_word(None).expect("rand review");
        assert_eq!(rev_cnt as usize, learned_ids.len());
        let rw = rev_word.expect("should return a learned word");
        assert!(learned_ids.contains(&rw.id));
        store.record_free_review(rw.id, today).expect("record free review");

        // 6. Spot check error gets counted in daily/weekly/monthly progress stats
        store
            .submit_spot_check(rw.id, false, "错误释义", "正确释义", today)
            .expect("spot check wrong");

        for period in ["day", "week", "month"] {
            let prog = store
                .get_progress_stats(today, period)
                .expect("progress stats");
            assert_eq!(prog.period, period);
            assert!(prog.total_new_learned >= 1);
            assert!(prog.total_reviewed >= 1);
            assert!(prog.total_errors >= 1);
            assert!(!prog.buckets.is_empty());
            assert!(!prog.recent_errors.is_empty());
        }

        // 7. Strict CSV validation still rejects missing columns
        assert!(store.import_csv("单词,音标
test,tɛst
").is_err());
        let header_line = REQUIRED_CSV_HEADERS.join(",");
        assert_eq!(REQUIRED_CSV_HEADERS.len(), 36);
        assert!(header_line.contains("词表"));

        // 8. Local offline IPA speech synthesizer produces valid RIFF PCM16 WAV for words & sentences
        let word_wav = super::tts::synthesize_ipa_wav("apple", Some("ˈæp.əl"), "us", |w| {
            store.lookup_word_phonetic(w)
        });
        assert!(super::tts::is_valid_wav(&word_wav));
        assert!(word_wav.len() > 4000);
        let sent_wav = super::tts::synthesize_ipa_wav(
            "She keeps a parrot as a pet.",
            None,
            "uk",
            |w| store.lookup_word_phonetic(w),
        );
        assert!(super::tts::is_valid_wav(&sent_wav));
        assert!(sent_wav.len() > 10000);
        let b64 = super::tts::encode_base64(&word_wav[..44]);
        assert!(b64.starts_with("UklGR")); // "RIFF" in base64
        let eng_info = super::tts::build_engine_info("auto");
        assert!(!eng_info.status_text.is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn protocol_navigation_state_tracks_sequence_and_targets() {
        let mut nav = super::NavigationState::new();
        assert!(nav.get_if_newer(0).is_none());

        let i1 = nav.set_intent("study", None, None);
        assert_eq!(i1.seq, 1);
        assert_eq!(i1.tab, "study");
        assert!(nav.get_if_newer(0).is_some());
        assert!(nav.get_if_newer(1).is_none());

        let (tab, sub) = super::normalize_nav_target("errors", None);
        assert_eq!(tab, "lexicon");
        assert_eq!(sub.as_deref(), Some("errors"));

        let i2 = nav.set_intent("lexicon", Some("words".to_string()), Some("abandon".to_string()));
        assert_eq!(i2.seq, 2);
        let fetched = nav.get_if_newer(1).expect("should return newer intent");
        assert_eq!(fetched.seq, 2);
        assert_eq!(fetched.query.as_deref(), Some("abandon"));
    }
}
