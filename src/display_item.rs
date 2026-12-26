use crate::i18n::tr;
use crate::monitor::quota::{Agent, QuotaItem};

/// Built-in taskbar items. The original 13 positions match TrafficMonitor's bit flags.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum DisplayItem {
    Up,
    Down,
    Cpu,
    Memory,
    GpuUsage,
    CpuTemp,
    GpuTemp,
    HddTemp,
    MainBoardTemp,
    HddUsage,
    TotalSpeed,
    CpuFreq,
    TodayTraffic,
    DiskSpace(char),
}

const BASE_ITEMS: [DisplayItem; 13] = [
    DisplayItem::Up,
    DisplayItem::Down,
    DisplayItem::Cpu,
    DisplayItem::Memory,
    DisplayItem::GpuUsage,
    DisplayItem::CpuTemp,
    DisplayItem::GpuTemp,
    DisplayItem::HddTemp,
    DisplayItem::MainBoardTemp,
    DisplayItem::HddUsage,
    DisplayItem::TotalSpeed,
    DisplayItem::CpuFreq,
    DisplayItem::TodayTraffic,
];

// Reserve a stable slot for each letter so mounting a volume never shifts another
// drive's settings or the plugin indices. The UI filters out unused drive slots.
pub const BUILTIN_COUNT: usize = BASE_ITEMS.len() + 26;
const _: () = assert!(BUILTIN_COUNT <= 64);

pub fn builtin_items() -> impl Iterator<Item = DisplayItem> {
    BASE_ITEMS
        .into_iter()
        .chain(('A'..='Z').map(DisplayItem::DiskSpace))
}

impl DisplayItem {
    fn index(self) -> usize {
        match self {
            Self::DiskSpace(drive) => BASE_ITEMS.len() + (drive as usize - 'A' as usize),
            _ => BASE_ITEMS.iter().position(|&item| item == self).unwrap(),
        }
    }

    pub fn is_temperature(self) -> bool {
        matches!(
            self,
            DisplayItem::CpuTemp
                | DisplayItem::GpuTemp
                | DisplayItem::HddTemp
                | DisplayItem::MainBoardTemp
        )
    }

    pub fn is_net_speed(self) -> bool {
        matches!(
            self,
            DisplayItem::Up | DisplayItem::Down | DisplayItem::TotalSpeed
        )
    }

    /// Temperatures come from LibreHardwareMonitor, which needs administrator rights.
    pub fn requires_admin(self) -> bool {
        self.is_temperature()
    }

    pub fn hardware(self) -> Option<HardwareItem> {
        match self {
            DisplayItem::CpuTemp => Some(HardwareItem::Cpu),
            DisplayItem::GpuTemp => Some(HardwareItem::Gpu),
            DisplayItem::HddTemp => Some(HardwareItem::Hdd),
            DisplayItem::MainBoardTemp => Some(HardwareItem::MainBoard),
            _ => None,
        }
    }

    pub fn name(self) -> String {
        tr(match self {
            DisplayItem::Up => "IDS_UPLOAD",
            DisplayItem::Down => "IDS_DOWNLOAD",
            DisplayItem::TotalSpeed => "IDS_TOTAL_NET_SPEED",
            DisplayItem::Cpu => "IDS_CPU_USAGE",
            DisplayItem::Memory => "IDS_MEMORY_USAGE",
            DisplayItem::GpuUsage => "IDS_GPU_USAGE",
            DisplayItem::CpuTemp => "IDS_CPU_TEMPERATURE",
            DisplayItem::GpuTemp => "IDS_GPU_TEMPERATURE",
            DisplayItem::HddTemp => "IDS_HDD_TEMPERATURE",
            DisplayItem::MainBoardTemp => "IDS_MAINBOARD_TEMPERATURE",
            DisplayItem::HddUsage => "IDS_HDD_USAGE",
            DisplayItem::DiskSpace(drive) => return format!("{} ({drive}:)", tr("IDS_DISK_SPACE")),
            DisplayItem::CpuFreq => "IDS_CPU_FREQ",
            DisplayItem::TodayTraffic => "IDS_TRAFFIC_USED",
        })
    }

    /// Default label text of the taskbar window (`CommonDisplayItem::DefaultString(false)`).
    pub fn default_label(self) -> String {
        match self {
            DisplayItem::DiskSpace(drive) => format!("{drive}: "),
            DisplayItem::Up => "↑: ".into(),
            DisplayItem::Down => "↓: ".into(),
            DisplayItem::TotalSpeed => "↑↓: ".into(),
            DisplayItem::TodayTraffic => tr("IDS_TRAFFIC_USED") + ": ",
            DisplayItem::Cpu | DisplayItem::CpuTemp => "CPU: ".into(),
            DisplayItem::CpuFreq => tr("IDS_CPU_FREQ") + ": ",
            DisplayItem::Memory => tr("IDS_MEMORY_DISP") + ": ",
            DisplayItem::GpuUsage | DisplayItem::GpuTemp => tr("IDS_GPU_DISP") + ": ",
            DisplayItem::HddTemp | DisplayItem::HddUsage => tr("IDS_HDD_DISP") + ": ",
            DisplayItem::MainBoardTemp => tr("IDS_MAINBOARD_DISP") + ": ",
        }
    }

