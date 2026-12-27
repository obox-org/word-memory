use serde::{Deserialize, Serialize};

pub const PET_WINDOW_ID: &str = "word-memory-pet";
pub const PET_APP_ID: &str = "word-memory.pet";
pub const PET_MAX_LEVEL: i64 = 10;

/// Cumulative EXP required to reach levels 1..=10.
pub const LEVEL_THRESHOLDS: [i64; 10] = [0, 30, 80, 150, 250, 380, 540, 730, 960, 1250];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetActionMeta {
    pub id: String,
    pub label: String,
    pub unlock_level: i64,
    pub unlocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetStateData {
    pub name: String,
    pub title: String,
    pub level: i64,
    pub max_level: i64,
    pub exp: i64,
    pub current_level_exp: i64,
    pub next_level_exp: i64,
    pub progress_percent: f64,
    pub mood: i64,
    pub interactions: i64,
    pub walk_enabled: bool,
    pub pos_x: Option<i64>,
    pub pos_y: Option<i64>,
    pub unlocked_actions: Vec<String>,
    pub actions: Vec<PetActionMeta>,
    pub unlocked_dialogue_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetEventItem {
    pub id: i64,
    pub event_type: String,
    pub message: String,
    pub action: String,
    pub exp_delta: i64,
    pub new_level: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetRewardResult {
    pub exp_delta: i64,
    pub leveled_up: bool,
    pub old_level: i64,
    pub new_level: i64,
    pub message: String,
    pub action: String,
    pub state: PetStateData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetInteractResult {
    pub action: String,
    pub message: String,
    pub state: PetStateData,
}

pub fn level_for_exp(exp: i64) -> i64 {
    let clamped = exp.max(0);
    let mut lvl = 1i64;
    for (idx, threshold) in LEVEL_THRESHOLDS.iter().enumerate() {
        if clamped >= *threshold {
            lvl = (idx as i64) + 1;
        }
    }
    lvl.clamp(1, PET_MAX_LEVEL)
}

pub fn level_bounds(level: i64) -> (i64, i64) {
    let lvl = level.clamp(1, PET_MAX_LEVEL) as usize;
    let cur = LEVEL_THRESHOLDS[lvl - 1];
    let next = if lvl >= LEVEL_THRESHOLDS.len() {
        LEVEL_THRESHOLDS[LEVEL_THRESHOLDS.len() - 1]
    } else {
        LEVEL_THRESHOLDS[lvl]
    };
    (cur, next)
}

pub fn level_title(level: i64) -> &'static str {
    match level.clamp(1, PET_MAX_LEVEL) {
        1 => "初一新生",
        2 => "课桌同桌",
        3 => "背词搭档",
        4 => "笔记达人",
        5 => "早读委员",
        6 => "英语课代表",
        7 => "词汇小能手",
        8 => "校园优等生",
        9 => "满分应援官",
        _ => "传说学霸搭档",
    }
}

pub fn action_catalog(level: i64) -> Vec<PetActionMeta> {
    let defs: &[(&str, &str, i64)] = &[
        ("wave", "挥手问好", 1),
        ("poke", "戳脸反应", 1),
        ("walk", "桌面散步", 1),
        ("nod", "元气点头", 2),
        ("jump", "开心跳跃", 3),
        ("study", "翻看单词本", 4),
        ("shy", "害羞脸红", 5),
        ("cheer", "双手加油", 6),
        ("sleepy", "犯困打哈欠", 7),
        ("spin", "轻快转圈", 8),
        ("starry", "星星眼崇拜", 9),
        ("concert", "学霸应援舞", 10),
    ];
    defs.iter()
        .map(|(id, label, req)| PetActionMeta {
            id: (*id).to_string(),
            label: (*label).to_string(),
            unlock_level: *req,
            unlocked: level >= *req,
        })
        .collect()
}

pub fn unlocked_action_ids(level: i64) -> Vec<String> {
    action_catalog(level)
        .into_iter()
        .filter(|a| a.unlocked)
        .map(|a| a.id)
        .collect()
}

pub fn unlocked_action_name_for_level(level: i64) -> &'static str {
    match level {
        2 => "「元气点头」",
        3 => "「开心跳跃」",
        4 => "「翻看单词本」",
        5 => "「害羞脸红」",
        6 => "「双手加油」",
        7 => "「犯困打哈欠」",
        8 => "「轻快转圈」",
        9 => "「星星眼崇拜」",
        10 => "「学霸应援舞」",
        _ => "「挥手问好」",
    }
}

pub fn level_dialogues(level: i64) -> Vec<(&'static str, &'static str)> {
    // (action, dialogue) unlocked cumulatively from Lv.1 to current level
    let mut lines: Vec<(&'static str, &'static str)> = vec![
        ("wave", "前辈你好呀！我是小咲，今天也一起背单词吧♪"),
        ("poke", "诶嘿？戳我干嘛呀，是不是想偷懒不背词啦？"),
        ("wave", "双击我就可以立刻打开单词记忆哦～"),
    ];
    if level >= 2 {
        lines.push(("nod", "嗯嗯！每天坚持一点点，词汇量就会悄悄涨起来呢！"));
        lines.push(("nod", "遇到随机抽查别紧张，答对答错小咲都会记录进步哒～"));
    }
    if level >= 3 {
        lines.push(("jump", "耶！和前辈一起学习的感觉真棒，冲鸭！"));
        lines.push(("jump", "要不要顺手做一轮 10 题测试？小咲想快点升级呀♪"));
    }
    if level >= 4 {
        lines.push(("study", "翻开小笔记本～先把例句读一遍，词义会记得更牢哦！"));
        lines.push(("study", "错题本里的顽固单词，多见几次就会变成老朋友啦～"));
    }
    if level >= 5 {
        lines.push(("shy", "呜、突然摸头的话我会不好意思的啦……不过谢谢前辈！"));
        lines.push(("shy", "前辈背单词那么认真，小咲也要更努力跟上才行呢///"));
    }
    if level >= 6 {
        lines.push(("cheer", "加油加油！今天的单词目标一定能轻松拿下！"));
        lines.push(("cheer", "前辈超厉害！小咲在桌面为你全力应援哦♪"));
    }
    if level >= 7 {
        lines.push(("sleepy", "哈欠……背累了的话记得看看远处休息一下眼睛呀～"));
        lines.push(("sleepy", "稍微伸个懒腰再继续吧，劳逸结合记忆效果最好呢。"));
    }
    if level >= 8 {
        lines.push(("spin", "转个圈圈♪ 水手服裙摆飘起来啦，前辈快看快看！"));
        lines.push(("spin", "听说常被抽查到的词最不容易忘，前辈已经很有节奏感啦！"));
    }
    if level >= 9 {
        lines.push(("starry", "哇啊——前辈的坚持简直闪闪发光！好崇拜你呀✨"));
        lines.push(("starry", "马上就满级啦！前辈是我见过最厉害的背词达人✨"));
    }
    if level >= 10 {
        lines.push(("concert", "Lv.10 传说学霸搭档达成！献上前辈专属的应援舞♪✨"));
        lines.push(("concert", "无论何时，小咲都会一直在桌面陪前辈一起征服词海哦！"));
    }
    lines
}

pub fn pick_interaction(level: i64, seed: u64, kind: &str) -> (&'static str, String) {
    if kind == "headpat" {
        if level >= 5 {
            return ("shy", "呜哇…摸头杀犯规啦！不过今天学习辛苦了前辈///".to_string());
        }
        return ("poke", "嘿嘿，被前辈摸头啦！干劲满满，继续背词吧♪".to_string());
    }
    let pool = level_dialogues(level);
    let idx = (seed as usize) % pool.len();
    let (act, line) = pool[idx];
    (act, line.to_string())
}

pub fn reward_action_for_level(level: i64, is_great: bool) -> &'static str {
    if is_great {
        if level >= 10 {
            "concert"
        } else if level >= 9 {
            "starry"
        } else if level >= 8 {
            "spin"
        } else if level >= 6 {
            "cheer"
        } else if level >= 3 {
            "jump"
        } else if level >= 2 {
            "nod"
        } else {
            "wave"
        }
    } else if level >= 4 {
        "study"
    } else if level >= 2 {
        "nod"
    } else {
        "wave"
    }
}

pub fn build_reminder_dialogue(
    remind_time: &str,
    today_done: i64,
    daily_goal: i64,
    level: i64,
) -> (String, &'static str) {
    let remaining = (daily_goal - today_done).max(0);
    let action = if level >= 6 {
        "cheer"
    } else if level >= 3 {
        "jump"
    } else {
        "wave"
    };
    let msg = if remaining > 0 {
        format!(
            "前辈～到 {remind_time} 啦！今天已完成 {today_done}/{daily_goal} 词，还差 {remaining} 词，小咲陪你一起背吧♪"
        )
    } else {
        format!(
            "前辈～{remind_time} 提醒时间到！今天已经完成 {today_done} 词啦，要不要抽查几个巩固一下呀♪"
        )
    };
    (msg, action)
}

pub fn build_pet_state(
    name: String,
    exp: i64,
    mood: i64,
    interactions: i64,
    walk_enabled: bool,
    pos_x: Option<i64>,
    pos_y: Option<i64>,
) -> PetStateData {
    let level = level_for_exp(exp);
    let (cur_floor, next_ceil) = level_bounds(level);
    let progress_percent = if level >= PET_MAX_LEVEL {
        100.0
    } else {
        let span = (next_ceil - cur_floor).max(1) as f64;
        (((exp - cur_floor).max(0) as f64 / span) * 100.0).clamp(0.0, 100.0)
    };
    let actions = action_catalog(level);
    let unlocked_actions = unlocked_action_ids(level);
    let unlocked_dialogue_count = level_dialogues(level).len();
    PetStateData {
        name,
        title: level_title(level).to_string(),
        level,
        max_level: PET_MAX_LEVEL,
        exp,
        current_level_exp: cur_floor,
        next_level_exp: next_ceil,
        progress_percent,
        mood: mood.clamp(0, 100),
        interactions,
        walk_enabled,
        pos_x,
        pos_y,
        unlocked_actions,
        actions,
        unlocked_dialogue_count,
    }
}
