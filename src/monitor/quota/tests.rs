use super::{Agent::*, providers::parse, *};
use serde_json::json;

#[test]
fn all_providers_normalize_quota_windows_and_currency() {
    let cases = [
        (
            Claude,
            json!({"five_hour":{"utilization":25.5},"seven_day":{"utilization":10}}),
            26,
        ),
        (
            Codex,
            json!({"rate_limit":{"primary_window":{"used_percent":3},"secondary_window":{"used_percent":71,"limit_window_seconds":604800}}}),
            71,
        ),
        (
            Gemini,
            json!({"buckets":[{"modelId":"gemini-pro","remainingFraction":0.33}]}),
            67,
        ),
        (
            OpenCodeGo,
            json!({"usage":{"rolling":{"percent":52},"weekly":{"percent":43}}}),
            52,
        ),
        (
            MiniMax,
            json!({"model_remains":[{"model_name":"general","current_interval_remaining_percent":95,"current_weekly_remaining_percent":60}]}),
            40,
        ),
        (Grok, json!({"period":"monthly","usedPercent":120}), 100),
        (
            Antigravity,
            json!({"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[{"window":"weekly","remaining_fraction":0.7},{"disabled":true,"remaining_fraction":0.0}]}]}}}),
            30,
        ),
        (
            Cursor,
            json!({"individualUsage":{"plan":{"autoPercentUsed":17,"apiPercentUsed":5,"totalPercentUsed":11}}}),
            17,
        ),
        (
            Copilot,
            json!({"quota_snapshots":{"premium_interactions":{"entitlement":40,"remaining":5},"chat":{"unlimited":true}}}),
            88,
        ),
        (
            Kimi,
            json!({"usage":{"used":"20","limit":"50"},"limits":[{"detail":{"limit":10,"remaining":2}}]}),
            80,
        ),
        (
            Muse,
            json!({"schemaVersion":1,"allowance":{"window":{"usedPercent":24},"weekly":{"usedPercent":65}}}),
            65,
        ),
        (
            ZCode,
            json!({"success":true,"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5,"usage":200,"currentValue":41,"percentage":90}]}}),
            21,
        ),
    ];
    for (agent, v, expected) in cases {
        let r = parse(agent, &v);
        assert_eq!(r.percent(false), Some(expected), "{agent:?}");
        assert_eq!(r.percent(true), Some(100 - expected), "{agent:?}");
        assert!(!r.details(agent, false).is_empty());
    }
    let r = parse(
        DeepSeek,
        &json!({"balance_infos":[{"currency":"CNY","total_balance":"34.567"},{"currency":"USD","total_balance":"-0.02"}]}),
    );
    assert_eq!(r.percent(true), None);
    assert_eq!(r.balance().as_deref(), Some("¥34.57"));
    assert_eq!(r.details(DeepSeek, false).len(), 2);
}

#[test]
fn invalid_and_missing_values_never_imply_full_quota() {
    for agent in Agent::ALL {
        let r = parse(agent, &json!({"error":"unauthorized"}));
        assert_eq!(r.percent(true), None);
        assert_eq!(r.balance(), None);
    }
    assert_eq!(
        parse(Claude, &json!({"five_hour":{"utilization":"NaN"}})).percent(true),
        None
    );
    assert_eq!(
        parse(Kimi, &json!({"usage":{"limit":0,"used":0}})).percent(false),
        None
    );
}

#[test]
fn handles_seconds_milliseconds_and_iso_resets() {
    for time in [
        json!(1893456000),
        json!("1893456000000"),
        json!("2030-01-01T08:00:00+08:00"),
        json!("2030-01-01"),
    ] {
        assert_eq!(providers::time(&time), Some(1893456000));
    }
}

#[test]
fn expired_windows_are_removed_and_disabled_agents_stop_polling() {
    let mut p = Poller::default();
    let (tx, rx) = mpsc::channel();
    p.pending.insert(Codex, rx);
    let mut r = Reading::default();
    r.push("5h", Some(99.), Some(1));
    r.push("7d", Some(21.), None);
    tx.send(r).unwrap();
    assert_eq!(p.poll(&[Codex])[&Codex].percent(false), Some(21));
    assert!(p.pending.is_empty());
    assert!(p.poll(&[]).is_empty());
    assert!(p.due.is_empty());
}

#[test]
#[ignore = "Uses the machine's existing sign-ins and contacts the selected providers"]
fn local_sign_in_smoke() {
    let selected = std::env::var("TRAFFICBAR_TEST_AGENTS").unwrap();
    for agent in Agent::ALL
        .into_iter()
        .filter(|a| selected.split(',').any(|id| id == a.id()))
    {
        let reading = access::fetch(agent)
            .map(|data| parse(agent, &data))
            .unwrap_or_default();
        println!(
            "{}: {} windows, {} balances",
            agent.name(),
            reading.windows.len(),
            reading.balances.len()
        );
        assert!(
            !reading.windows.is_empty() || !reading.balances.is_empty(),
            "{}",
            agent.name()
        );
    }
}