    pub fn ini_key(self) -> String {
        match self {
            DisplayItem::Up => "up_string",
            DisplayItem::Down => "down_string",
            DisplayItem::Cpu => "cpu_string",
            DisplayItem::Memory => "memory_string",
            DisplayItem::GpuUsage => "gpu_string",
            DisplayItem::CpuTemp => "cpu_temp_string",
            DisplayItem::GpuTemp => "gpu_temp_string",
            DisplayItem::HddTemp => "hdd_temp_string",
            DisplayItem::MainBoardTemp => "main_board_temp_string",
            DisplayItem::HddUsage => "hdd_string",
            DisplayItem::DiskSpace(drive) => return format!("disk_space_{drive}_string"),
            DisplayItem::TotalSpeed => "total_speed_string",
            DisplayItem::CpuFreq => "cpu_freq_string",
            DisplayItem::TodayTraffic => "today_traffic_string",
        }
        .into()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum HardwareItem {
    Cpu = 1,
    Gpu = 2,
    Hdd = 4,
    MainBoard = 8,
}

/// A built-in item or a plugin item (identified by `IPluginItem::GetItemId`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ItemKey {
    Builtin(DisplayItem),
    Quota(QuotaItem),
    Plugin(String),
}

/// Bit set of built-in items (`DisplayItemSet`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DisplayItemSet(u64);

impl DisplayItemSet {
    const BASE_MASK: u64 = (1 << BASE_ITEMS.len()) - 1;

    // Keep the original integer setting within 32 bits. Persist volumes by drive letter.
    pub fn from_config(bits: i32, drives: &str) -> Self {
        let mut items = Self(bits as u64 & Self::BASE_MASK);
        for drive in drives.chars().filter(char::is_ascii_alphabetic) {
            items.set(DisplayItem::DiskSpace(drive.to_ascii_uppercase()), true);
        }
        items
    }

    pub fn base_bits(self) -> i32 {
        (self.0 & Self::BASE_MASK) as i32
    }

    pub fn drives(self) -> String {
        ('A'..='Z')
            .filter(|&drive| self.contains(DisplayItem::DiskSpace(drive)))
            .collect()
    }

    pub fn contains(&self, item: DisplayItem) -> bool {
        self.0 & (1 << item.index()) != 0
    }
    pub fn set(&mut self, item: DisplayItem, on: bool) {
        if on {
            self.0 |= 1 << item.index();
        } else {
            self.0 &= !(1 << item.index());
        }
    }
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }
}

/// Every taskbar item in default order: built-ins first, then plugin items in load order
/// (`CPluginManager::AllDisplayItemsWithPlugins`).
pub fn all_items(plugin_ids: &[String], quotas: &[QuotaItem]) -> Vec<ItemKey> {
    builtin_items()
        .map(ItemKey::Builtin)
        .chain(quotas.iter().cloned().map(ItemKey::Quota))
        .chain(plugin_ids.iter().map(|id| ItemKey::Plugin(id.clone())))
        .collect()
}

/// `CTaskbarItemOrderHelper` with `displayed_only == false`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemOrder {
    pub order: Vec<i32>,
}

impl ItemOrder {
    pub fn from_string(s: &str, item_count: usize, saved_indices: &[usize]) -> Self {
        let mut o = ItemOrder {
            order: s
                .split(',')
                .filter(|p| !p.trim().is_empty())
                .filter_map(|p| saved_indices.get(crate::config::ini::atoi(p) as usize))
                .map(|&i| i as i32)
                .collect(),
        };
        o.normalize(item_count);
        o
    }

    pub fn to_string(&self) -> String {
        self.order
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn normalize(&mut self, item_count: usize) {
        let n = item_count as i32;
        self.order.retain(|i| *i >= 0 && *i < n);
        let mut seen = std::collections::HashSet::new();
        self.order.retain(|i| seen.insert(*i));
        for i in 0..n {
            if !self.order.contains(&i) {
                self.order.push(i);
            }
        }
    }

    /// Newly discovered model slots are placed before the plugin slots.
    pub fn extend_quotas(&mut self, quotas: &[QuotaItem], old_count: usize) {
        for index in &mut self.order {
            if *index >= (BUILTIN_COUNT + old_count) as i32 {
                *index += (quotas.len() - old_count) as i32;
            }
        }
        self.insert_quota_details(quotas, old_count);
    }

    /// Insert new selectors beside their summary, keeping the relative order
    /// of everything the user already arranged (including plugins).
    pub fn insert_quota_details(&mut self, quotas: &[QuotaItem], first: usize) {
        let first = first.max(Agent::ALL.len());
        for i in (first..quotas.len()).rev() {
            let index = (BUILTIN_COUNT + i) as i32;
            self.order.retain(|&v| v != index);
            let summary = (BUILTIN_COUNT + quotas[i].agent as usize) as i32;
            if let Some(pos) = self.order.iter().position(|&v| v == summary) {
                self.order.insert(pos + 1, index);
            }
        }
    }

    pub fn ordered(&self, all: &[ItemKey]) -> Vec<ItemKey> {
        self.order
            .iter()
            .filter_map(|i| all.get(*i as usize).cloned())
            .collect()
    }
}
