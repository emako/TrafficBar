//! Mouse tooltip of the taskbar window (`CTaskBarDlg::GetMouseTipsInfo`), as a borderless,
//! non-activating, click-through GPUI popup.

use std::cell::RefCell;

use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, point,
    px, size,
};
use gpui_component::{ActiveTheme, Root, v_flex};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::display_item::{DisplayItem, HardwareItem, ItemKey};
use crate::format;
use crate::i18n::tr;
use crate::state;

const FONT_PX: f32 = 12.0;
const LINE_PX: f32 = 18.0;
const PAD_PX: f32 = 8.0;

struct Tip {
    handle: WindowHandle<Root>,
    view: gpui::Entity<TooltipView>,
    hwnd: isize,
    anchor: Option<(i32, i32)>,
}

thread_local! {
    static TIP: RefCell<Option<Tip>> = const { RefCell::new(None) };
}

pub struct TooltipView {
    lines: Vec<String>,
}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .px(px(PAD_PX))
            .py(px(PAD_PX / 2.0))
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .text_size(px(FONT_PX))
            .whitespace_nowrap()
            .children(self.lines.iter().map(|l| {
                div()
                    .h(px(LINE_PX))
                    .line_height(px(LINE_PX))
                    .child(l.clone())
            }))
    }
}

/// Text of the tooltip, one entry per line.
pub fn tip_lines() -> Vec<String> {
    state::try_with(|s| {
        let t = &s.settings.taskbar;
        let snap = &s.snapshot;
        let shown = |d: DisplayItem| t.display_item.contains(d);
        let mut lines = Vec::new();
        lines.push(format!(
            "{}: {}",
            tr("IDS_TRAFFIC_USED_TODAY"),
            format::kbytes_to_string((snap.today_up_traffic + snap.today_down_traffic) / 1024)
        ));
        lines.push(format!(
            " ({}: {}/{}: {})",
            tr("IDS_UPLOAD"),
            format::kbytes_to_string(snap.today_up_traffic / 1024),
            tr("IDS_DOWNLOAD"),
            format::kbytes_to_string(snap.today_down_traffic / 1024)
        ));
        if !shown(DisplayItem::Up) {
            lines.push(format!(
                "{}: {}/s",
                tr("IDS_UPLOAD"),
                format::speed_to_string(snap.out_speed, t)
            ));
        }
        if !shown(DisplayItem::Down) {
            lines.push(format!(
                "{}: {}/s",
                tr("IDS_DOWNLOAD"),
                format::speed_to_string(snap.in_speed, t)
            ));
        }
        if !shown(DisplayItem::Cpu) {
            lines.push(format!("{}: {} %", tr("IDS_CPU_USAGE"), snap.cpu_usage));
        }
        let used = format::kbytes_to_string(snap.used_memory_kb);
        let total = format::kbytes_to_string(snap.total_memory_kb);
        if !shown(DisplayItem::Memory) {
            lines.push(format!(
                "{}: {}/{} ({} %)",
                tr("IDS_MEMORY_USAGE"),
                used,
                total,
                snap.memory_usage
            ));
        } else {
            lines.push(format!("{}: {}/{}", tr("IDS_MEMORY_USAGE"), used, total));
        }
        if !shown(DisplayItem::CpuFreq) && snap.cpu_freq > 0.0 {
            lines.push(format!(
                "{}: {}",
                tr("IDS_CPU_FREQ"),
                format::freq_to_string(snap.cpu_freq, t)
            ));
        }
        if !shown(DisplayItem::GpuUsage) && snap.gpu_usage >= 0 {
            lines.push(format!("{}: {} %", tr("IDS_GPU_USAGE"), snap.gpu_usage));
        }
        let g = &s.settings.general;
        if s.rt.elevated && g.any_hardware_enabled() {
            let temps = [
                (
                    DisplayItem::CpuTemp,
                    HardwareItem::Cpu,
                    snap.cpu_temperature,
                    "IDS_CPU_TEMPERATURE",
                ),
                (
                    DisplayItem::GpuTemp,
                    HardwareItem::Gpu,
                    snap.gpu_temperature,
                    "IDS_GPU_TEMPERATURE",
                ),
                (
                    DisplayItem::HddTemp,
                    HardwareItem::Hdd,
                    snap.hdd_temperature,
                    "IDS_HDD_TEMPERATURE",
                ),
                (
                    DisplayItem::MainBoardTemp,
                    HardwareItem::MainBoard,
                    snap.main_board_temperature,
                    "IDS_MAINBOARD_TEMPERATURE",
                ),
            ];
            for (item, hw, value, key) in temps {
                if g.is_hardware_enabled(hw) && !shown(item) && value > 0.0 {
                    lines.push(format!(
                        "{}: {}",
                        tr(key),
                        format::temperature_to_string(value, t)
                    ));
                }
            }
        }
        if !shown(DisplayItem::HddUsage) && snap.hdd_usage >= 0 {
            lines.push(format!("{}: {} %", tr("IDS_HDD_USAGE"), snap.hdd_usage));
        }
        for volume in &snap.volumes {
            lines.push(format!(
                "{}: {} {} / {} ({} %) · {} {}",
                volume.drive,
                tr("IDS_DISK_SPACE_USED"),
                format::data_size_to_string(volume.used(), true),
                format::data_size_to_string(volume.total, true),
                volume.usage(),
                tr("IDS_DISK_SPACE_FREE"),
                format::data_size_to_string(volume.free, true),
            ));
        }
        for agent in t.quotas.agents() {
            if let Some(reading) = snap.quotas.get(&agent) {
                lines.extend(reading.details(agent, t.quota_remaining));
            }
        }
        let admin_items: Vec<String> = crate::display_item::builtin_items()
            .filter(|d| {
                d.requires_admin() && !s.rt.elevated && t.is_item_displayed(&ItemKey::Builtin(*d))
            })
            .map(|d| d.name())
            .collect();
        if !admin_items.is_empty() {
            lines.push(format!(
                "{}: {}",
                admin_items.join(", "),
                tr("BAR_ADMIN_REQUIRED")
            ));
        }
        for extra in s
            .plugins
            .tooltip_info()
            .split('\n')
            .filter(|l| !l.trim().is_empty())
        {
            lines.push(extra.trim_end().to_string());
        }
        lines
    })
    .unwrap_or_default()
}

