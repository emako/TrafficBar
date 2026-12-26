use super::{Agent, Readings};
use crate::i18n::tr;

/// The metric is a provider key, independent of translated text, display order
/// and the user's taskbar label. Empty selects the original agent summary.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct QuotaItem {
    pub agent: Agent,
    pub metric: String,
}

impl Agent {
    /// Known selectors can be picked before signing in. Model IDs and
    /// nonstandard windows are added from the first successful reading.
    pub fn metrics(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &[
                "5h",
                "7d",
                "Opus 7d",
                "Sonnet 7d",
                "Fable 7d",
                "30d",
                "extra",
            ],
            Self::Codex => &["5h", "7d", "Code Review 7d"],
            Self::Muse => &["5h", "7d"],
            Self::OpenCodeGo | Self::Kimi => &["5h", "7d", "30d"],
            Self::Grok => &["7d", "30d"],
            Self::Cursor => &["plan", "auto", "api", "on-demand"],
            Self::Copilot => &["AIC", "Chat", "Completions"],
            Self::ZCode => &["Tokens 5h", "Tokens 7d", "Time 30d"],
            Self::DeepSeek => &["CNY", "USD", "CNY gift", "CNY paid", "USD gift", "USD paid"],
            Self::MiniMax | Self::Gemini | Self::Antigravity => &[],
        }
    }
}

pub(super) fn metric_label(agent: Agent, metric: &str) -> String {
    match (agent, metric) {
        (Agent::Cursor, "plan") => tr("IDS_QUOTA_PLAN"),
        (Agent::Cursor, "auto") => "Grok / Auto".into(),
        (Agent::Cursor, "api") => "API".into(),
        (Agent::Cursor, "on-demand") => tr("IDS_QUOTA_ON_DEMAND"),
        (Agent::Claude, "extra") => tr("IDS_QUOTA_EXTRA"),
        (Agent::Copilot, "Chat") => tr("IDS_QUOTA_CHAT"),
        (Agent::Copilot, "Completions") => tr("IDS_QUOTA_COMPLETIONS"),
        (Agent::Codex, key) if key.starts_with("Code Review ") => {
            key.replacen("Code Review", &tr("IDS_QUOTA_REVIEW"), 1)
        }
        (Agent::ZCode, key) => match key.split_once(' ') {
            Some(("Tokens", period)) => format!("{} {period}", tr("IDS_QUOTA_TOKENS")),
            Some(("Credits", period)) => format!("{} {period}", tr("IDS_QUOTA_CREDITS")),
            Some(("Time", period)) => format!("{} {period}", tr("IDS_QUOTA_TIME")),
            _ => key.into(),
        },
        (Agent::DeepSeek, "CNY gift" | "USD gift") => {
            format!("{} {}", &metric[..3], tr("IDS_QUOTA_GIFT"))
        }
        (Agent::DeepSeek, "CNY paid" | "USD paid") => {
            format!("{} {}", &metric[..3], tr("IDS_QUOTA_PAID"))
        }
        _ => metric.into(),
    }
}

impl QuotaItem {
    pub fn new(agent: Agent, metric: &str) -> Self {
        Self {
            agent,
            metric: metric.into(),
        }
    }

    pub fn name(&self) -> String {
        let detail = if self.metric.is_empty() {
            tr("IDS_AGENT_QUOTA")
        } else {
            metric_label(self.agent, &self.metric)
        };
        format!("{} · {detail}", self.agent.name())
    }

    pub fn default_label(&self) -> String {
        if self.metric.is_empty() {
            format!("{}: ", self.agent.name())
        } else {
            format!(
                "{} {}: ",
                self.agent.name(),
                metric_label(self.agent, &self.metric)
            )
        }
    }

    pub fn ini_key(&self) -> String {
        let mut key = format!("quota_{}", self.agent.id());
        if !self.metric.is_empty() {
            key.push('_');
            key.extend(url::form_urlencoded::byte_serialize(self.metric.as_bytes()));
        }
        key + "_string"
    }

    pub fn percent(&self, readings: &Readings, remaining: bool) -> Option<i32> {
        readings.get(&self.agent)?.percent(&self.metric, remaining)
    }

    pub fn balance(&self, readings: &Readings) -> Option<String> {
        readings.get(&self.agent)?.balance(&self.metric)
    }
}
