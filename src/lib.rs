mod db;
mod fsrs;

use db::{
    local_hhmm_str, local_today_str, local_weekday_num, parse_reminder_times_str, QuizAnswerInput,
    SettingsData, WordMemoryStore,
};
use obox_ext_sdk::{
    obox_export_extension, ExtensionContext, NetFetchOptions, OboxApi, ShowNotificationOptions,
};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

const EXT_ID: &str = "word-memory.chenzhi";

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

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        let is_unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn prune_audio_cache(cache_dir: &Path, max_files: usize) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("b64") {
                return None;
            }
            let modified = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((p, modified))
        })
        .collect();
    if files.len() <= max_files {
        return;
    }
    files.sort_by_key(|(_, t)| *t);
    let remove_count = files.len().saturating_sub(max_files);
    for (path, _) in files.into_iter().take(remove_count) {
        let _ = fs::remove_file(path);
    }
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

    if changed {
        let _ = store.update_settings(&cur);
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

    // 12. wordMemory.getSpeechAudio (Proxied pronunciation MP3 + local storage disk cache)
    let api_audio = obox.clone();
    let cache_dir_audio = audio_cache_dir.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.getSpeechAudio", move |args| {
                let p = args.first().cloned().unwrap_or_else(|| json!({}));
                let raw_text = str_arg(&p, "text")
                    .ok_or_else(|| "Missing text".to_string())?;
                let cleaned: String = raw_text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(400)
                    .collect();
                if cleaned.is_empty() {
                    return Ok(json!({ "ok": false, "error": "Empty text" }));
                }
                let accent = match str_arg(&p, "accent") {
                    Some("uk") | Some("gb") => "uk",
                    _ => "us",
                };
                let voice_type = if accent == "uk" { "1" } else { "2" };
                let cache_key = format!("{accent}_{:016x}.b64", fnv1a_64(cleaned.as_bytes()));
                let cache_path = cache_dir_audio.join(&cache_key);

                if let Ok(cached_b64) = fs::read_to_string(&cache_path) {
                    let trimmed = cached_b64.trim();
                    if trimmed.len() > 200 {
                        return Ok(json!({
                            "ok": true,
                            "dataUrl": format!("data:audio/mpeg;base64,{trimmed}"),
                            "cached": true
                        }));
                    }
                }

                let encoded = url_encode_component(&cleaned);
                let url = format!(
                    "https://dict.youdao.com/dictvoice?audio={encoded}&type={voice_type}"
                );
                let opts = NetFetchOptions {
                    method: Some("GET".to_string()),
                    timeout_ms: Some(7000),
                    response_type: Some("base64".to_string()),
                    max_redirects: Some(3),
                    ..Default::default()
                };
                match api_audio.net.fetch(&url, Some(&opts)) {
                    Ok(resp) => {
                        let ok = resp.get("ok").and_then(Value::as_bool).unwrap_or(false);
                        let status = resp.get("status").and_then(Value::as_i64).unwrap_or(0);
                        let body = resp
                            .get("body")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim();
                        if ok && (200..300).contains(&status) && body.len() > 200 {
                            if fs::create_dir_all(&cache_dir_audio).is_ok() {
                                let _ = fs::write(&cache_path, body);
                                prune_audio_cache(&cache_dir_audio, 400);
                            }
                            Ok(json!({
                                "ok": true,
                                "dataUrl": format!("data:audio/mpeg;base64,{body}"),
                                "cached": false
                            }))
                        } else {
                            Ok(json!({
                                "ok": false,
                                "error": format!("Audio fetch returned status {status}")
                            }))
                        }
                    }
                    Err(err) => Ok(json!({ "ok": false, "error": err })),
                }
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

    Ok(json!({
        "ok": true,
        "dbPath": db_path_str
    }))
}

fn deactivate_ext() {}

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

        let _ = fs::remove_dir_all(&tmp);
    }
}