/// Creates the hidden tooltip window. GPUI quits once its last window closes, so this window also
/// keeps the app alive while no dialog is open.
pub fn ensure_window(cx: &mut App) -> bool {
    if TIP.with(|t| t.borrow().is_some()) {
        return true;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(-2000.), px(-2000.)),
            size(px(200.), px(60.)),
        ))),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Opaque,
        ..Default::default()
    };
    let mut view_slot = None;
    let result = cx.open_window(options, |window, cx| {
        let view = cx.new(|_| TooltipView { lines: Vec::new() });
        view_slot = Some(view.clone());
        cx.new(|cx| Root::new(view, window, cx))
    });
    let (Ok(handle), Some(view)) = (result, view_slot) else {
        return false;
    };
    let hwnd = handle
        .update(cx, |_, window, _| super::hwnd_of(window))
        .unwrap_or(0);
    unsafe {
        let h = HWND(hwnd as *mut _);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(
            h,
            GWL_EXSTYLE,
            ex | (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST).0
                as isize,
        );
        // GPUI creates Windows windows with CW_USEDEFAULT and only applies
        // `window_bounds` on first show when `show: false`. Park this keep-alive
        // off-screen ourselves so a leaked ShowWindow cannot flash a ~1280×739 blank.
        let _ = SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            -2000,
            -2000,
            200,
            60,
            SWP_NOACTIVATE | SWP_HIDEWINDOW,
        );
        // The process's first ShowWindow ignores its argument and uses STARTUPINFO
        // (usually SW_SHOWNORMAL). Burn that here while we are off-screen, then hide.
        let _ = ShowWindow(h, SW_HIDE);
        let _ = ShowWindow(h, SW_HIDE);
    }
    TIP.with(|t| {
        *t.borrow_mut() = Some(Tip {
            handle,
            view,
            hwnd,
            anchor: None,
        })
    });
    true
}

