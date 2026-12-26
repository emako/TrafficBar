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
        assert_eq!(r.percent("", false), Some(expected), "{agent:?}");
        assert_eq!(r.percent("", true), Some(100 - expected), "{agent:?}");
        assert!(!r.details(agent, false).is_empty());
    }
    let r = parse(
        DeepSeek,
        &json!({"balance_infos":[{"currency":"CNY","total_balance":"34.567"},{"currency":"USD","total_balance":"-0.02"}]}),
    );
    assert_eq!(r.percent("", true), None);
    assert_eq!(r.balance("").as_deref(), Some("¥34.57"));
    assert_eq!(r.details(DeepSeek, false).len(), 2);
}

#[test]
fn cursor_plan_model_api_and_on_demand_are_independent() {
    let r = parse(
        Cursor,
        &json!({
            "individualUsage": {
                "plan": {"autoPercentUsed":17,"apiPercentUsed":5,"totalPercentUsed":11},
                "onDemand": {"enabled":true,"used":10,"limit":40}
            }
        }),
    );
    for (key, used) in [
        ("", 25),
        ("plan", 11),
        ("auto", 17),
        ("api", 5),
        ("on-demand", 25),
    ] {
        assert_eq!(r.percent(key, false), Some(used));
        assert_eq!(r.percent(key, true), Some(100 - used));
    }
    let r = parse(
        Cursor,
        &json!({"planUsage":{"autoPercentUsed":0,"totalPercentUsed":80}}),
    );
    assert_eq!(r.percent("api", true), None);
    assert_eq!(r.percent("auto", true), Some(100));
    assert_eq!(r.percent("plan", false), Some(80));
}

#[test]
fn discovered_items_use_their_own_values_and_formatting() {
    use crate::config::{Runtime, Settings};
    use crate::format::quota_value_text;
    use crate::monitor::Snapshot;
    let rt = Runtime {
        light_theme: false,
        win11_taskbar: true,
        version: crate::win::WinVersion::default(),
        theme_color: 0,
        elevated: false,
        web_experience_detected: false,
    };
    let dir = std::env::temp_dir().join(format!("TrafficBar-format-{}", std::process::id()));
    let mut t = Settings::load(dir, false, &[], &rt).taskbar;
    let mut snap = Snapshot::default();
    snap.quotas.insert(Cursor, Arc::new(parse(Cursor, &json!({
        "individualUsage":{"plan":{"totalPercentUsed":44},"overall":{"autoPercentUsed":10,"apiPercentUsed":70}}
    }))));
    snap.quotas.insert(
        Gemini,
        Arc::new(parse(
            Gemini,
            &json!([
                {"modelId":"test-model","remainingFraction":0.71}
            ]),
        )),
    );
    t.quotas.discover(&snap.quotas);
    let count = t.quotas.items.len();
    t.quotas.discover(&snap.quotas);
    assert_eq!(t.quotas.items.len(), count);
    let model = QuotaItem::new(Gemini, "test-model");
    assert!(t.quotas.items.contains(&model));
    assert!(t.quotas.enabled.is_empty());
    let auto = QuotaItem::new(Cursor, "auto");
    let api = QuotaItem::new(Cursor, "api");
    t.separate_value_unit_with_space = false;
    assert_eq!(quota_value_text(&auto, &snap, &t), "10%");
    assert_eq!(quota_value_text(&api, &snap, &t), "70%");
    assert_eq!(quota_value_text(&model, &snap, &t), "29%");
    t.quota_remaining = true;
    t.hide_percent = true;
    assert_eq!(quota_value_text(&auto, &snap, &t), "90");
    assert_eq!(quota_value_text(&api, &snap, &t), "30");
    assert_eq!(quota_value_text(&model, &snap, &t), "71");
    snap.quotas.remove(&Gemini);
    assert_eq!(quota_value_text(&model, &snap, &t), "--");
}

