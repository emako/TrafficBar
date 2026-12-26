use super::ini::Ini;
use crate::monitor::quota::{Agent, QuotaItem, Readings};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaSettings {
    // The original 13 summary slots stay in place. Persist the detail slots
    // alongside their selections so order, colors and presets share one mapping.
    pub items: Vec<QuotaItem>,
    pub enabled: BTreeSet<QuotaItem>,
}

impl QuotaSettings {
    pub fn load(ini: &Ini) -> Self {
        let agents = ini.get_string("task_bar", "quota_agents", "");
        let items: Vec<_> = Agent::ALL.map(|a| QuotaItem::new(a, "")).into();
        let enabled = items
            .iter()
            .filter(|q| agents.split(',').any(|id| id.trim() == q.agent.id()))
            .cloned()
            .collect();
        let mut settings = Self { items, enabled };
        let details = ini.get_string("task_bar", "quota_details", "[]");
        let saved: Vec<(String, String, bool)> = serde_json::from_str(&details).unwrap_or_default();
        for (id, metric, on) in saved {
            if let Some(agent) = Agent::ALL.into_iter().find(|a| a.id() == id)
                && !metric.trim().is_empty()
                && !metric.contains(char::is_control)
            {
                let item = QuotaItem::new(agent, &metric);
                if on {
                    settings.enabled.insert(item.clone());
                }
                if !settings.items.contains(&item) {
                    settings.items.push(item);
                }
            }
        }
        for agent in Agent::ALL {
            for metric in agent.metrics() {
                settings.add(agent, metric);
            }
        }
        settings
    }

    pub fn save(&self, ini: &mut Ini) {
        let agents = self
            .enabled
            .iter()
            .filter(|q| q.metric.is_empty())
            .map(|q| q.agent.id())
            .collect::<Vec<_>>()
            .join(",");
        ini.set_string("task_bar", "quota_agents", &agents);
        let details: Vec<_> = self
            .items
            .iter()
            .filter(|q| !q.metric.is_empty())
            .map(|q| (q.agent.id(), &q.metric, self.enabled.contains(q)))
            .collect();
        ini.set_string(
            "task_bar",
            "quota_details",
            &serde_json::to_string(&details)
                .unwrap()
                .replace('\\', "\\\\"),
        );
    }

    fn add(&mut self, agent: Agent, metric: &str) {
        let item = QuotaItem::new(agent, metric);
        if !self.items.contains(&item) {
            self.items.push(item);
        }
    }

    pub fn discover(&mut self, readings: &Readings) {
        for agent in Agent::ALL {
            if let Some(reading) = readings.get(&agent) {
                for metric in reading.metrics() {
                    self.add(agent, metric);
                }
            }
        }
    }

    pub fn agents(&self) -> impl Iterator<Item = Agent> + '_ {
        Agent::ALL
            .into_iter()
            .filter(|&a| self.enabled.iter().any(|q| q.agent == a))
    }
}
