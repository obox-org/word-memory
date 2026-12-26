mod db;
mod fsrs;

use db::{
    local_hhmm_str, local_today_str, local_weekday_num, QuizAnswerInput, SettingsData,
    WordMemoryStore,
};
use obox_ext_sdk::{
    obox_export_extension, ExtensionContext, OboxApi, ShowNotificationOptions,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

const EXT_ID: &str = "word-memory.chenzhi";

fn lock_store(shared: &Arc<Mutex<WordMemoryStore>>) -> Result<MutexGuard<'_, WordMemoryStore>, String> {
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

fn activate_ext(ctx: &mut ExtensionContext, obox: &OboxApi) -> Result<Value, String> {
    let base_dir = if !ctx.extension_path.trim().is_empty() {
        PathBuf::from(ctx.extension_path.trim())
    } else if !ctx.global_storage_path.trim().is_empty() {
        PathBuf::from(ctx.global_storage_path.trim())
    } else {
        std::env::temp_dir().join("obox-word-memory")
    };

    let initial_store = WordMemoryStore::open_at(&base_dir)?;
    let db_path_str = initial_store.db_path.to_string_lossy().into_owned();
    ctx.logger.info(&format!(
        "Word Memory Rust backend activated (sqlite: {db_path_str})"
    ));

    let shared = Arc::new(Mutex::new(initial_store));

    // 1. wordMemory.getDashboard
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.getDashboard", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let today = str_arg(&p, "today")
                .map(str::to_string)
                .unwrap_or_else(local_today_str);
            let guard = lock_store(&st)?;
            let stats = guard.get_dashboard(&today)?;
            Ok(json!({ "ok": true, "dashboard": stats }))
        }));

    // 2. wordMemory.nextCard
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.nextCard", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let today = str_arg(&p, "today")
                .map(str::to_string)
                .unwrap_or_else(local_today_str);
            let force_refresh = p.get("refresh").and_then(Value::as_bool).unwrap_or(false);
            let exclude_id = p.get("excludeWordId").and_then(Value::as_i64);
            let mut guard = lock_store(&st)?;
            let next = guard.next_card(&today, force_refresh, exclude_id)?;
            Ok(json!({ "ok": true, "data": next }))
        }));

    // 3. wordMemory.submitReview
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

    // 4. wordMemory.submitSpotCheck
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

    // 5. wordMemory.generateQuiz
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.generateQuiz", move |args| {
            let p = args.first().cloned().unwrap_or_else(|| json!({}));
            let mode = str_arg(&p, "mode").unwrap_or("mixed");
            let count = p.get("count").and_then(Value::as_u64).unwrap_or(10) as usize;
            let guard = lock_store(&st)?;
            let questions = guard.generate_quiz(mode, count)?;
            Ok(json!({ "ok": true, "questions": questions }))
        }));

    // 6. wordMemory.submitQuiz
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

    // 7. wordMemory.listErrors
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

    // 8. wordMemory.resolveError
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

    // 9. wordMemory.searchWords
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

    // 10. wordMemory.getSettings
    let st = Arc::clone(&shared);
    ctx.subscriptions
        .push(obox.commands.register_command("wordMemory.getSettings", move |_args| {
            let guard = lock_store(&st)?;
            let settings = guard.get_settings()?;
            Ok(json!({ "ok": true, "settings": settings }))
        }));

    // 11. wordMemory.updateSettings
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
            };
            let guard = lock_store(&st)?;
            let saved = guard.update_settings(&next_settings)?;
            Ok(json!({ "ok": true, "settings": saved }))
        }));

    // 12. wordMemory.importCsv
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

    // 13. wordMemory.checkDueReminders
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
                        format!("今日已完成 {today_done} 词，可随时抽查巩固记忆曲线。")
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

    // 14. wordMemory.triggerTestReminder
    let st = Arc::clone(&shared);
    let api_test = obox.clone();
    ctx.subscriptions.push(
        obox.commands
            .register_command("wordMemory.triggerTestReminder", move |_args| {
                let today = local_today_str();
                let stats = {
                    let guard = lock_store(&st)?;
                    guard.get_dashboard(&today)?
                };
                let opts = ShowNotificationOptions {
                    id: Some(format!("word-memory-test:{}", db::now_sec())),
                    title: Some("单词记忆 · 测试提醒".to_string()),
                    subtitle: Some(format!("今日进度 {}/{}", stats.today_total_done, stats.settings.daily_goal)),
                    body: Some("定时提醒工作正常，按科学记忆曲线坚持每日复习！".to_string()),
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
        cols[35] = "Tatoeba".to_string();
        cols.join(",")
    }

    #[test]
    fn csv_validation_upsert_fsrs_quiz_and_reminders() {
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
        assert_eq!(res.updated, 0);
        assert_eq!(res.total_words, 14);

        // 3. Re-import with duplicate word overwrites cleanly
        let update_csv = format!(
            "{}\n{}\n",
            sample_csv_header(),
            make_csv_row(1, "word1", "updated", "更新后的名词释义", "更新后的动词释义")
        );
        let res2 = store.import_csv(&update_csv).expect("upsert csv");
        assert_eq!(res2.inserted, 0);
        assert_eq!(res2.updated, 1);
        assert_eq!(res2.total_words, 14);

        // 4. Study card & FSRS review + error logging
        let card_resp = store.next_card("2026-05-01", false, None).expect("next card");
        assert!(!card_resp.is_spot_check);
        store
            .submit_review(card_resp.card.id, 1, "2026-05-01")
            .expect("submit again");
        let errs = store.list_errors(false, 20).expect("list errors");
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].word_id, card_resp.card.id);

        // 5. Quiz generation (single & multiple)
        let q_single = store.generate_quiz("single", 10).expect("single quiz");
        assert_eq!(q_single.len(), 10);
        assert!(q_single.iter().all(|q| q.question_type == "single"));

        let q_multi = store.generate_quiz("multiple", 10).expect("multi quiz");
        assert_eq!(q_multi.len(), 10);
        assert!(q_multi.iter().all(|q| q.question_type == "multiple" && q.correct_ids.len() >= 2));

        // 6. Weekend rest reminder skip (Saturday = 6) vs weekday trigger (Monday = 1)
        let (due_sat, skipped_sat, _, _) = store
            .claim_due_reminders("2026-05-02", "09:05", 6)
            .expect("sat check");
        assert!(skipped_sat);
        assert!(due_sat.is_empty());

        let (due_mon, skipped_mon, _, _) = store
            .claim_due_reminders("2026-05-04", "09:05", 1)
            .expect("mon check");
        assert!(!skipped_mon);
        assert_eq!(due_mon, vec!["09:00".to_string()]);

        // Same day/time must not fire twice
        let (due_mon_2, _, _, _) = store
            .claim_due_reminders("2026-05-04", "09:08", 1)
            .expect("mon repeat check");
        assert!(due_mon_2.is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }
}
