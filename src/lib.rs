mod db;
mod fsrs;

use db::{
    local_hhmm_str, local_today_str, local_weekday_num, parse_reminder_times_str, QuizAnswerInput,
    SettingsData, WordMemoryStore,
};
use obox_ext_sdk::{
    obox_export_extension, ExtensionContext, OboxApi, ShowNotificationOptions,
};
use serde_json::{json, Value};
use std::path::PathBuf;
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

    if let Some(v) = obox
        .workspace
        .get_configuration("wordMemory.errorReviewProbability")
    {
        if let Some(n) = value_as_i64(&v) {
            let clamped = n.clamp(0, 60);
            if clamped != cur.error_review_probability {
                cur.error_review_probability = clamped;
                changed = true;
            }
        }
    }

    if let Some(v) = obox.workspace.get_configuration("wordMemory.reminderTimes") {
        let parsed = if let Some(s) = v.as_str() {
            Some(parse_reminder_times_str(s))
        } else if let Ok(arr) = serde_json::from_value::<Vec<String>>(v.clone()) {
            Some(parse_reminder_times_str(&arr.join(",")))
        } else {
            None
        };
        if let Some(times) = parsed {
            if times != cur.reminder_times {
                cur.reminder_times = times;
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
            let force_refresh = p.get("refresh").and_then(Value::as_bool).unwrap_or(false);
            let exclude_id = p.get("excludeWordId").and_then(Value::as_i64);
            let mut guard = lock_store(&st)?;
            sync_host_settings(&api_next, &guard);
            let next = guard.next_card(&today, force_refresh, exclude_id)?;
            Ok(json!({ "ok": true, "data": next }))
        }));

    // 3. wordMemory.markStudied (called when advancing via Next during learning)
    let st = Arc::clone(&shared);
    let api_mark = obox.clone();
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
            sync_host_settings(&api_mark, &guard);
            let card = guard.mark_studied(word_id, &today)?;
            let dashboard = guard.get_dashboard(&today)?;
            Ok(json!({ "ok": true, "card": card, "dashboard": dashboard }))
        }));

    // 4. wordMemory.getTodayHistory (for Previous-card recall)
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.getTodayHistory", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let today = str_arg(&p, "today")
                .map(str::to_string)
                .unwrap_or_else(local_today_str);
            let guard = lock_store(&st)?;
            let history = guard.get_today_history(&today)?;
            Ok(json!({ "ok": true, "history": history }))
        }));

    // 5. wordMemory.submitReview (kept for backwards compatibility)
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.submitReview", move |args| {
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
            let dashboard = guard.get_dashboard(&today)?;
            Ok(json!({ "ok": true, "dashboard": dashboard }))
        }));

    // 6. wordMemory.submitSpotCheck (random test inside study judges memory via FSRS-5)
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
                let chosen = p
                    .get("chosenMeaning")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let expected = p
                    .get("correctMeaning")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let today = str_arg(&p, "today")
                    .map(str::to_string)
                    .unwrap_or_else(local_today_str);
                let mut guard = lock_store(&st)?;
                guard.submit_spot_check(word_id, correct, chosen, expected, &today)?;
                let dashboard = guard.get_dashboard(&today)?;
                Ok(json!({ "ok": true, "dashboard": dashboard }))
            }),
    );

    // 7. wordMemory.generateQuiz
    let st = Arc::clone(&shared);
    let api_quiz = obox.clone();
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.generateQuiz", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let mode = str_arg(&p, "mode").unwrap_or("mixed");
            let count = p.get("count").and_then(Value::as_u64).unwrap_or(10) as usize;
            let guard = lock_store(&st)?;
            sync_host_settings(&api_quiz, &guard);
            let questions = guard.generate_quiz(mode, count)?;
            Ok(json!({ "ok": true, "questions": questions }))
        }));

    // 8. wordMemory.submitQuiz
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.submitQuiz", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let today = str_arg(&p, "today")
                .map(str::to_string)
                .unwrap_or_else(local_today_str);
            let answers_val = p.get("answers").cloned().unwrap_or_else(|| json!([]));
            let answers: Vec<QuizAnswerInput> = serde_json::from_value(answers_val)
                .map_err(|e| format!("Invalid quiz answers payload: {e}"))?;
            let guard = lock_store(&st)?;
            let (correct_count, total_count, results) = guard.submit_quiz(&answers, &today)?;
            let dashboard = guard.get_dashboard(&today)?;
            Ok(json!({
                "ok": true,
                "correctCount": correct_count,
                "totalCount": total_count,
                "results": results,
                "dashboard": dashboard
            }))
        }));

    // 9. wordMemory.listErrors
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
            let errors = guard.list_errors(include_resolved, limit)?;
            Ok(json!({ "ok": true, "errors": errors }))
        }));

    // 10. wordMemory.resolveError
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.resolveError", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let id = p
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| "Missing error id".to_string())?;
            let resolved = p.get("resolved").and_then(Value::as_bool).unwrap_or(true);
            let guard = lock_store(&st)?;
            guard.resolve_error(id, resolved)?;
            Ok(json!({ "ok": true }))
        }));

    // 11. wordMemory.searchWords
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.searchWords", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let query = p.get("query").and_then(Value::as_str).unwrap_or("");
            let wordlist = str_arg(&p, "wordlist").unwrap_or("all");
            let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(50);
            let guard = lock_store(&st)?;
            let words = guard.search_words(query, wordlist, limit)?;
            Ok(json!({ "ok": true, "words": words }))
        }));

    // 12. wordMemory.getSettings
    let st = Arc::clone(&shared);
    let api_get_set = obox.clone();
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.getSettings", move |_args| {
            let guard = lock_store(&st)?;
            sync_host_settings(&api_get_set, &guard);
            let settings = guard.get_settings()?;
            Ok(json!({ "ok": true, "settings": settings }))
        }));

    // 13. wordMemory.updateSettings
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.updateSettings", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let current = {
                let guard = lock_store(&st)?;
                guard.get_settings()?
            };
            let next_settings = SettingsData {
                daily_goal: p
                    .get("dailyGoal")
                    .and_then(Value::as_i64)
                    .unwrap_or(current.daily_goal),
                daily_new_words: p
                    .get("dailyNewWords")
                    .and_then(Value::as_i64)
                    .unwrap_or(current.daily_new_words),
                reminder_times: p
                    .get("reminderTimes")
                    .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
                    .unwrap_or(current.reminder_times),
                weekend_rest: p
                    .get("weekendRest")
                    .and_then(Value::as_bool)
                    .unwrap_or(current.weekend_rest),
                wordlist_filter: p
                    .get("wordlistFilter")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or(current.wordlist_filter),
                error_review_probability: p
                    .get("errorReviewProbability")
                    .and_then(Value::as_i64)
                    .unwrap_or(current.error_review_probability),
            };
            let guard = lock_store(&st)?;
            let saved = guard.update_settings(&next_settings)?;
            Ok(json!({ "ok": true, "settings": saved }))
        }));

    // 14. wordMemory.importCsv
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.importCsv", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let csv_text = p
                .get("csvText")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing csvText payload".to_string())?;
            let mut guard = lock_store(&st)?;
            let result = guard.import_csv(csv_text)?;
            Ok(json!({ "ok": true, "result": result }))
        }));

    // 15. wordMemory.checkDueReminders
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
                    let remaining = (daily_goal - today_done).max(0);
                    let body = if remaining > 0 {
                        format!(
                            "今日已完成 {today_done}/{daily_goal} 词，还差 {remaining} 词即可达成目标。"
                        )
                    } else {
                        format!("今日已完成 {today_done} 词，可随时抽查巩固记忆。")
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

    // 16. wordMemory.triggerTestReminder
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

    Ok(json!({ "ready": true, "dbPath": db_path_str }))
}

