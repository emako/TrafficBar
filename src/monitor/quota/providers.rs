//! Provider response formats. All percentages are stored as consumed, never remaining.
use super::{Agent, Balance, Reading};
use chrono::{DateTime, NaiveDate};
use serde_json::Value;

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}

pub(super) fn time(v: &Value) -> Option<i64> {
    if let Some(n) = num(v).filter(|n| *n > 0.) {
        return Some(if n > 1e12 {
            (n / 1000.) as i64
        } else {
            n as i64
        });
    }
    let s = v.as_str()?;
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp());
    }
    Some(
        NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()?
            .and_hms_opt(0, 0, 0)?
            .and_utc()
            .timestamp(),
    )
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn ratio(v: &Value, limit: &str, used: &str) -> Option<f64> {
    let total = num(&v[limit]).filter(|n| *n > 0.)?;
    let used = num(&v[used]).or_else(|| Some(total - num(&v["remaining"])?))?;
    Some(100. * used / total)
}

fn duration(minutes: u64) -> String {
    match minutes {
        0 => "—".into(),
        m if m % 1440 == 0 => format!("{}d", m / 1440),
        m if m % 60 == 0 => format!("{}h", m / 60),
        m => format!("{m}m"),
    }
}

pub(super) fn parse(agent: Agent, v: &Value) -> Reading {
    let mut r = Reading::default();
    match agent {
        Agent::Codex => {
            let mut add = |prefix: &str, limit: &Value| {
                for (key, fallback) in [("primary_window", 300), ("secondary_window", 10080)] {
                    let w = &limit[key];
                    let minutes = w["limit_window_seconds"]
                        .as_u64()
                        .map(|s| s.div_ceil(60))
                        .unwrap_or(fallback);
                    let period = duration(minutes);
                    let used = num(&w["used_percent"]);
                    let reset = time(&w["reset_at"]);
                    if prefix.is_empty() {
                        r.push(&period, used, reset);
                    } else {
                        r.push_extra(&format!("{prefix} {period}"), used, reset);
                    }
                }
            };
            add("", &v["rate_limit"]);
            add("Code Review", &v["code_review_rate_limit"]);
            for extra in items(&v["additional_rate_limits"]) {
                if let Some(name) = extra["limit_name"]
                    .as_str()
                    .or(extra["metered_feature"].as_str())
                {
                    add(name, &extra["rate_limit"]);
                }
            }
        }
        Agent::Claude => {
            for (key, name) in [
                ("five_hour", "5h"),
                ("seven_day", "7d"),
                ("seven_day_opus", "Opus 7d"),
                ("seven_day_sonnet", "Sonnet 7d"),
                ("seven_day_fable", "Fable 7d"),
                ("fable_weekly", "Fable 7d"),
                ("fable_seven_day", "Fable 7d"),
                ("monthly", "30d"),
            ] {
                let w = &v[key];
                r.push(name, num(&w["utilization"]), time(&w["resets_at"]));
            }
            let extra = &v["extra_usage"];
            if extra["is_enabled"] != false {
                let percent = num(&v["spend"]["percent"])
                    .or_else(|| ratio(extra, "monthly_limit", "used_credits"))
                    .or_else(|| num(&extra["utilization"]));
                r.push_extra("extra", percent, time(&extra["resets_at"]));
            }
        }
        Agent::Gemini => {
            for w in items(v.get("buckets").unwrap_or(v)) {
                if let Some(model) = w["modelId"].as_str() {
                    let name = match w["tokenType"].as_str() {
                        Some(kind) if !kind.is_empty() => format!("{model} {kind}"),
                        _ => model.into(),
                    };
                    r.push(
                        &name,
                        num(&w["remainingFraction"]).map(|n| 100. * (1. - n)),
                        time(&w["resetTime"]),
                    );
                }
            }
        }
        Agent::OpenCodeGo => {
            for (key, meter, name) in [
                ("rolling", "fiveHour", "5h"),
                ("weekly", "week", "7d"),
                ("monthly", "month", "30d"),
            ] {
                let w = &v["usage"][key];
                let m = &v["access"]["meters"][meter];
                r.push(
                    name,
                    num(&w["percent"]).or_else(|| ratio(m, "limitMicroCents", "usedMicroCents")),
                    time(&w["resetsAt"]).or_else(|| time(&m["resetsAt"])),
                );
            }
        }
        Agent::MiniMax => {
            if v["base_resp"]["status_code"].as_i64().unwrap_or(0) != 0 {
                return r;
            }
            for w in items(&v["model_remains"]) {
                let name = w["model_name"].as_str().unwrap_or("MiniMax");
                r.push(
                    &format!("{name} 5h"),
                    num(&w["current_interval_remaining_percent"]).map(|p| 100. - p),
                    time(&w["end_time"]),
                );
                let reset = w["weekly_remains_time"]
                    .as_i64()
                    .and_then(|ms| chrono::Utc::now().timestamp().checked_add(ms / 1000));
                r.push(
                    &format!("{name} 7d"),
                    num(&w["current_weekly_remaining_percent"]).map(|p| 100. - p),
                    reset,
                );
            }
        }
        Agent::Grok => {
            let monthly = v["period"]
                .as_str()
                .is_some_and(|p| p.eq_ignore_ascii_case("monthly"));
            r.push(
                if monthly { "30d" } else { "7d" },
                num(&v["usedPercent"]),
                time(&v["resetsAt"]),
            );
        }
        Agent::Antigravity => {
            let cmd = &v["command"];
            if v["status"] != "SUCCESS" || cmd["name"] != "usage" {
                return r;
            }
            for group in items(&cmd["data"]["groups"]) {
                for w in items(&group["buckets"]) {
                    if w["disabled"] == true {
                        continue;
                    }
                    let group_name = group["name"].as_str().unwrap_or("");
                    let bucket = w["id"].as_str().or(w["name"].as_str()).unwrap_or("");
                    let name = if bucket.is_empty() || group_name == bucket {
                        group_name.into()
                    } else {
                        format!("{group_name} {bucket}").trim().to_owned()
                    };
                    let period = match w["window"].as_str() {
                        Some("weekly") => "7d",
                        Some(s) => s,
                        None => "",
                    };
                    r.push(
                        format!("{name} {period}").trim(),
                        num(&w["remaining_fraction"]).map(|p| 100. * (1. - p)),
                        time(&w["reset_time"]),
                    );
                }
            }
        }
        Agent::Cursor => {
            let usage = &v["individualUsage"];
            let reset = time(&v["billingCycleEnd"]);
            // Some accounts return the total and pools in different objects.
            // An absent pool must not inherit the plan's total.
            let plans = [&usage["plan"], &usage["overall"], &v["planUsage"]]
                .into_iter()
                .filter(|p| p["enabled"] != false);
            let total = plans
                .clone()
                .find_map(|p| num(&p["totalPercentUsed"]).or_else(|| ratio(p, "limit", "used")));
            r.push("plan", total, reset);
            for (metric, field) in [("auto", "autoPercentUsed"), ("api", "apiPercentUsed")] {
                r.push(metric, plans.clone().find_map(|p| num(&p[field])), reset);
            }
            let demand = &usage["onDemand"];
            if demand["enabled"] == true {
                r.push(
                    "on-demand",
                    ratio(demand, "limit", "used").or_else(|| num(&demand["totalPercentUsed"])),
                    reset,
                );
            }
        }
        Agent::Copilot => {
            let reset = time(&v["quota_reset_date_utc"]).or_else(|| time(&v["quota_reset_date"]));
            for (key, name) in [
                ("premium_interactions", "AIC"),
                ("chat", "Chat"),
                ("completions", "Completions"),
            ] {
                let w = &v["quota_snapshots"][key];
                let p = if w["unlimited"] == true {
                    Some(
                        if key == "premium_interactions" && w["has_quota"] == false {
                            100.
                        } else {
                            0.
                        },
                    )
                } else if w["entitlement"] == 0 {
                    None
                } else {
                    num(&w["percent_remaining"])
                        .map(|p| 100. - p)
                        .or_else(|| ratio(w, "entitlement", "used"))
                };
                r.push(name, p, reset);
            }
        }
        Agent::Kimi => {
            let mut add = |name: &str, w: &Value| {
                r.push(
                    name,
                    ratio(w, "limit", "used"),
                    time(&w["resetTime"]).or_else(|| time(&w["resetAt"])),
                )
            };
            add("7d", &v["usage"]);
            for limit in items(&v["limits"]) {
                let w = &limit["window"];
                let n = num(&w["duration"]).unwrap_or(0.) as u64;
                let unit = w["timeUnit"].as_str().unwrap_or("").to_uppercase();
                let minutes = if unit.contains("HOUR") {
                    n.saturating_mul(60)
                } else if unit.contains("DAY") {
                    n.saturating_mul(1440)
                } else if unit.contains("SECOND") {
                    n / 60
                } else {
                    n
                };
                add(
                    &duration(if minutes > 0 { minutes } else { 300 }),
                    &limit["detail"],
                );
            }
            let m = &v["usages"]["limit_month_total"];
            r.push(
                "30d",
                num(&m["used_ratio"]).map(|p| p * 100.),
                time(&m["reset_time"]),
            );
        }
        Agent::Muse => {
            if v["schemaVersion"] == 1 {
                for (key, name) in [("window", "5h"), ("weekly", "7d")] {
                    let w = &v["allowance"][key];
                    r.push(name, num(&w["usedPercent"]), time(&w["resetsAtMs"]));
                }
            }
        }
        Agent::ZCode => {
            if v["success"] != true {
                return r;
            }
            for w in items(&v["data"]["limits"]) {
                let n = w["number"].as_u64().unwrap_or(0);
                let minutes = match (w["type"].as_str(), w["unit"].as_u64()) {
                    (Some("TIME_LIMIT"), Some(5)) if n == 1 => 43200,
                    (Some("TOKENS_LIMIT" | "CREDIT_LIMIT" | "TIME_LIMIT"), Some(unit)) => n
                        .saturating_mul(match unit {
                            1 => 1440,
                            3 => 60,
                            5 => 1,
                            6 => 10080,
                            _ => 0,
                        }),
                    _ => continue,
                };
                if minutes > 0 {
                    let kind = match w["type"].as_str() {
                        Some("TOKENS_LIMIT") => "Tokens",
                        Some("CREDIT_LIMIT") => "Credits",
                        _ => "Time",
                    };
                    r.push(
                        &format!("{kind} {}", duration(minutes)),
                        ratio(w, "usage", "currentValue").or_else(|| num(&w["percentage"])),
                        time(&w["nextResetTime"]),
                    );
                }
            }
        }
        Agent::DeepSeek => {
            for b in items(&v["balance_infos"]) {
                let (currency, symbol) = match b["currency"].as_str() {
                    Some("CNY") => ("CNY", "¥"),
                    Some("USD") => ("USD", "$"),
                    _ => continue,
                };
                for (key, suffix) in [
                    ("total_balance", ""),
                    ("granted_balance", " gift"),
                    ("topped_up_balance", " paid"),
                ] {
                    if let Some(amount) = num(&b[key]) {
                        r.balances.push(Balance {
                            name: format!("{currency}{suffix}"),
                            symbol,
                            amount,
                        });
                    }
                }
            }
        }
    }
    r
}