#[test]
fn selecting_a_metric_never_falls_back_to_the_busiest_window() {
    let cases = [
        (
            Claude,
            json!({"five_hour":{"utilization":2},"seven_day_opus":{"utilization":10},"extra_usage":{"utilization":80}}),
            "Opus 7d",
            10,
        ),
        (
            Codex,
            json!({"rate_limit":{"primary_window":{"used_percent":3},"secondary_window":{"used_percent":71}}}),
            "5h",
            3,
        ),
        (
            OpenCodeGo,
            json!({"usage":{"weekly":{"percent":50},"monthly":{"percent":3}}}),
            "30d",
            3,
        ),
        (
            MiniMax,
            json!({"model_remains":[{"model_name":"a","current_interval_remaining_percent":95,"current_weekly_remaining_percent":60}]}),
            "a 5h",
            5,
        ),
        (Grok, json!({"period":"weekly","usedPercent":10}), "7d", 10),
        (
            Antigravity,
            json!({"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[{"id":"pro","window":"weekly","remaining_fraction":0.7},{"id":"flash","window":"weekly","remaining_fraction":0.1}]}]}}}),
            "Gemini pro 7d",
            30,
        ),
        (
            Copilot,
            json!({"quota_snapshots":{"premium_interactions":{"percent_remaining":2},"completions":{"percent_remaining":75}}}),
            "Completions",
            25,
        ),
        (
            Kimi,
            json!({"usage":{"used":5,"limit":10},"limits":[{"detail":{"used":1,"limit":10}}]}),
            "5h",
            10,
        ),
        (
            Muse,
            json!({"schemaVersion":1,"allowance":{"window":{"usedPercent":1},"weekly":{"usedPercent":50}}}),
            "5h",
            1,
        ),
        (
            ZCode,
            json!({"success":true,"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":10},{"type":"CREDIT_LIMIT","unit":3,"number":5,"percentage":80}]}}),
            "Tokens 5h",
            10,
        ),
    ];
    for (agent, data, metric, expected) in cases {
        let reading = parse(agent, &data);
        assert_eq!(reading.percent(metric, false), Some(expected), "{agent:?}");
        assert_eq!(
            reading.percent(metric, true),
            Some(100 - expected),
            "{agent:?}"
        );
        assert_eq!(reading.percent("absent", false), None);
    }
}

#[test]
fn supplemental_limits_do_not_replace_the_existing_summary() {
    let r = parse(
        Codex,
        &json!({
            "rate_limit":{"primary_window":{"used_percent":12}},
            "code_review_rate_limit":{"primary_window":{"used_percent":90,"limit_window_seconds":604800}},
            "additional_rate_limits":[{"limit_name":"Spark","rate_limit":{"primary_window":{"used_percent":22}}}]
        }),
    );
    assert_eq!(r.percent("", false), Some(12));
    assert_eq!(r.percent("Code Review 7d", false), Some(90));
    assert_eq!(r.percent("Spark 5h", false), Some(22));
    let r = parse(
        Claude,
        &json!({"five_hour":{"utilization":7},"extra_usage":{"utilization":90}}),
    );
    assert_eq!(r.percent("", false), Some(7));
    assert_eq!(r.percent("extra", false), Some(90));
}

#[test]
fn dynamic_model_and_currency_selectors_survive_response_reordering() {
    let pro = json!({"modelId":"pro","remainingFraction":0.8});
    let flash = json!({"modelId":"flash","remainingFraction":0.1});
    for data in [json!([pro, flash]), json!([flash, pro])] {
        let r = parse(Gemini, &data);
        assert_eq!(r.percent("pro", false), Some(20));
        assert_eq!(r.percent("flash", false), Some(90));
    }
    let r = parse(
        DeepSeek,
        &json!({"balance_infos":[
            {"currency":"USD","total_balance":"12.50"},
            {"currency":"CNY","total_balance":"30","granted_balance":"5","topped_up_balance":"25"}
        ]}),
    );
    assert_eq!(r.balance("").as_deref(), Some("$12.50"));
    assert_eq!(r.balance("CNY").as_deref(), Some("¥30.00"));
    assert_eq!(r.balance("CNY gift").as_deref(), Some("¥5.00"));
    assert_eq!(r.balance("CNY paid").as_deref(), Some("¥25.00"));
    assert_eq!(r.balance("USD gift"), None);
}

#[test]
fn invalid_and_missing_values_never_imply_full_quota() {
    for agent in Agent::ALL {
        let r = parse(agent, &json!({"error":"unauthorized"}));
        assert_eq!(r.percent("", true), None);
        assert_eq!(r.balance(""), None);
    }
    assert_eq!(
        parse(Claude, &json!({"five_hour":{"utilization":"NaN"}})).percent("", true),
        None
    );
    assert_eq!(
        parse(Kimi, &json!({"usage":{"limit":0,"used":0}})).percent("", false),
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
    assert_eq!(p.poll(&[Codex])[&Codex].percent("", false), Some(21));
    assert_eq!(p.readings[&Codex].percent("5h", true), None);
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