fn deactivate_ext() {}

obox_export_extension!(activate_ext, deactivate_ext);

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sample_csv_header() -> String {
        db::REQUIRED_CSV_HEADERS.join(",")
    }

    fn make_csv_row(rank: u32, word: &str, phonetic: &str, pos_n: &str, pos_v: &str) -> String {
        let mut cols = vec![String::new(); 36];
        cols[0] = "NGSL 1.2".to_string();
        cols[1] = rank.to_string();
        cols[2] = word.to_string();
        cols[3] = phonetic.to_string();
        cols[4] = pos_n.to_string();
        cols[5] = pos_v.to_string();
        cols[17] = "brief".to_string();
        cols[31] = format!("Sample sentence for {word}.");
        cols[32] = format!("{word} 的中文例句。");
        cols[33] = "[计] 测试领域注释".to_string();
        cols[35] = "Tatoeba".to_string();
        cols.join(",")
    }

    #[test]
    fn csv_validation_study_history_error_injection_quiz_and_reminders() {
        let tmp = std::env::temp_dir().join(format!("obox-word-memory-test-{}", db::now_sec()));
        let _ = fs::remove_dir_all(&tmp);
        let mut store = WordMemoryStore::open_at(&tmp).expect("open sqlite store");

        // 1. Missing required column must fail cleanly
        let bad_csv = "词表,排名,单词\nNGSL 1.2,1,apple\n";
        assert!(store.import_csv(bad_csv).is_err());

        // 2. Valid 36-column CSV import
        let mut lines = vec![sample_csv_header()];
        for i in 1..=14 {
            lines.push(make_csv_row(
                i,
                &format!("word{i}"),
                &format!("wɜːd{i}"),
                &format!("名词释义{i}；第二义{i}"),
                &format!("动词释义{i}"),
            ));
        }
        let res = store.import_csv(&lines.join("\n")).expect("import valid csv");
        assert_eq!(res.inserted, 14);
        assert_eq!(res.total_words, 14);

        // 3. Domain def must NOT appear as a grammatical POS in definitions
        let card_resp = store.next_card("2026-05-01", false, None).expect("next card");
        assert!(card_resp.card.definitions.iter().all(|d| d.pos != "专业"));
        assert!(!card_resp.card.domain_def.is_empty());

        // 4. mark_studied records today history for Previous-card recall
        let first_id = card_resp.card.id;
        store.mark_studied(first_id, "2026-05-01").expect("mark studied");
        let second_resp = store
            .next_card("2026-05-01", true, Some(first_id))
            .expect("second card");
        let second_id = second_resp.card.id;
        store.mark_studied(second_id, "2026-05-01").expect("mark studied 2");
        let hist = store.get_today_history("2026-05-01").expect("today history");
        assert_eq!(hist.len(), 2);
        assert_eq!(hist[0].id, first_id);
        assert_eq!(hist[1].id, second_id);

        // 5. Spot-check failure logs error & error_book injection works
        store
            .submit_spot_check(first_id, false, "错选", "正确", "2026-05-01")
            .expect("spot check wrong");
        let errs = store.list_errors(false, 20).expect("list errors");
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].word_id, first_id);

        // 6. Reminder time parser handles Chinese/English commas and single-digit hour
        let parsed = parse_reminder_times_str("21:00，9:05, 12:30; invalid");
        assert_eq!(parsed, vec!["09:05", "12:30", "21:00"]);

        // 7. Quiz generation (single & multiple)
        let q_single = store.generate_quiz("single", 10).expect("single quiz");
        assert_eq!(q_single.len(), 10);
        let q_multi = store.generate_quiz("multiple", 10).expect("multi quiz");
        assert_eq!(q_multi.len(), 10);

        let _ = fs::remove_dir_all(&tmp);
    }
}
