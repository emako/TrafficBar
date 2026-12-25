//! Agent quota is opt-in. Only normalized readings cross the worker boundary.
mod access;
mod providers;
#[cfg(test)]
mod tests;

use crate::i18n::tr;
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

// Append only: these positions follow the drive letters in the saved item order.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Ord, PartialOrd)]
pub enum Agent {
    Claude,
    Codex,
    Gemini,
    OpenCodeGo,
    MiniMax,
    Grok,
    Antigravity,
    Cursor,
    Copilot,
    Kimi,
    Muse,
    ZCode,
    DeepSeek,
}

impl Agent {
    pub const ALL: [Self; 13] = [
        Self::Claude,
        Self::Codex,
        Self::Gemini,
        Self::OpenCodeGo,
        Self::MiniMax,
        Self::Grok,
        Self::Antigravity,
        Self::Cursor,
        Self::Copilot,
        Self::Kimi,
        Self::Muse,
        Self::ZCode,
        Self::DeepSeek,
    ];

    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Claude => ("claude", "Claude"),
            Self::Codex => ("codex", "Codex"),
            Self::Gemini => ("gemini", "Gemini"),
            Self::OpenCodeGo => ("opencode-go", "OpenCode Go"),
            Self::MiniMax => ("minimax", "MiniMax"),
            Self::Grok => ("grok", "Grok"),
            Self::Antigravity => ("antigravity", "Antigravity"),
            Self::Cursor => ("cursor", "Cursor"),
            Self::Copilot => ("copilot", "Copilot"),
            Self::Kimi => ("kimi", "Kimi"),
            Self::Muse => ("muse", "Muse"),
            Self::ZCode => ("zcode", "ZCode"),
            Self::DeepSeek => ("deepseek", "DeepSeek"),
        }
    }
    pub fn id(self) -> &'static str {
        self.labels().0
    }
    pub fn name(self) -> &'static str {
        self.labels().1
    }
}

#[derive(Debug, Clone)]
struct Window {
    name: String,
    used: i32,
    reset: Option<i64>,
}

#[derive(Default, Debug, Clone)]
pub struct Reading {
    windows: Vec<Window>,
    balances: Vec<(&'static str, f64)>,
}

impl Reading {
    fn push(&mut self, name: &str, used: Option<f64>, reset: Option<i64>) {
        if let Some(p) = used.filter(|p| p.is_finite()) {
            self.windows.push(Window {
                name: name.chars().filter(|c| !c.is_control()).take(48).collect(),
                used: p.clamp(0., 100.).round() as i32,
                reset,
            });
        }
    }

    // The most consumed window determines when the next limit will be hit.
    pub fn percent(&self, remaining: bool) -> Option<i32> {
        let used = self.windows.iter().map(|w| w.used).max()?;
        Some(if remaining { 100 - used } else { used })
    }

    pub fn balance(&self) -> Option<String> {
        let &(symbol, amount) = self.balances.first()?;
        Some(if amount.abs() >= 100000. {
            format!("{symbol}{amount:.1e}")
        } else {
            format!("{symbol}{amount:.2}")
        })
    }

    pub fn details(&self, agent: Agent, remaining: bool) -> Vec<String> {
        let mut lines = Vec::new();
        let label = if remaining {
            tr("IDS_QUOTA_REMAINING")
        } else {
            tr("IDS_USAGE_PERCENTAGE")
        };
        for w in &self.windows {
            let p = if remaining { 100 - w.used } else { w.used };
            let reset = w
                .reset
                .and_then(|t| DateTime::from_timestamp(t, 0))
                .map(|t| format!("  ↻ {}", t.with_timezone(&Local).format("%m-%d %H:%M")))
                .unwrap_or_default();
            lines.push(format!(
                "{} · {}  {} {}%{}",
                agent.name(),
                w.name,
                label,
                p,
                reset
            ));
        }
        for (symbol, amount) in &self.balances {
            lines.push(format!(
                "{} · {} {symbol}{amount:.2}",
                agent.name(),
                tr("IDS_QUOTA_REMAINING")
            ));
        }
        if lines.is_empty() {
            lines.push(format!(
                "{} · {}",
                agent.name(),
                tr("IDS_QUOTA_UNAVAILABLE")
            ));
        }
        lines
    }
}

pub type Readings = HashMap<Agent, Arc<Reading>>;

#[derive(Default)]
pub struct Poller {
    readings: Readings,
    due: HashMap<Agent, Instant>,
    pending: HashMap<Agent, mpsc::Receiver<Reading>>,
}

impl Poller {
    pub fn poll(&mut self, enabled: &[Agent]) -> Readings {
        self.readings.retain(|a, _| enabled.contains(a));
        self.due.retain(|a, _| enabled.contains(a));
        self.pending.retain(|a, _| enabled.contains(a));
        let now = Instant::now();
        for &agent in enabled {
            if let Some(rx) = self.pending.get(&agent) {
                let mut reading = match rx.try_recv() {
                    Ok(r) => r,
                    Err(mpsc::TryRecvError::Empty) => continue,
                    Err(_) => Reading::default(),
                };
                self.pending.remove(&agent);
                let timestamp = Local::now().timestamp();
                reading
                    .windows
                    .retain(|w| w.reset.is_none_or(|t| t > timestamp));
                let delay = reading
                    .windows
                    .iter()
                    .filter_map(|w| w.reset)
                    .min()
                    .map_or(300, |t| (t - timestamp).clamp(1, 300));
                self.due
                    .insert(agent, now + Duration::from_secs(delay as u64));
                self.readings.insert(agent, Arc::new(reading));
            }
            if self.due.get(&agent).is_some_and(|t| now < *t) {
                continue;
            }
            if let Some(r) = self.readings.get_mut(&agent) {
                let timestamp = Local::now().timestamp();
                Arc::make_mut(r)
                    .windows
                    .retain(|w| w.reset.is_none_or(|t| t > timestamp));
            }
            let (tx, rx) = mpsc::channel();
            let _ = std::thread::Builder::new()
                .name(format!("quota-{}", agent.id()))
                .spawn(move || {
                    let reading = access::fetch(agent)
                        .map(|data| providers::parse(agent, &data))
                        .unwrap_or_default();
                    let _ = tx.send(reading);
                });
            self.pending.insert(agent, rx);
        }
        self.readings.clone()
    }
}