pub(super) struct Placement {
    hwnd: HWND,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Placement {
    pub(super) fn apply(self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                self.x,
                self.y,
                self.w,
                self.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

fn placement(
    window: &Window,
    cx: &App,
    hwnd: HWND,
    anchor: (i32, i32),
    lines: &[String],
) -> Option<Placement> {
    let mut outer = RECT::default();
    let mut client = RECT::default();
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let mon = MonitorFromPoint(
            POINT {
                x: anchor.0,
                y: anchor.1,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return None;
        }
        GetWindowRect(hwnd, &mut outer).ok()?;
        GetClientRect(hwnd, &mut client).ok()?;
    }
    let area: RECT = mi.rcMonitor;
    let window_dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let target_dpi = crate::win::dpi_from_rect(&area).unwrap_or(window_dpi) as f32;
    let scale = target_dpi / 96.0;
    // Use the same font metrics as TooltipView, including fallback glyphs.
    let style = gpui::TextStyle {
        font_family: cx.theme().font_family.clone(),
        ..Default::default()
    };
    let text_w = lines
        .iter()
        .map(|line| {
            let run = style.to_run(line.len());
            window
                .text_system()
                .layout_line(line, px(FONT_PX), &[run], None)
                .width
        })
        .max()
        .unwrap_or(px(0.));
    // SetWindowPos takes outer dimensions. Even a GPUI popup has a non-client
    // frame, which would otherwise take space away from the longest line.
    let frame_scale = target_dpi / window_dpi as f32;
    let frame_w = (outer.right - outer.left - client.right) as f32 * frame_scale;
    let frame_h = (outer.bottom - outer.top - client.bottom) as f32 * frame_scale;
    let content_w = f32::from(text_w).ceil() + PAD_PX * 2.0 + 2.0;
    let content_h = lines.len().max(1) as f32 * LINE_PX + PAD_PX + 2.0;
    let w = (content_w * scale + frame_w).ceil() as i32;
    let h = (content_h * scale + frame_h).ceil() as i32;
    let mut x = anchor.0;
    let mut y = anchor.1 + (20.0 * scale) as i32;
    if y + h > area.bottom {
        y = anchor.1 - h - (4.0 * scale) as i32;
    }
    if x + w > area.right {
        x = area.right - w;
    }
    x = x.max(area.left);
    y = y.max(area.top);
    if unsafe { IsWindowVisible(hwnd).as_bool() }
        && (outer.left, outer.top, outer.right, outer.bottom) == (x, y, x + w, y + h)
    {
        return None;
    }
    Some(Placement { hwnd, x, y, w, h })
}

pub(super) fn show(cx: &mut App) -> Option<Placement> {
    if !ensure_window(cx) {
        return None;
    }
    // ShowTooltip is async; the hover may have ended before dispatch.
    let POINT { x, y } = crate::taskbar::check_hover()?;
    show_at(cx, (x, y), tip_lines())
}

fn show_at(cx: &mut App, anchor: (i32, i32), lines: Vec<String>) -> Option<Placement> {
    let (view, handle, hwnd) = TIP.with(|t| {
        let mut t = t.borrow_mut();
        let tip = t.as_mut()?;
        if tip.anchor == Some(anchor) && tip.view.read(cx).lines == lines {
            return None;
        }
        tip.anchor = Some(anchor);
        Some((tip.view.clone(), tip.handle, HWND(tip.hwnd as *mut _)))
    })?;
    let placement = handle
        .update(cx, |_, window, cx| {
            placement(window, cx, hwnd, anchor, &lines)
        })
        .ok()?;
    view.update(cx, |v, cx| {
        v.lines = lines;
        cx.notify();
    });
    placement
}

pub(super) fn refresh(cx: &mut App) -> Option<Placement> {
    let anchor = TIP.with(|t| t.borrow().as_ref()?.anchor)?;
    show_at(cx, anchor, tip_lines())
}

pub fn hide() {
    TIP.with(|t| {
        if let Some(tip) = t.borrow_mut().as_mut() {
            // Only HideWindow when we actually showed the tip. Calling
            // ShowWindow(SW_HIDE) as the process's first ShowWindow lets
            // STARTUPINFO force SW_SHOWNORMAL and pops the blank keep-alive.
            if tip.anchor.take().is_some() {
                unsafe {
                    let _ = ShowWindow(HWND(tip.hwnd as *mut _), SW_HIDE);
                }
            }
        }
    });
}

pub fn destroy(cx: &mut App) {
    if let Some(tip) = TIP.with(|t| t.borrow_mut().take()) {
        let _ = tip.handle.update(cx, |_, window, _| window.remove_window());
    }
}

#[test]
#[ignore = "requires an interactive Windows desktop"]
fn first_tooltip_frame() {
    fn measure(
        cx: &mut gpui::AsyncApp,
        handle: WindowHandle<Root>,
        hwnd: HWND,
        lines: Vec<String>,
    ) -> ((i32, i32), (i32, i32)) {
        super::update_ui(cx, |cx| show_at(cx, (50, 40), lines));
        let mut client = RECT::default();
        unsafe { GetClientRect(hwnd, &mut client).unwrap() };
        let viewport = handle
            .update(cx, |_, window, _| {
                let size = window.viewport_size();
                let scale = window.scale_factor();
                (
                    (f32::from(size.width) * scale).round() as i32,
                    (f32::from(size.height) * scale).round() as i32,
                )
            })
            .unwrap();
        (viewport, (client.right, client.bottom))
    }

    let (tx, rx) = std::sync::mpsc::channel();
    // Keep the native message loop on its own thread so the test can time out.
    std::thread::spawn(move || {
        gpui::Application::new()
            .with_assets(super::assets::Assets)
            .run(move |cx| {
                gpui_component::init(cx);
                super::setup_theme(cx);
                assert!(ensure_window(cx));
                cx.spawn(async move |cx| {
                    let (handle, hwnd) = TIP.with(|t| {
                        let t = t.borrow();
                        let tip = t.as_ref().unwrap();
                        (tip.handle, HWND(tip.hwnd as *mut _))
                    });
                    // A native move while hidden syncs GPUI with the parked 200x60 window.
                    unsafe {
                        SetWindowPos(
                            hwnd,
                            None,
                            -1999,
                            -2000,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE,
                        )
                        .unwrap();
                    }
                    let first = measure(
                        cx,
                        handle,
                        hwnd,
                        vec!["Traffic used today: 123.45 MB".into(); 16],
                    );
                    // Equal character counts can have different widths during a live refresh.
                    let narrow = measure(cx, handle, hwnd, vec!["iiiiiiiiiiiiiiii".into()]);
                    let wide = measure(cx, handle, hwnd, vec!["WWWWWWWWWWWWWWWW".into()]);
                    cx.update(|cx| {
                        destroy(cx);
                        cx.quit();
                    })
                    .unwrap();
                    tx.send([first, narrow, wide]).unwrap();
                })
                .detach();
            });
    });
    let results = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
    for (viewport, client) in results {
        assert_eq!(viewport, client);
    }
    let [(_, first), (_, narrow), (_, wide)] = results;
    assert!(first.1 > 60 && first.1 > narrow.1);
    assert!(wide.0 > narrow.0);
}
