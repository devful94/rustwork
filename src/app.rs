//! Ultra-lightweight native Rust GPU UI (`eframe` + `egui` + `glow`).
//! Designed to match the atmospheric dark Bento layout (slate-navy canvas, orange active glow,
//! emerald efficiency arc, copper-amber Pomodoro dial, hero workspace hub, 2x2 tinted tiles,
//! and rounded weekly chart) with zero browser/WebView overhead (~15-30 MB RAM).

use crate::math_eval;
use crate::models::{
    self, AppShortcut, BookmarkItem, LauncherState, LedgerTx, NoteItem, QuickFolder,
    ReminderItem, RoutineItem, Section,
};
use crate::persian_text::{
    fa, format_money_fa, gregorian_to_jalali, jalali_month_name, normalize_search, to_fa_digits,
};
use crate::phone_sync::{PhoneSyncServer, SyncMessage};
use crate::vault::{self, VaultEntry};
use crate::win32_shell::{self, RunningWindow, WifiNetwork};
use chrono::{Datelike, Local, Timelike};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Vec2,
};
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{Disks, Pid, ProcessesToUpdate, System};

// Atmospheric Bento color tokens matching the dark reference design.
struct Palette {
    canvas: Color32,
    sidebar: Color32,
    card: Color32,
    card_soft: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    orange: Color32,
    orange_deep: Color32,
    emerald: Color32,
    teal: Color32,
    cyan: Color32,
    purple: Color32,
    amber: Color32,
    danger: Color32,
    input_bg: Color32,
}

impl Palette {
    fn from_theme(dark: bool) -> Self {
        if dark {
            Self {
                canvas: Color32::from_rgb(11, 16, 24),
                sidebar: Color32::from_rgb(16, 24, 38),
                card: Color32::from_rgb(19, 28, 43),
                card_soft: Color32::from_rgb(24, 35, 52),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                text: Color32::from_rgb(241, 245, 249),
                muted: Color32::from_rgb(148, 163, 184),
                orange: Color32::from_rgb(249, 115, 22),
                orange_deep: Color32::from_rgb(234, 88, 12),
                emerald: Color32::from_rgb(34, 197, 94),
                teal: Color32::from_rgb(45, 212, 191),
                cyan: Color32::from_rgb(56, 189, 248),
                purple: Color32::from_rgb(139, 92, 246),
                amber: Color32::from_rgb(245, 158, 11),
                danger: Color32::from_rgb(248, 113, 113),
                input_bg: Color32::from_rgb(12, 18, 28),
            }
        } else {
            Self {
                canvas: Color32::from_rgb(241, 245, 249),
                sidebar: Color32::from_rgb(255, 255, 255),
                card: Color32::from_rgb(255, 255, 255),
                card_soft: Color32::from_rgb(248, 250, 252),
                border: Color32::from_rgba_unmultiplied(15, 23, 42, 28),
                text: Color32::from_rgb(15, 23, 42),
                muted: Color32::from_rgb(71, 85, 105),
                orange: Color32::from_rgb(234, 88, 12),
                orange_deep: Color32::from_rgb(194, 65, 12),
                emerald: Color32::from_rgb(22, 163, 74),
                teal: Color32::from_rgb(13, 148, 136),
                cyan: Color32::from_rgb(2, 132, 199),
                purple: Color32::from_rgb(124, 58, 237),
                amber: Color32::from_rgb(217, 119, 6),
                danger: Color32::from_rgb(220, 38, 38),
                input_bg: Color32::from_rgb(241, 245, 249),
            }
        }
    }
}

#[derive(Debug, Clone)]
struct DirEntryRow {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileSort {
    Name,
    Size,
    Type,
}

pub struct MizkarApp {
    state: LauncherState,
    section: Section,
    hotkey_flag: Arc<AtomicBool>,

    // Telemetry (lightweight periodic refresh)
    sys: System,
    current_pid: Option<Pid>,
    last_metrics_at: Instant,
    last_disk_at: Instant,
    last_windows_at: Instant,
    cpu_pct: f32,
    ram_pct: f32,
    app_ram_mb: f32,
    disk_pct: f32,
    uptime_label: String,
    spark_history: Vec<f32>,
    open_windows: Vec<RunningWindow>,
    fullscreen_busy: bool,

    // Toast feedback
    toast: Option<(String, Instant)>,

    // Spotlight overlay
    spotlight_open: bool,
    spotlight_query: String,

    // Home Pomodoro dial
    pomo_running: bool,
    pomo_remaining_secs: u64,
    last_pomo_tick: Instant,

    // Quick add forms on Home
    new_app_name: String,
    new_app_target: String,
    new_reminder_text: String,
    new_reminder_time: String,
    new_bookmark_title: String,
    new_bookmark_url: String,
    new_routine_name: String,
    new_routine_targets: String,
    new_ws_name: String,

    // File Manager state
    fm_dir: PathBuf,
    fm_entries: Vec<DirEntryRow>,
    fm_sort: FileSort,
    fm_filter: String,
    fm_selected: Option<PathBuf>,
    fm_new_name: String,
    fm_rename_buf: String,
    fm_clipboard_path: Option<(PathBuf, bool)>, // (path, is_cut)
    fm_editor_path: Option<PathBuf>,
    fm_editor_text: String,

    // Notes state
    note_search: String,
    note_active_id: Option<String>,
    note_draft_title: String,
    note_draft_body: String,

    // Finance & Calculator state
    calc_expr: String,
    calc_result: Option<f64>,
    tx_title: String,
    tx_amount: String,
    tx_kind: String,

    // Vault state
    vault_pass_input: String,
    vault_confirm_input: String,
    vault_unlocked: bool,
    vault_master_cached: String,
    vault_entries: Vec<VaultEntry>,
    vault_last_activity: Instant,
    vault_reveal_id: Option<String>,
    vault_new_title: String,
    vault_new_user: String,
    vault_new_secret: String,
    vault_new_url: String,
    vault_new_note: String,

    // Network & Phone Sync state
    local_ip: String,
    internet_ok: Option<bool>,
    wifi_results: Arc<Mutex<Vec<WifiNetwork>>>,
    wifi_scanning: Arc<AtomicBool>,
    sync_server: Option<PhoneSyncServer>,
    sync_send_buf: String,
}

impl MizkarApp {
    pub fn new(cc: &eframe::CreationContext<'_>, hotkey_flag: Arc<AtomicBool>) -> Self {
        let state = models::load_state();
        let initial_dir = state
            .folders
            .first()
            .map(|f| PathBuf::from(&f.path))
            .filter(|p| p.exists())
            .unwrap_or_else(|| PathBuf::from(models::home_dir_string()));

        let mut sys = System::new();
        sys.refresh_memory();
        sys.refresh_cpu_all();
        let current_pid = sysinfo::get_current_pid().ok();
        if let Some(pid) = current_pid {
            sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        }

        let pomo_mins = state.settings.pomodoro_minutes.max(1) as u64;
        let first_note = state.notes.first().cloned();

        // Apply initial safe display reservation only if explicitly enabled by user.
        if state.settings.appbar_dock_enabled {
            win32_shell::set_appbar_bottom_reservation(true, state.settings.appbar_height_px);
        }
        if state.settings.replace_taskbar {
            win32_shell::set_windows_taskbar_visible(false);
        }

        let mut app = Self {
            state,
            section: Section::Home,
            hotkey_flag,
            sys,
            current_pid,
            last_metrics_at: Instant::now() - Duration::from_secs(10),
            last_disk_at: Instant::now() - Duration::from_secs(60),
            last_windows_at: Instant::now() - Duration::from_secs(10),
            cpu_pct: 0.0,
            ram_pct: 0.0,
            app_ram_mb: 18.0,
            disk_pct: 0.0,
            uptime_label: "00:00".into(),
            spark_history: vec![12.0, 18.0, 14.0, 22.0, 17.0, 25.0, 20.0, 16.0, 19.0, 15.0],
            open_windows: Vec::new(),
            fullscreen_busy: false,
            toast: None,
            spotlight_open: false,
            spotlight_query: String::new(),
            pomo_running: false,
            pomo_remaining_secs: pomo_mins * 60,
            last_pomo_tick: Instant::now(),
            new_app_name: String::new(),
            new_app_target: String::new(),
            new_reminder_text: String::new(),
            new_reminder_time: "18:00".into(),
            new_bookmark_title: String::new(),
            new_bookmark_url: String::new(),
            new_routine_name: String::new(),
            new_routine_targets: String::new(),
            new_ws_name: String::new(),
            fm_dir: initial_dir,
            fm_entries: Vec::new(),
            fm_sort: FileSort::Name,
            fm_filter: String::new(),
            fm_selected: None,
            fm_new_name: String::new(),
            fm_rename_buf: String::new(),
            fm_clipboard_path: None,
            fm_editor_path: None,
            fm_editor_text: String::new(),
            note_search: String::new(),
            note_active_id: first_note.as_ref().map(|n| n.id.clone()),
            note_draft_title: first_note.as_ref().map(|n| n.title.clone()).unwrap_or_default(),
            note_draft_body: first_note.as_ref().map(|n| n.body.clone()).unwrap_or_default(),
            calc_expr: String::new(),
            calc_result: None,
            tx_title: String::new(),
            tx_amount: String::new(),
            tx_kind: "expense".into(),
            vault_pass_input: String::new(),
            vault_confirm_input: String::new(),
            vault_unlocked: false,
            vault_master_cached: String::new(),
            vault_entries: Vec::new(),
            vault_last_activity: Instant::now(),
            vault_reveal_id: None,
            vault_new_title: String::new(),
            vault_new_user: String::new(),
            vault_new_secret: String::new(),
            vault_new_url: String::new(),
            vault_new_note: String::new(),
            local_ip: win32_shell::get_local_ip(),
            internet_ok: None,
            wifi_results: Arc::new(Mutex::new(Vec::new())),
            wifi_scanning: Arc::new(AtomicBool::new(false)),
            sync_server: None,
            sync_send_buf: String::new(),
        };

        app.apply_egui_visuals(&cc.egui_ctx);
        app.refresh_dir();
        app.refresh_metrics();
        app
    }

    fn apply_egui_visuals(&self, ctx: &egui::Context) {
        let p = Palette::from_theme(self.state.settings.dark_theme);
        let mut visuals = if self.state.settings.dark_theme {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = p.canvas;
        visuals.window_fill = p.card;
        visuals.faint_bg_color = p.card_soft;
        visuals.extreme_bg_color = p.input_bg;
        visuals.selection.bg_fill = p.orange.linear_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, p.orange);
        visuals.widgets.noninteractive.bg_fill = p.card;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        visuals.widgets.inactive.bg_fill = p.card_soft;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
        visuals.widgets.inactive.rounding = Rounding::same(10.0);
        visuals.widgets.hovered.bg_fill = p.orange.linear_multiply(0.22);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.orange);
        visuals.widgets.hovered.rounding = Rounding::same(10.0);
        visuals.widgets.active.bg_fill = p.orange;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.widgets.active.rounding = Rounding::same(10.0);
        ctx.set_visuals(visuals);
    }

    fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn persist(&mut self) {
        if let Err(e) = models::save_state(&self.state) {
            self.notify(format!("خطا در ذخیره: {e}"));
        }
    }

    fn copy_clipboard(&mut self, text: &str) {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(text.to_string());
            self.notify("در حافظه کپی شد.");
        }
    }

    fn refresh_metrics(&mut self) {
        if self.last_metrics_at.elapsed() >= Duration::from_secs(2) {
            self.last_metrics_at = Instant::now();
            self.sys.refresh_cpu_all();
            self.sys.refresh_memory();
            if let Some(pid) = self.current_pid {
                self.sys
                    .refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
                if let Some(proc_info) = self.sys.process(pid) {
                    self.app_ram_mb = (proc_info.memory() as f32) / (1024.0 * 1024.0);
                }
            }
            self.cpu_pct = self.sys.global_cpu_usage().clamp(0.0, 100.0);
            let total_mem = self.sys.total_memory().max(1) as f32;
            let used_mem = self.sys.used_memory() as f32;
            self.ram_pct = ((used_mem / total_mem) * 100.0).clamp(0.0, 100.0);
            let up = System::uptime();
            let hrs = up / 3600;
            let mins = (up % 3600) / 60;
            self.uptime_label = format!("{hrs:02}:{mins:02}");
            self.spark_history.push(self.cpu_pct.max(3.0));
            if self.spark_history.len() > 16 {
                self.spark_history.remove(0);
            }
            self.fullscreen_busy = win32_shell::is_fullscreen_busy();
        }

        if self.last_disk_at.elapsed() >= Duration::from_secs(18) {
            self.last_disk_at = Instant::now();
            let disks = Disks::new_with_refreshed_list();
            let mut total = 0u64;
            let mut avail = 0u64;
            for d in disks.list() {
                total = total.saturating_add(d.total_space());
                avail = avail.saturating_add(d.available_space());
            }
            if total > 0 {
                self.disk_pct = (((total.saturating_sub(avail)) as f64 / total as f64) * 100.0)
                    as f32;
            }
        }

        if self.last_windows_at.elapsed() >= Duration::from_secs(3) {
            self.last_windows_at = Instant::now();
            self.open_windows = win32_shell::list_open_windows();
        }
    }

    fn refresh_dir(&mut self) {
        let mut rows = Vec::new();
        if let Ok(rd) = fs::read_dir(&self.fm_dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                let meta = entry.metadata().ok();
                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size_bytes = if is_dir {
                    0
                } else {
                    meta.as_ref().map(|m| m.len()).unwrap_or(0)
                };
                let name = entry.file_name().to_string_lossy().to_string();
                rows.push(DirEntryRow {
                    name,
                    path,
                    is_dir,
                    size_bytes,
                });
            }
        }
        let sort_mode = self.fm_sort;
        rows.sort_by(|a, b| {
            b.is_dir.cmp(&a.is_dir).then_with(|| match sort_mode {
                FileSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                FileSort::Size => b.size_bytes.cmp(&a.size_bytes),
                FileSort::Type => {
                    let ea = a.path.extension().and_then(|s| s.to_str()).unwrap_or("");
                    let eb = b.path.extension().and_then(|s| s.to_str()).unwrap_or("");
                    ea.cmp(eb).then_with(|| a.name.cmp(&b.name))
                }
            })
        });
        self.fm_entries = rows;
    }

    fn card_frame(p: &Palette, fill: Color32, rounding: f32) -> egui::Frame {
        egui::Frame::none()
            .fill(fill)
            .stroke(Stroke::new(1.0, p.border))
            .rounding(Rounding::same(rounding))
            .inner_margin(egui::Margin::same(14.0))
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context, p: &Palette) {
        egui::SidePanel::left("mizkar_nav_rail")
            .resizable(false)
            .exact_width(104.0)
            .frame(
                egui::Frame::none()
                    .fill(p.sidebar)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(egui::Margin::symmetric(10.0, 14.0)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    // Brand ember mark
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(42.0, 42.0), Sense::hover());
                    ui.painter().rect_filled(rect, Rounding::same(13.0), p.orange_deep);
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "M",
                        FontId::proportional(20.0),
                        Color32::WHITE,
                    );
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(fa("میزکار")).size(12.5).strong().color(p.text));
                    ui.add_space(16.0);

                    let items: &[(Section, &str, &str)] = &[
                        (Section::Home, "⌂", "خانه"),
                        (Section::Folders, "▦", "پوشه‌ها"),
                        (Section::Notes, "✎", "یادداشت"),
                        (Section::Finance, "◈", "مالی"),
                        (Section::Vault, "⚿", "گاوصندوق"),
                        (Section::Network, "◉", "شبکه"),
                        (Section::Settings, "⚙", "تنظیمات"),
                    ];

                    for (sec, glyph, label) in items {
                        let active = self.section == *sec;
                        let desired = Vec2::new(80.0, 56.0);
                        let (r, resp) = ui.allocate_exact_size(desired, Sense::click());
                        let fill = if active {
                            p.orange
                        } else if resp.hovered() {
                            Color32::from_rgba_unmultiplied(249, 115, 22, 32)
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect_filled(r, Rounding::same(14.0), fill);
                        let fg = if active { Color32::WHITE } else { p.muted };
                        ui.painter().text(
                            Pos2::new(r.center().x, r.top() + 20.0),
                            Align2::CENTER_CENTER,
                            glyph,
                            FontId::proportional(17.0),
                            fg,
                        );
                        ui.painter().text(
                            Pos2::new(r.center().x, r.bottom() - 14.0),
                            Align2::CENTER_CENTER,
                            fa(label),
                            FontId::proportional(11.0),
                            fg,
                        );
                        if resp.clicked() {
                            self.section = *sec;
                        }
                        ui.add_space(6.0);
                    }
                });
            });
    }

    fn draw_topbar(&mut self, ctx: &egui::Context, p: &Palette) {
        egui::TopBottomPanel::top("mizkar_topbar")
            .exact_height(62.0)
            .frame(
                egui::Frame::none()
                    .fill(p.canvas)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(egui::Margin::symmetric(18.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(fa("میزکار • لانچر بومی Rust"))
                                .size(16.0)
                                .strong()
                                .color(p.text),
                        );
                        let wa = win32_shell::get_primary_work_area();
                        ui.label(
                            egui::RichText::new(fa(&format!(
                                "بدون تداخل با ویندوز • فضای کاری {}×{}",
                                to_fa_digits(&wa.width().to_string()),
                                to_fa_digits(&wa.height().to_string())
                            )))
                            .size(11.0)
                            .color(p.muted),
                        );
                    });

                    ui.add_space(20.0);

                    // Centered Spotlight pill button
                    let search_btn = egui::Button::new(
                        egui::RichText::new(fa("⌕  جستجوی سریع برنامه، پوشه، محاسبه…  (Alt+Space)"))
                            .size(12.5)
                            .color(p.muted),
                    )
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.border))
                    .rounding(Rounding::same(99.0))
                    .min_size(Vec2::new(310.0, 36.0));
                    if ui.add(search_btn).clicked() {
                        self.spotlight_open = true;
                        self.spotlight_query.clear();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Minimize button
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("—").color(p.text))
                                    .fill(p.card)
                                    .rounding(Rounding::same(10.0)),
                            )
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        // Theme toggle
                        let theme_label = if self.state.settings.dark_theme { "☀" } else { "☾" };
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(theme_label).color(p.orange))
                                    .fill(p.card)
                                    .rounding(Rounding::same(10.0)),
                            )
                            .on_hover_text(fa("تغییر پوسته روشن / تیره"))
                            .clicked()
                        {
                            self.state.settings.dark_theme = !self.state.settings.dark_theme;
                            self.apply_egui_visuals(ctx);
                            self.persist();
                        }

                        // Live Rust process RAM badge
                        let ram_text = format!(
                            "RAM {:.1} MB",
                            self.app_ram_mb.max(1.0)
                        );
                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(34, 197, 94, 34))
                            .stroke(Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(34, 197, 94, 95),
                            ))
                            .rounding(Rounding::same(99.0))
                            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(ram_text)
                                        .size(11.5)
                                        .strong()
                                        .color(p.emerald),
                                );
                            });
                    });
                });
            });
    }

    fn draw_bottom_dock(&mut self, ctx: &egui::Context, p: &Palette) {
        if !self.state.settings.appbar_dock_enabled {
            return;
        }
        // Automatically yield screen space when a fullscreen game/video runs.
        if self.state.settings.hide_on_fullscreen && self.fullscreen_busy {
            return;
        }
        egui::TopBottomPanel::bottom("mizkar_safe_dock")
            .exact_height(48.0)
            .frame(
                egui::Frame::none()
                    .fill(p.sidebar)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(egui::Margin::symmetric(14.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        egui::RichText::new(fa("پنجره‌های باز:"))
                            .size(11.5)
                            .color(p.muted),
                    );
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for w in self.open_windows.clone().into_iter().take(12) {
                                let lbl: String = w.process_hint.chars().take(14).collect();
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(fa(&lbl)).size(11.5).color(p.text),
                                        )
                                        .fill(p.card_soft)
                                        .rounding(Rounding::same(10.0)),
                                    )
                                    .clicked()
                                {
                                    win32_shell::toggle_window_focus(w.hwnd);
                                }
                            }
                        });
                    });
                });
            });
    }

    fn draw_home(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let now = Local::now();
        let (jy, jm, jd) = gregorian_to_jalali(now.year(), now.month(), now.day());
        let date_fa = format!(
            "{} {} {}",
            to_fa_digits(&jd.to_string()),
            jalali_month_name(jm),
            to_fa_digits(&jy.to_string())
        );
        let clock_fa = to_fa_digits(&format!("{:02}:{:02}", now.hour(), now.minute()));

        ui.columns(2, |cols| {
            // LEFT COLUMN — Atmospheric Bento stack (Twilight Clock, Emerald Efficiency Arc, Copper Pomodoro Dial)
            cols[0].vertical(|ui| {
                // 1) Twilight Clock & Live Telemetry Card
                let twilight_fill = if self.state.settings.dark_theme {
                    Color32::from_rgb(20, 34, 56)
                } else {
                    p.card
                };
                Self::card_frame(p, twilight_fill, 20.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(fa("●  داشبورد زنده سیستم"))
                                .size(12.0)
                                .color(p.orange),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(fa(&date_fa)).size(12.0).color(p.muted));
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(clock_fa)
                                .size(38.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(fa("روشن‌بودن سیستم"))
                                    .size(11.0)
                                    .color(p.muted),
                            );
                            ui.label(
                                egui::RichText::new(to_fa_digits(&self.uptime_label))
                                    .size(14.5)
                                    .strong()
                                    .color(p.cyan),
                            );
                        });
                    });
                    ui.add_space(8.0);
                    ui.columns(3, |m| {
                        self.mini_metric(&mut m[0], p, "CPU", self.cpu_pct, p.orange);
                        self.mini_metric(&mut m[1], p, "RAM", self.ram_pct, p.cyan);
                        self.mini_metric(&mut m[2], p, "دیسک", self.disk_pct, p.emerald);
                    });
                });

                ui.add_space(12.0);

                // 2) Emerald Efficiency Arc & Sparkline Card
                let emerald_fill = if self.state.settings.dark_theme {
                    Color32::from_rgb(13, 47, 36)
                } else {
                    p.card
                };
                Self::card_frame(p, emerald_fill, 20.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(fa("بهینه‌سازی حافظه"))
                                    .size(15.0)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.label(
                                egui::RichText::new(fa("موتور بومی بدون Chromium"))
                                    .size(11.5)
                                    .color(p.muted),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgba_unmultiplied(34, 197, 94, 48))
                                .rounding(Rounding::same(99.0))
                                .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(fa("سبک و سریع"))
                                            .size(11.0)
                                            .strong()
                                            .color(p.emerald),
                                    );
                                });
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let health = (100.0 - (self.cpu_pct * 0.4 + self.ram_pct * 0.3))
                            .clamp(12.0, 99.0);
                        let (arc_rect, _) =
                            ui.allocate_exact_size(Vec2::new(150.0, 108.0), Sense::hover());
                        self.paint_gauge_arc(
                            ui.painter(),
                            arc_rect,
                            health / 100.0,
                            p.emerald,
                            &to_fa_digits(&format!("{health:.0}%")),
                            &fa("کارایی لحظه‌ای"),
                            p.text,
                            p.muted,
                        );

                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(fa("مصرف رم لانچر"))
                                    .size(11.0)
                                    .color(p.muted),
                            );
                            ui.label(
                                egui::RichText::new(format!("{:.1} MB", self.app_ram_mb.max(1.0)))
                                    .size(17.0)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(4.0);
                            let (sp_rect, _) =
                                ui.allocate_exact_size(Vec2::new(160.0, 46.0), Sense::hover());
                            self.paint_sparkline(ui.painter(), sp_rect, p.emerald);
                        });
                    });
                });

                ui.add_space(12.0);

                // 3) Copper-Amber Pomodoro Circular Dial
                let amber_fill = if self.state.settings.dark_theme {
                    Color32::from_rgb(48, 31, 18)
                } else {
                    p.card
                };
                Self::card_frame(p, amber_fill, 20.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(fa("تایمر تمرکز (Pomodoro)"))
                                .size(15.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(fa(if self.pomo_running {
                                            "توقف"
                                        } else {
                                            "شروع"
                                        }))
                                        .size(11.5)
                                        .color(Color32::WHITE),
                                    )
                                    .fill(p.orange)
                                    .rounding(Rounding::same(99.0)),
                                )
                                .clicked()
                            {
                                self.pomo_running = !self.pomo_running;
                                self.last_pomo_tick = Instant::now();
                            }
                            if ui
                                .add(
                                    egui::Button::new(egui::RichText::new(fa("بازنشانی")).size(11.0))
                                        .fill(p.card_soft)
                                        .rounding(Rounding::same(99.0)),
                                )
                                .clicked()
                            {
                                self.pomo_running = false;
                                self.pomo_remaining_secs =
                                    self.state.settings.pomodoro_minutes.max(1) as u64 * 60;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal_centered(|ui| {
                        if ui
                            .add_sized(
                                [36.0, 36.0],
                                egui::Button::new(egui::RichText::new("−").size(18.0))
                                    .fill(p.card_soft)
                                    .rounding(Rounding::same(99.0)),
                            )
                            .clicked()
                        {
                            self.state.settings.pomodoro_minutes =
                                self.state.settings.pomodoro_minutes.saturating_sub(5).max(5);
                            if !self.pomo_running {
                                self.pomo_remaining_secs =
                                    self.state.settings.pomodoro_minutes as u64 * 60;
                            }
                            self.persist();
                        }

                        let mins = self.pomo_remaining_secs / 60;
                        let secs = self.pomo_remaining_secs % 60;
                        let total = (self.state.settings.pomodoro_minutes.max(1) as u64 * 60)
                            .max(1) as f32;
                        let frac = (self.pomo_remaining_secs as f32 / total).clamp(0.0, 1.0);
                        let (dial_rect, _) =
                            ui.allocate_exact_size(Vec2::new(190.0, 118.0), Sense::hover());
                        self.paint_gauge_arc(
                            ui.painter(),
                            dial_rect,
                            frac,
                            p.orange,
                            &to_fa_digits(&format!("{mins:02}:{secs:02}")),
                            &fa(if self.pomo_running { "در حال تمرکز" } else { "آماده شروع" }),
                            p.text,
                            p.muted,
                        );

                        if ui
                            .add_sized(
                                [36.0, 36.0],
                                egui::Button::new(egui::RichText::new("+").size(18.0))
                                    .fill(p.card_soft)
                                    .rounding(Rounding::same(99.0)),
                            )
                            .clicked()
                        {
                            self.state.settings.pomodoro_minutes =
                                (self.state.settings.pomodoro_minutes + 5).min(90);
                            if !self.pomo_running {
                                self.pomo_remaining_secs =
                                    self.state.settings.pomodoro_minutes as u64 * 60;
                            }
                            self.persist();
                        }
                    });
                });
            });

            // RIGHT COLUMN — Hero Workspace Hub + 2x2 Tinted Quick Tiles + Weekly Rounded Bar Chart
            cols[1].vertical(|ui| {
                // Hero Workspace Hub
                Self::card_frame(p, p.card, 20.0).show(ui, |ui| {
                    // Workspace tabs pill bar
                    ui.horizontal_wrapped(|ui| {
                        let ws_list = self.state.workspaces.clone();
                        for ws in ws_list {
                            let active = self.state.active_workspace_id == ws.id;
                            let btn = egui::Button::new(
                                egui::RichText::new(fa(&ws.name))
                                    .size(12.0)
                                    .color(if active { Color32::WHITE } else { p.muted }),
                            )
                            .fill(if active { p.orange } else { p.card_soft })
                            .rounding(Rounding::same(99.0));
                            if ui.add(btn).clicked() {
                                self.state.active_workspace_id = ws.id;
                                self.persist();
                            }
                        }
                    });

                    ui.add_space(10.0);

                    // Active workspace apps grid
                    let active_ws = self.state.active_workspace_id.clone();
                    let apps: Vec<AppShortcut> = self
                        .state
                        .apps
                        .iter()
                        .filter(|a| a.workspace_id == active_ws)
                        .cloned()
                        .collect();

                    ui.horizontal_wrapped(|ui| {
                        for app_item in &apps {
                            let tile = egui::Button::new(
                                egui::RichText::new(fa(&format!("↗  {}", app_item.name)))
                                    .size(12.5)
                                    .strong()
                                    .color(p.text),
                            )
                            .fill(p.card_soft)
                            .stroke(Stroke::new(1.0, p.border))
                            .rounding(Rounding::same(14.0))
                            .min_size(Vec2::new(146.0, 44.0));
                            if ui
                                .add(tile)
                                .on_hover_text(&app_item.target)
                                .clicked()
                            {
                                if let Err(e) = win32_shell::open_target(&app_item.target) {
                                    self.notify(e);
                                } else {
                                    self.notify(format!("اجرا شد: {}", app_item.name));
                                }
                            }
                        }
                    });

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // Quick add shortcut row
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [115.0, 28.0],
                            egui::TextEdit::singleline(&mut self.new_app_name)
                                .hint_text(fa("نام برنامه")),
                        );
                        ui.add_sized(
                            [145.0, 28.0],
                            egui::TextEdit::singleline(&mut self.new_app_target)
                                .hint_text("calc.exe / https://..."),
                        );
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(fa("+ افزودن")).color(Color32::WHITE),
                                )
                                .fill(p.orange)
                                .rounding(Rounding::same(10.0)),
                            )
                            .clicked()
                            && !self.new_app_name.trim().is_empty()
                            && !self.new_app_target.trim().is_empty()
                        {
                            self.state.apps.push(AppShortcut {
                                id: models::new_id("app"),
                                workspace_id: active_ws,
                                name: self.new_app_name.trim().to_string(),
                                target: self.new_app_target.trim().to_string(),
                                pinned: true,
                            });
                            self.new_app_name.clear();
                            self.new_app_target.clear();
                            self.persist();
                            self.notify("میانبر جدید اضافه شد.");
                        }
                    });
                });

                ui.add_space(12.0);

                // 2x2 Tinted Quick Action Tiles
                ui.columns(2, |row| {
                    self.quick_tile(
                        &mut row[0],
                        p,
                        Color32::from_rgb(59, 36, 18),
                        p.orange,
                        "پخش / توقف رسانه",
                        "کنترل سریع موزیک و ویدیو",
                        "اجرا",
                        |app| win32_shell::send_media_key("play_pause"),
                    );
                    self.quick_tile(
                        &mut row[1],
                        p,
                        Color32::from_rgb(16, 48, 56),
                        p.teal,
                        "داک پایین (AppBar)",
                        if self.state.settings.appbar_dock_enabled {
                            "فعال و رزروشده"
                        } else {
                            "خاموش — صفر تداخل"
                        },
                        if self.state.settings.appbar_dock_enabled {
                            "خاموش"
                        } else {
                            "فعال"
                        },
                        |app| {
                            let next = !app.state.settings.appbar_dock_enabled;
                            app.state.settings.appbar_dock_enabled = next;
                            win32_shell::set_appbar_bottom_reservation(
                                next,
                                app.state.settings.appbar_height_px,
                            );
                            app.persist();
                            app.notify(if next {
                                "نوار داک با رزرو ایمن AppBar فعال شد."
                            } else {
                                "نوار داک خاموش و فضای ویندوز آزاد شد."
                            });
                        },
                    );
                });
                ui.add_space(8.0);
                ui.columns(2, |row| {
                    self.quick_tile(
                        &mut row[0],
                        p,
                        Color32::from_rgb(38, 28, 64),
                        p.purple,
                        "بی‌صدا کردن سیستم",
                        "Mute / Unmute فوری",
                        "تغییر",
                        |_app| win32_shell::send_media_key("mute"),
                    );
                    self.quick_tile(
                        &mut row[1],
                        p,
                        Color32::from_rgb(18, 49, 41),
                        p.emerald,
                        "قفل کردن ویندوز",
                        "LockWorkStation فوری",
                        "قفل",
                        |app| {
                            if let Err(e) = win32_shell::power_action("lock") {
                                app.notify(e);
                            }
                        },
                    );
                });

                ui.add_space(12.0);

                // Weekly Rounded Bar Chart
                Self::card_frame(p, p.card, 20.0).show(ui, |ui| {
                    let sum: f32 = self.state.weekly_focus_hours.iter().sum();
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(fa("آمار تمرکز هفتگی"))
                                .size(14.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(fa(&format!(
                                    "{} ساعت",
                                    to_fa_digits(&format!("{sum:.1}"))
                                )))
                                .size(13.0)
                                .strong()
                                .color(p.orange),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    let (chart_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 98.0), Sense::hover());
                    self.paint_weekly_bars(ui.painter(), chart_rect, p);
                });
            });
        });

        ui.add_space(12.0);

        // Second row: Quick Folders, Routines, Bookmarks, Reminders
        ui.columns(2, |c| {
            Self::card_frame(p, p.card, 18.0).show(&mut c[0], |ui| {
                ui.label(
                    egui::RichText::new(fa("یادآورهای امروز"))
                        .size(14.0)
                        .strong()
                        .color(p.text),
                );
                ui.add_space(6.0);
                let mut remove_id = None;
                let mut changed = false;
                for rem in &mut self.state.reminders {
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut rem.done, "").changed() {
                            changed = true;
                        }
                        let txt = if rem.done {
                            egui::RichText::new(fa(&rem.text))
                                .strikethrough()
                                .color(p.muted)
                        } else {
                            egui::RichText::new(fa(&rem.text)).color(p.text)
                        };
                        ui.label(txt);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                remove_id = Some(rem.id.clone());
                            }
                            ui.label(
                                egui::RichText::new(to_fa_digits(&rem.time_label))
                                    .size(11.0)
                                    .color(p.amber),
                            );
                        });
                    });
                }
                if let Some(id) = remove_id {
                    self.state.reminders.retain(|r| r.id != id);
                    changed = true;
                }
                if changed {
                    self.persist();
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [165.0, 26.0],
                        egui::TextEdit::singleline(&mut self.new_reminder_text)
                            .hint_text(fa("یادآور جدید...")),
                    );
                    ui.add_sized(
                        [62.0, 26.0],
                        egui::TextEdit::singleline(&mut self.new_reminder_time),
                    );
                    if ui.button(fa("+ ثبت")).clicked() && !self.new_reminder_text.trim().is_empty()
                    {
                        self.state.reminders.push(ReminderItem {
                            id: models::new_id("rm"),
                            text: self.new_reminder_text.trim().to_string(),
                            time_label: self.new_reminder_time.trim().to_string(),
                            done: false,
                        });
                        self.new_reminder_text.clear();
                        self.persist();
                    }
                });
            });

            Self::card_frame(p, p.card, 18.0).show(&mut c[1], |ui| {
                ui.label(
                    egui::RichText::new(fa("روتین‌ها و نشانک‌های سریع"))
                        .size(14.0)
                        .strong()
                        .color(p.text),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for rt in self.state.routines.clone() {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(fa(&format!("▶ {}", rt.name)))
                                        .color(Color32::WHITE),
                                )
                                .fill(p.orange_deep)
                                .rounding(Rounding::same(99.0)),
                            )
                            .clicked()
                        {
                            for t in &rt.targets {
                                let _ = win32_shell::open_target(t);
                            }
                            self.notify(format!("روتین «{}» اجرا شد.", rt.name));
                        }
                    }
                    for bm in self.state.bookmarks.clone() {
                        if ui
                            .add(
                                egui::Button::new(fa(&format!("🔗 {}", bm.title)))
                                    .fill(p.card_soft)
                                    .rounding(Rounding::same(99.0)),
                            )
                            .clicked()
                        {
                            let _ = win32_shell::open_target(&bm.url);
                        }
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [95.0, 26.0],
                        egui::TextEdit::singleline(&mut self.new_bookmark_title)
                            .hint_text(fa("عنوان سایت")),
                    );
                    ui.add_sized(
                        [135.0, 26.0],
                        egui::TextEdit::singleline(&mut self.new_bookmark_url)
                            .hint_text("https://..."),
                    );
                    if ui.button(fa("+ نشانک")).clicked()
                        && !self.new_bookmark_title.trim().is_empty()
                        && !self.new_bookmark_url.trim().is_empty()
                    {
                        self.state.bookmarks.push(BookmarkItem {
                            id: models::new_id("bm"),
                            title: self.new_bookmark_title.trim().to_string(),
                            url: self.new_bookmark_url.trim().to_string(),
                        });
                        self.new_bookmark_title.clear();
                        self.new_bookmark_url.clear();
                        self.persist();
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [95.0, 26.0],
                        egui::TextEdit::singleline(&mut self.new_routine_name)
                            .hint_text(fa("نام روتین")),
                    );
                    ui.add_sized(
                        [135.0, 26.0],
                        egui::TextEdit::singleline(&mut self.new_routine_targets)
                            .hint_text("notepad.exe, calc.exe"),
                    );
                    if ui.button(fa("+ روتین")).clicked()
                        && !self.new_routine_name.trim().is_empty()
                        && !self.new_routine_targets.trim().is_empty()
                    {
                        let targets = self
                            .new_routine_targets
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        self.state.routines.push(RoutineItem {
                            id: models::new_id("rt"),
                            name: self.new_routine_name.trim().to_string(),
                            targets,
                        });
                        self.new_routine_name.clear();
                        self.new_routine_targets.clear();
                        self.persist();
                    }
                });
            });
        });

        // Quick Workspace creation line
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(fa("ساخت فضای کاری جدید:")).size(12.0).color(p.muted));
            ui.add_sized(
                [170.0, 26.0],
                egui::TextEdit::singleline(&mut self.new_ws_name).hint_text(fa("مثلاً طراحی")),
            );
            if ui.button(fa("+ ایجاد")).clicked() && !self.new_ws_name.trim().is_empty() {
                let id = models::new_id("ws");
                self.state.workspaces.push(models::Workspace {
                    id: id.clone(),
                    name: self.new_ws_name.trim().to_string(),
                    subtitle: "سفارشی".into(),
                    accent_hex: "#F97316".into(),
                });
                self.state.active_workspace_id = id;
                self.new_ws_name.clear();
                self.persist();
            }
        });
    }

    fn mini_metric(&self, ui: &mut egui::Ui, p: &Palette, label: &str, pct: f32, color: Color32) {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(fa(label)).size(11.0).color(p.muted));
            ui.label(
                egui::RichText::new(to_fa_digits(&format!("{pct:.0}%")))
                    .size(14.5)
                    .strong()
                    .color(color),
            );
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn quick_tile<F>(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        dark_tint: Color32,
        accent: Color32,
        title: &str,
        subtitle: &str,
        action_label: &str,
        on_click: F,
    ) where
        F: FnOnce(&mut Self),
    {
        let fill = if self.state.settings.dark_theme {
            dark_tint
        } else {
            p.card
        };
        Self::card_frame(p, fill, 16.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(fa(title))
                            .size(13.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.label(egui::RichText::new(fa(subtitle)).size(11.0).color(p.muted));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(fa(action_label))
                                    .size(11.0)
                                    .color(Color32::WHITE),
                            )
                            .fill(accent)
                            .rounding(Rounding::same(99.0)),
                        )
                        .clicked()
                    {
                        on_click(self);
                    }
                });
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_gauge_arc(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        fraction: f32,
        accent: Color32,
        big_text: &str,
        sub_text: &str,
        text_color: Color32,
        muted_color: Color32,
    ) {
        let center = Pos2::new(rect.center().x, rect.center().y + 14.0);
        let radius = (rect.width().min(rect.height()) * 0.48).max(28.0);
        let start = PI * 0.80;
        let sweep = PI * 1.40;
        let steps = 40;

        let track_pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let a = start + sweep * (i as f32 / steps as f32);
                Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
            })
            .collect();
        painter.add(Shape::line(
            track_pts,
            Stroke::new(9.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
        ));

        let active_steps = ((steps as f32) * fraction.clamp(0.02, 1.0)).round() as usize;
        let act_pts: Vec<Pos2> = (0..=active_steps)
            .map(|i| {
                let a = start + sweep * (i as f32 / steps as f32);
                Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
            })
            .collect();
        if act_pts.len() >= 2 {
            let last = *act_pts.last().unwrap();
            painter.add(Shape::line(act_pts, Stroke::new(9.0, accent)));
            painter.circle_filled(last, 5.5, Color32::WHITE);
        }

        painter.text(
            Pos2::new(center.x, center.y - 4.0),
            Align2::CENTER_CENTER,
            big_text,
            FontId::proportional(20.0),
            text_color,
        );
        painter.text(
            Pos2::new(center.x, center.y + 18.0),
            Align2::CENTER_CENTER,
            sub_text,
            FontId::proportional(10.5),
            muted_color,
        );
    }

    fn paint_sparkline(&self, painter: &egui::Painter, rect: Rect, color: Color32) {
        if self.spark_history.len() < 2 {
            return;
        }
        let max_v = self
            .spark_history
            .iter()
            .copied()
            .fold(10.0f32, f32::max);
        let n = (self.spark_history.len() - 1) as f32;
        let pts: Vec<Pos2> = self
            .spark_history
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let x = rect.left() + (i as f32 / n) * rect.width();
                let y = rect.bottom() - (v / max_v).clamp(0.05, 1.0) * rect.height();
                Pos2::new(x, y)
            })
            .collect();
        painter.add(Shape::line(pts, Stroke::new(2.2, color)));
    }

    fn paint_weekly_bars(&self, painter: &egui::Painter, rect: Rect, p: &Palette) {
        let days = ["ش", "ی", "د", "س", "چ", "پ", "ج"];
        let vals = self.state.weekly_focus_hours;
        let max_v = vals.iter().copied().fold(1.0f32, f32::max);
        let peak_idx = vals
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i)
            .unwrap_or(0);

        let slot_w = rect.width() / 7.0;
        let bar_w = (slot_w * 0.48).clamp(12.0, 28.0);
        let base_y = rect.bottom() - 20.0;
        let usable_h = (rect.height() - 28.0).max(20.0);

        for i in 0..7 {
            let cx = rect.left() + slot_w * (i as f32 + 0.5);
            let h = ((vals[i] / max_v).clamp(0.12, 1.0)) * usable_h;
            let br = Rect::from_min_max(
                Pos2::new(cx - bar_w * 0.5, base_y - h),
                Pos2::new(cx + bar_w * 0.5, base_y),
            );
            let fill = if i == peak_idx { p.orange } else { p.teal };
            painter.rect_filled(br, Rounding::same(6.0), fill);
            painter.text(
                Pos2::new(cx, rect.bottom() - 8.0),
                Align2::CENTER_CENTER,
                fa(days[i]),
                FontId::proportional(11.0),
                p.muted,
            );
        }
    }

    fn draw_folders(&mut self, ui: &mut egui::Ui, p: &Palette) {
        Self::card_frame(p, p.card, 18.0).show(ui, |ui| {
            // Pinned quick folders
            ui.horizontal_wrapped(|ui| {
                for fld in self.state.folders.clone() {
                    let active = self.fm_dir == Path::new(&fld.path);
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(fa(&format!("📁 {}", fld.name))).color(
                                    if active { Color32::WHITE } else { p.text },
                                ),
                            )
                            .fill(if active { p.orange } else { p.card_soft })
                            .rounding(Rounding::same(99.0)),
                        )
                        .clicked()
                    {
                        self.fm_dir = PathBuf::from(&fld.path);
                        self.refresh_dir();
                    }
                }
                if ui.button(fa("+ پوشه جدید")).clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        let name = dir
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "پوشه".into());
                        self.state.folders.push(QuickFolder {
                            id: models::new_id("fld"),
                            name,
                            path: dir.to_string_lossy().to_string(),
                        });
                        self.fm_dir = dir;
                        self.refresh_dir();
                        self.persist();
                    }
                }
            });

            ui.add_space(8.0);

            // Navigation & toolbar
            ui.horizontal_wrapped(|ui| {
                if ui.button(fa("⬆ بالا")).clicked() {
                    if let Some(parent) = self.fm_dir.parent() {
                        self.fm_dir = parent.to_path_buf();
                        self.refresh_dir();
                    }
                }
                if ui.button(fa("↻ نوسازی")).clicked() {
                    self.refresh_dir();
                }
                if ui.button(fa("باز کردن در Explorer")).clicked() {
                    let _ = win32_shell::open_in_explorer(&self.fm_dir.to_string_lossy());
                }
                if ui.button(fa("ترمینال اینجا")).clicked() {
                    if let Err(e) =
                        win32_shell::open_terminal_at(&self.fm_dir.to_string_lossy())
                    {
                        self.notify(e);
                    }
                }
                ui.label(
                    egui::RichText::new(self.fm_dir.to_string_lossy().to_string())
                        .size(11.5)
                        .color(p.muted),
                );
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_sized(
                    [150.0, 26.0],
                    egui::TextEdit::singleline(&mut self.fm_filter).hint_text(fa("فیلتر...")),
                );
                ui.add_sized(
                    [150.0, 26.0],
                    egui::TextEdit::singleline(&mut self.fm_new_name)
                        .hint_text(fa("نام فایل/پوشه جدید")),
                );
                if ui.button(fa("+ پوشه")).clicked() && !self.fm_new_name.trim().is_empty() {
                    let target = self.fm_dir.join(self.fm_new_name.trim());
                    match fs::create_dir(&target) {
                        Ok(_) => {
                            self.fm_new_name.clear();
                            self.refresh_dir();
                            self.notify("پوشه ایجاد شد.");
                        }
                        Err(e) => self.notify(e.to_string()),
                    }
                }
                if ui.button(fa("+ فایل")).clicked() && !self.fm_new_name.trim().is_empty() {
                    let target = self.fm_dir.join(self.fm_new_name.trim());
                    match fs::write(&target, "") {
                        Ok(_) => {
                            self.fm_new_name.clear();
                            self.refresh_dir();
                            self.notify("فایل ایجاد شد.");
                        }
                        Err(e) => self.notify(e.to_string()),
                    }
                }
                if let Some((src, is_cut)) = self.fm_clipboard_path.clone() {
                    if ui
                        .button(fa(if is_cut { "انتقال به اینجا" } else { "چسباندن" }))
                        .clicked()
                    {
                        if let Some(name) = src.file_name() {
                            let dst = self.fm_dir.join(name);
                            let res = if is_cut {
                                fs::rename(&src, &dst).map_err(|e| e.to_string())
                            } else {
                                models::copy_path_recursive(&src, &dst)
                            };
                            match res {
                                Ok(_) => {
                                    if is_cut {
                                        self.fm_clipboard_path = None;
                                    }
                                    self.refresh_dir();
                                    self.notify("عملیات انجام شد.");
                                }
                                Err(e) => self.notify(e),
                            }
                        }
                    }
                }
                egui::ComboBox::from_id_salt("fm_sort_box")
                    .selected_text(fa(match self.fm_sort {
                        FileSort::Name => "مرتب: نام",
                        FileSort::Size => "مرتب: حجم",
                        FileSort::Type => "مرتب: پسوند",
                    }))
                    .show_ui(ui, |ui| {
                        if ui.selectable_value(&mut self.fm_sort, FileSort::Name, fa("نام")).clicked()
                        {
                            self.refresh_dir();
                        }
                        if ui.selectable_value(&mut self.fm_sort, FileSort::Size, fa("حجم")).clicked()
                        {
                            self.refresh_dir();
                        }
                        if ui.selectable_value(&mut self.fm_sort, FileSort::Type, fa("پسوند")).clicked()
                        {
                            self.refresh_dir();
                        }
                    });
            });

            ui.add_space(8.0);
            ui.separator();

            // Selected actions bar
            if let Some(sel) = self.fm_selected.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(
                            sel.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string(),
                        )
                        .strong()
                        .color(p.orange),
                    );
                    if ui.button(fa("باز کردن")).clicked() {
                        if sel.is_dir() {
                            self.fm_dir = sel.clone();
                            self.refresh_dir();
                        } else {
                            let _ = win32_shell::open_target(&sel.to_string_lossy());
                        }
                    }
                    if sel.is_file() && ui.button(fa("ویرایش متن")).clicked() {
                        match fs::read_to_string(&sel) {
                            Ok(txt) => {
                                self.fm_editor_path = Some(sel.clone());
                                self.fm_editor_text = txt;
                            }
                            Err(_) => self.notify("فایل متنی نیست یا قابل خواندن نیست."),
                        }
                    }
                    if ui.button(fa("کپی")).clicked() {
                        self.fm_clipboard_path = Some((sel.clone(), false));
                        self.notify("برای کپی انتخاب شد.");
                    }
                    if ui.button(fa("برش")).clicked() {
                        self.fm_clipboard_path = Some((sel.clone(), true));
                        self.notify("برای انتقال انتخاب شد.");
                    }
                    if ui.button(fa("فشرده‌سازی ZIP")).clicked() {
                        let out = sel.with_extension("zip");
                        match models::compress_to_zip(&sel, &out) {
                            Ok(_) => {
                                self.refresh_dir();
                                self.notify("آرشیو ZIP ساخته شد.");
                            }
                            Err(e) => self.notify(e),
                        }
                    }
                    if sel
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.eq_ignore_ascii_case("zip"))
                        .unwrap_or(false)
                        && ui.button(fa("استخراج ZIP")).clicked()
                    {
                        let dest = self.fm_dir.join(
                            sel.file_stem().unwrap_or_default().to_string_lossy().to_string(),
                        );
                        match models::extract_zip(&sel, &dest) {
                            Ok(_) => {
                                self.refresh_dir();
                                self.notify("فایل ZIP استخراج شد.");
                            }
                            Err(e) => self.notify(e),
                        }
                    }
                    ui.add_sized(
                        [120.0, 24.0],
                        egui::TextEdit::singleline(&mut self.fm_rename_buf)
                            .hint_text(fa("نام جدید")),
                    );
                    if ui.button(fa("تغییر نام")).clicked() && !self.fm_rename_buf.trim().is_empty()
                    {
                        if let Some(parent) = sel.parent() {
                            let dst = parent.join(self.fm_rename_buf.trim());
                            match fs::rename(&sel, &dst) {
                                Ok(_) => {
                                    self.fm_selected = Some(dst);
                                    self.fm_rename_buf.clear();
                                    self.refresh_dir();
                                    self.notify("نام تغییر یافت.");
                                }
                                Err(e) => self.notify(e.to_string()),
                            }
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(fa("حذف")).color(p.danger))
                                .fill(Color32::from_rgba_unmultiplied(248, 113, 113, 28)),
                        )
                        .clicked()
                    {
                        if win32_shell::is_protected_path(&sel) {
                            self.notify("حذف مسیر سیستمی ویندوز مسدود است.");
                        } else {
                            let res = if sel.is_dir() {
                                fs::remove_dir_all(&sel)
                            } else {
                                fs::remove_file(&sel)
                            };
                            match res {
                                Ok(_) => {
                                    self.fm_selected = None;
                                    self.refresh_dir();
                                    self.notify("حذف شد.");
                                }
                                Err(e) => self.notify(e.to_string()),
                            }
                        }
                    }
                });
                ui.separator();
            }

            let filter_norm = normalize_search(&self.fm_filter);
            egui::ScrollArea::vertical()
                .max_height(if self.fm_editor_path.is_some() { 240.0 } else { 440.0 })
                .show(ui, |ui| {
                    for row in self.fm_entries.clone() {
                        if !filter_norm.is_empty()
                            && !normalize_search(&row.name).contains(&filter_norm)
                        {
                            continue;
                        }
                        let selected = self.fm_selected.as_ref() == Some(&row.path);
                        let icon = if row.is_dir { "📁" } else { "📄" };
                        let size_txt = if row.is_dir {
                            fa("پوشه")
                        } else if row.size_bytes < 1024 {
                            format!("{} B", row.size_bytes)
                        } else if row.size_bytes < 1024 * 1024 {
                            format!("{:.1} KB", row.size_bytes as f64 / 1024.0)
                        } else {
                            format!("{:.1} MB", row.size_bytes as f64 / (1024.0 * 1024.0))
                        };
                        let resp = ui.selectable_label(
                            selected,
                            format!("{icon}  {}     ({size_txt})", row.name),
                        );
                        if resp.clicked() {
                            self.fm_selected = Some(row.path.clone());
                            self.fm_rename_buf = row.name.clone();
                        }
                        if resp.double_clicked() {
                            if row.is_dir {
                                self.fm_dir = row.path;
                                self.fm_selected = None;
                                self.refresh_dir();
                            } else {
                                let _ = win32_shell::open_target(&row.path.to_string_lossy());
                            }
                        }
                    }
                });

            if let Some(ed_path) = self.fm_editor_path.clone() {
                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(fa(&format!(
                            "ویرایشگر متن: {}",
                            ed_path.file_name().unwrap_or_default().to_string_lossy()
                        )))
                        .strong(),
                    );
                    if ui.button(fa("ذخیره")).clicked() {
                        match fs::write(&ed_path, &self.fm_editor_text) {
                            Ok(_) => self.notify("فایل ذخیره شد."),
                            Err(e) => self.notify(e.to_string()),
                        }
                    }
                    if ui.button(fa("بستن")).clicked() {
                        self.fm_editor_path = None;
                    }
                });
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.fm_editor_text)
                            .desired_width(f32::INFINITY)
                            .desired_rows(8),
                    );
                });
            }
        });
    }

    fn draw_notes(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.columns(2, |cols| {
            Self::card_frame(p, p.card, 18.0).show(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(fa("یادداشت‌ها")).size(15.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(fa("+ جدید")).color(Color32::WHITE),
                                )
                                .fill(p.orange)
                                .rounding(Rounding::same(99.0)),
                            )
                            .clicked()
                        {
                            let n = NoteItem {
                                id: models::new_id("note"),
                                title: "یادداشت جدید".into(),
                                body: String::new(),
                                updated_at: Local::now().format("%Y-%m-%d").to_string(),
                            };
                            self.note_active_id = Some(n.id.clone());
                            self.note_draft_title = n.title.clone();
                            self.note_draft_body = String::new();
                            self.state.notes.insert(0, n);
                            self.persist();
                        }
                    });
                });
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.note_search)
                        .hint_text(fa("جستجو در یادداشت‌ها...")),
                );
                ui.add_space(8.0);
                let q = normalize_search(&self.note_search);
                for n in self.state.notes.clone() {
                    if !q.is_empty()
                        && !normalize_search(&n.title).contains(&q)
                        && !normalize_search(&n.body).contains(&q)
                    {
                        continue;
                    }
                    let sel = self.note_active_id.as_deref() == Some(&n.id);
                    if ui
                        .selectable_label(sel, fa(&format!("{}  —  {}", n.title, n.updated_at)))
                        .clicked()
                    {
                        self.note_active_id = Some(n.id);
                        self.note_draft_title = n.title;
                        self.note_draft_body = n.body;
                    }
                }
            });

            Self::card_frame(p, p.card, 18.0).show(&mut cols[1], |ui| {
                ui.label(egui::RichText::new(fa("ویرایش یادداشت")).size(14.5).strong());
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.note_draft_title)
                        .hint_text(fa("عنوان یادداشت"))
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::multiline(&mut self.note_draft_body)
                        .hint_text(fa("متن خود را اینجا بنویسید..."))
                        .desired_width(f32::INFINITY)
                        .desired_rows(14),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(fa("ذخیره تغییرات")).color(Color32::WHITE),
                            )
                            .fill(p.orange)
                            .rounding(Rounding::same(10.0)),
                        )
                        .clicked()
                    {
                        if let Some(id) = self.note_active_id.clone() {
                            if let Some(n) = self.state.notes.iter_mut().find(|x| x.id == id) {
                                n.title = self.note_draft_title.clone();
                                n.body = self.note_draft_body.clone();
                                n.updated_at = Local::now().format("%Y-%m-%d").to_string();
                                self.persist();
                                self.notify("یادداشت ذخیره شد.");
                            }
                        }
                    }
                    if ui.button(fa("کپی متن")).clicked() {
                        let txt = self.note_draft_body.clone();
                        self.copy_clipboard(&txt);
                    }
                    if ui.button(fa("حذف")).clicked() {
                        if let Some(id) = self.note_active_id.take() {
                            self.state.notes.retain(|n| n.id != id);
                            self.note_draft_title.clear();
                            self.note_draft_body.clear();
                            self.persist();
                            self.notify("یادداشت حذف شد.");
                        }
                    }
                });
            });
        });
    }

    fn draw_finance(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let income: f64 = self
            .state
            .ledger
            .iter()
            .filter(|t| t.kind == "income")
            .map(|t| t.amount)
            .sum();
        let expense: f64 = self
            .state
            .ledger
            .iter()
            .filter(|t| t.kind == "expense")
            .map(|t| t.amount)
            .sum();
        let balance = income - expense;

        ui.columns(2, |cols| {
            // Left: Calculator
            Self::card_frame(p, p.card, 18.0).show(&mut cols[0], |ui| {
                ui.label(egui::RichText::new(fa("ماشین‌حساب سریع")).size(15.0).strong());
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.calc_expr)
                        .desired_width(f32::INFINITY)
                        .hint_text("1250000 + 350000 * 2"),
                );
                self.calc_result = math_eval::evaluate(&self.calc_expr);
                let res_text = self
                    .calc_result
                    .map(format_money_fa)
                    .unwrap_or_else(|| "۰".into());
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("= {res_text}"))
                        .size(22.0)
                        .strong()
                        .color(p.orange),
                );
                ui.add_space(8.0);

                let rows: &[&[&str]] = &[
                    &["7", "8", "9", "÷"],
                    &["4", "5", "6", "×"],
                    &["1", "2", "3", "−"],
                    &["0", ".", "%", "+"],
                    &["C", "⌫", "(", ")"],
                ];
                for r in rows {
                    ui.horizontal(|ui| {
                        for key in *r {
                            if ui
                                .add_sized(
                                    [62.0, 38.0],
                                    egui::Button::new(egui::RichText::new(*key).size(15.0))
                                        .fill(p.card_soft)
                                        .rounding(Rounding::same(10.0)),
                                )
                                .clicked()
                            {
                                match *key {
                                    "C" => self.calc_expr.clear(),
                                    "⌫" => {
                                        self.calc_expr.pop();
                                    }
                                    "÷" => self.calc_expr.push('/'),
                                    "×" => self.calc_expr.push('*'),
                                    "−" => self.calc_expr.push('-'),
                                    k => self.calc_expr.push_str(k),
                                }
                            }
                        }
                    });
                    ui.add_space(4.0);
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(fa("ارسال به هزینه")).clicked() {
                        if let Some(v) = self.calc_result {
                            self.tx_kind = "expense".into();
                            self.tx_amount = (v.abs().round() as i64).to_string();
                        }
                    }
                    if ui.button(fa("ارسال به درآمد")).clicked() {
                        if let Some(v) = self.calc_result {
                            self.tx_kind = "income".into();
                            self.tx_amount = (v.abs().round() as i64).to_string();
                        }
                    }
                });
            });

            // Right: Summary + Ledger
            Self::card_frame(p, p.card, 18.0).show(&mut cols[1], |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(fa("خلاصه دخل و خرج")).size(15.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(fa("خروجی CSV")).clicked() {
                            if let Some(dest) = rfd::FileDialog::new()
                                .set_file_name("mizkar-ledger.csv")
                                .save_file()
                            {
                                match models::export_ledger_csv(&self.state.ledger, &dest) {
                                    Ok(_) => self.notify("فایل CSV با موفقیت ذخیره شد."),
                                    Err(e) => self.notify(e),
                                }
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                ui.columns(3, |m| {
                    m[0].label(egui::RichText::new(fa("درآمد")).size(11.0).color(p.muted));
                    m[0].label(
                        egui::RichText::new(format_money_fa(income))
                            .strong()
                            .color(p.emerald),
                    );
                    m[1].label(egui::RichText::new(fa("هزینه")).size(11.0).color(p.muted));
                    m[1].label(
                        egui::RichText::new(format_money_fa(expense))
                            .strong()
                            .color(p.danger),
                    );
                    m[2].label(egui::RichText::new(fa("مانده")).size(11.0).color(p.muted));
                    m[2].label(
                        egui::RichText::new(format_money_fa(balance))
                            .strong()
                            .color(p.cyan),
                    );
                });

                ui.add_space(6.0);
                let budget = self.state.settings.monthly_budget.max(1.0);
                let ratio = (expense / budget).clamp(0.0, 1.0) as f32;
                ui.add(
                    egui::ProgressBar::new(ratio)
                        .fill(if ratio > 0.85 { p.danger } else { p.orange })
                        .text(fa(&format!(
                            "مصرف بودجه: {}%",
                            to_fa_digits(&format!("{:.0}", ratio * 100.0))
                        ))),
                );

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tx_kind, "expense".into(), fa("هزینه"));
                    ui.selectable_value(&mut self.tx_kind, "income".into(), fa("درآمد"));
                });
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [135.0, 26.0],
                        egui::TextEdit::singleline(&mut self.tx_title)
                            .hint_text(fa("شرح تراکنش")),
                    );
                    ui.add_sized(
                        [105.0, 26.0],
                        egui::TextEdit::singleline(&mut self.tx_amount).hint_text(fa("مبلغ")),
                    );
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(fa("+ ثبت")).color(Color32::WHITE))
                                .fill(p.orange),
                        )
                        .clicked()
                    {
                        if let Some(val) = math_eval::evaluate(&self.tx_amount) {
                            let title = if self.tx_title.trim().is_empty() {
                                if self.tx_kind == "income" {
                                    "درآمد".into()
                                } else {
                                    "هزینه".into()
                                }
                            } else {
                                self.tx_title.trim().to_string()
                            };
                            self.state.ledger.insert(
                                0,
                                LedgerTx {
                                    id: models::new_id("tx"),
                                    kind: self.tx_kind.clone(),
                                    title,
                                    amount: val.abs(),
                                    date: Local::now().format("%Y-%m-%d").to_string(),
                                },
                            );
                            self.tx_title.clear();
                            self.tx_amount.clear();
                            self.persist();
                            self.notify("تراکنش ثبت شد.");
                        }
                    }
                });

                ui.add_space(8.0);
                ui.separator();
                let mut del_id = None;
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for tx in &self.state.ledger {
                        ui.horizontal(|ui| {
                            let col = if tx.kind == "income" {
                                p.emerald
                            } else {
                                p.danger
                            };
                            ui.label(
                                egui::RichText::new(format_money_fa(tx.amount))
                                    .strong()
                                    .color(col),
                            );
                            ui.label(fa(&tx.title));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    del_id = Some(tx.id.clone());
                                }
                                ui.label(egui::RichText::new(&tx.date).size(10.5).color(p.muted));
                            });
                        });
                    }
                });
                if let Some(id) = del_id {
                    self.state.ledger.retain(|t| t.id != id);
                    self.persist();
                }
            });
        });
    }

    fn draw_vault(&mut self, ui: &mut egui::Ui, p: &Palette) {
        Self::card_frame(p, p.card, 18.0).show(ui, |ui| {
            ui.label(
                egui::RichText::new(fa("گاوصندوق رمزگذاری‌شده (AES-256-GCM)"))
                    .size(16.0)
                    .strong(),
            );
            ui.label(
                egui::RichText::new(fa(
                    "کلید با PBKDF2-HMAC-SHA256 (۱۲۰٬۰۰۰ دور) مشتق می‌شود و هیچ رمزی به شکل ساده ذخیره نمی‌شود.",
                ))
                .size(11.5)
                .color(p.muted),
            );
            ui.add_space(12.0);

            if self.state.vault_blob.is_none() && !self.vault_unlocked {
                ui.add(
                    egui::TextEdit::singleline(&mut self.vault_pass_input)
                        .password(true)
                        .hint_text(fa("رمز اصلی جدید")),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.vault_confirm_input)
                        .password(true)
                        .hint_text(fa("تکرار رمز اصلی")),
                );
                ui.add_space(6.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(fa("ایجاد گاوصندوق")).color(Color32::WHITE),
                        )
                        .fill(p.orange),
                    )
                    .clicked()
                {
                    if self.vault_pass_input.len() < 4 {
                        self.notify("رمز اصلی باید حداقل ۴ کاراکتر باشد.");
                    } else if self.vault_pass_input != self.vault_confirm_input {
                        self.notify("رمز و تکرار آن یکسان نیستند.");
                    } else {
                        match vault::encrypt_entries(&self.vault_pass_input, &[]) {
                            Ok(blob) => {
                                self.state.vault_blob = Some(blob);
                                self.vault_master_cached = self.vault_pass_input.clone();
                                self.vault_unlocked = true;
                                self.vault_entries.clear();
                                self.vault_pass_input.clear();
                                self.vault_confirm_input.clear();
                                self.vault_last_activity = Instant::now();
                                self.persist();
                                self.notify("گاوصندوق رمزنگاری‌شده ساخته شد.");
                            }
                            Err(e) => self.notify(e),
                        }
                    }
                }
                return;
            }

            if !self.vault_unlocked {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.vault_pass_input)
                            .password(true)
                            .hint_text(fa("رمز اصلی را وارد کنید")),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(fa("باز کردن قفل")).color(Color32::WHITE),
                            )
                            .fill(p.orange),
                        )
                        .clicked()
                    {
                        if let Some(blob) = self.state.vault_blob.clone() {
                            match vault::decrypt_entries(&self.vault_pass_input, &blob) {
                                Ok(entries) => {
                                    self.vault_entries = entries;
                                    self.vault_master_cached = self.vault_pass_input.clone();
                                    self.vault_pass_input.clear();
                                    self.vault_unlocked = true;
                                    self.vault_last_activity = Instant::now();
                                    self.notify("گاوصندوق باز شد.");
                                }
                                Err(e) => self.notify(e),
                            }
                        }
                    }
                });
                return;
            }

            // Unlocked view
            let elapsed = self.vault_last_activity.elapsed().as_secs();
            let remain = self.state.settings.vault_auto_lock_secs.saturating_sub(elapsed);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(fa(&format!(
                        "قفل خودکار تا {} ثانیه دیگر",
                        to_fa_digits(&remain.to_string())
                    )))
                    .size(11.5)
                    .color(p.amber),
                );
                if ui.button(fa("قفل کردن همین الان")).clicked() {
                    self.lock_vault();
                    return;
                }
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_sized(
                    [130.0, 26.0],
                    egui::TextEdit::singleline(&mut self.vault_new_title).hint_text(fa("عنوان")),
                );
                ui.add_sized(
                    [130.0, 26.0],
                    egui::TextEdit::singleline(&mut self.vault_new_user).hint_text(fa("نام کاربری")),
                );
                ui.add_sized(
                    [130.0, 26.0],
                    egui::TextEdit::singleline(&mut self.vault_new_secret)
                        .password(true)
                        .hint_text(fa("رمز عبور")),
                );
                ui.add_sized(
                    [130.0, 26.0],
                    egui::TextEdit::singleline(&mut self.vault_new_url).hint_text("https://..."),
                );
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(fa("+ ذخیره")).color(Color32::WHITE))
                            .fill(p.orange),
                    )
                    .clicked()
                    && !self.vault_new_title.trim().is_empty()
                {
                    self.vault_entries.push(VaultEntry {
                        id: models::new_id("vlt"),
                        title: self.vault_new_title.trim().to_string(),
                        username: self.vault_new_user.trim().to_string(),
                        secret: self.vault_new_secret.clone(),
                        url: self.vault_new_url.trim().to_string(),
                        note: self.vault_new_note.trim().to_string(),
                    });
                    self.vault_new_title.clear();
                    self.vault_new_user.clear();
                    self.vault_new_secret.clear();
                    self.vault_new_url.clear();
                    self.vault_new_note.clear();
                    self.save_vault();
                }
            });

            ui.add_space(8.0);
            ui.separator();
            let mut del_id = None;
            let mut copy_secret: Option<String> = None;
            for entry in &self.vault_entries {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(fa(&entry.title)).strong().color(p.text));
                    ui.label(egui::RichText::new(&entry.username).color(p.muted));
                    let revealed = self.vault_reveal_id.as_deref() == Some(&entry.id);
                    ui.label(if revealed {
                        entry.secret.clone()
                    } else {
                        "••••••••".into()
                    });
                    if ui
                        .small_button(fa(if revealed { "مخفی" } else { "نمایش" }))
                        .clicked()
                    {
                        self.vault_reveal_id = if revealed {
                            None
                        } else {
                            Some(entry.id.clone())
                        };
                        self.vault_last_activity = Instant::now();
                    }
                    if ui.small_button(fa("کپی رمز")).clicked() {
                        copy_secret = Some(entry.secret.clone());
                    }
                    if ui.small_button("×").clicked() {
                        del_id = Some(entry.id.clone());
                    }
                });
            }
            if let Some(sec) = copy_secret {
                self.copy_clipboard(&sec);
                self.vault_last_activity = Instant::now();
            }
            if let Some(id) = del_id {
                self.vault_entries.retain(|e| e.id != id);
                self.save_vault();
            }
        });
    }

    fn save_vault(&mut self) {
        if self.vault_master_cached.is_empty() {
            return;
        }
        match vault::encrypt_entries(&self.vault_master_cached, &self.vault_entries) {
            Ok(blob) => {
                self.state.vault_blob = Some(blob);
                self.vault_last_activity = Instant::now();
                self.persist();
                self.notify("گاوصندوق با رمزنگاری جدید ذخیره شد.");
            }
            Err(e) => self.notify(e),
        }
    }

    fn lock_vault(&mut self) {
        self.vault_unlocked = false;
        self.vault_entries.clear();
        self.vault_master_cached.clear();
        self.vault_reveal_id = None;
    }

    fn draw_network(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.columns(2, |cols| {
            Self::card_frame(p, p.card, 18.0).show(&mut cols[0], |ui| {
                ui.label(egui::RichText::new(fa("وضعیت شبکه و Wi-Fi")).size(15.0).strong());
                ui.add_space(8.0);
                ui.label(format!("IP محلی: {}", self.local_ip));
                let net_status = match self.internet_ok {
                    Some(true) => ("اینترنت متصل است", p.emerald),
                    Some(false) => ("دسترسی اینترنت برقرار نیست", p.danger),
                    None => ("هنوز بررسی نشده", p.muted),
                };
                ui.label(egui::RichText::new(fa(net_status.0)).color(net_status.1));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(fa("بررسی اینترنت")).clicked() {
                        self.local_ip = win32_shell::get_local_ip();
                        self.internet_ok = Some(win32_shell::check_internet());
                    }
                    let scanning = self.wifi_scanning.load(Ordering::Relaxed);
                    if ui
                        .add_enabled(!scanning, egui::Button::new(fa(if scanning {
                            "در حال اسکن..."
                        } else {
                            "اسکن Wi-Fi"
                        })))
                        .clicked()
                    {
                        self.wifi_scanning.store(true, Ordering::SeqCst);
                        let res_arc = Arc::clone(&self.wifi_results);
                        let flag = Arc::clone(&self.wifi_scanning);
                        std::thread::spawn(move || {
                            let list = win32_shell::scan_wifi_networks();
                            if let Ok(mut guard) = res_arc.lock() {
                                *guard = list;
                            }
                            flag.store(false, Ordering::SeqCst);
                        });
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                if let Ok(list) = self.wifi_results.lock() {
                    if list.is_empty() {
                        ui.label(
                            egui::RichText::new(fa("شبکه‌ای یافت نشد یا هنوز اسکن نشده است."))
                                .size(11.5)
                                .color(p.muted),
                        );
                    } else {
                        for net in list.iter() {
                            ui.label(format!("📶 {}  —  {}", net.ssid, net.signal));
                        }
                    }
                }
            });

            Self::card_frame(p, p.card, 18.0).show(&mut cols[1], |ui| {
                ui.label(
                    egui::RichText::new(fa("همگام‌سازی محلی با گوشی"))
                        .size(15.0)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new(fa("سرور HTTP بسیار سبک بدون Tokio با احراز هویت توکن."))
                        .size(11.5)
                        .color(p.muted),
                );
                ui.add_space(8.0);

                let running = self.sync_server.is_some();
                ui.horizontal(|ui| {
                    if running {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(fa("توقف سرور")).color(Color32::WHITE),
                                )
                                .fill(p.danger),
                            )
                            .clicked()
                        {
                            self.sync_server = None;
                            self.notify("سرور گوشی متوقف شد.");
                        }
                    } else if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(fa("شروع سرور همگام‌سازی"))
                                    .color(Color32::WHITE),
                            )
                            .fill(p.orange),
                        )
                        .clicked()
                    {
                        match PhoneSyncServer::start(
                            self.state.settings.phone_sync_port,
                            self.state.settings.phone_sync_token.clone(),
                        ) {
                            Ok(srv) => {
                                self.sync_server = Some(srv);
                                self.notify("سرور همگام‌سازی فعال شد.");
                            }
                            Err(e) => self.notify(e),
                        }
                    }

                    if ui.button(fa("تولید توکن جدید")).clicked() {
                        self.state.settings.phone_sync_token = models::generate_token(8);
                        self.sync_server = None;
                        self.persist();
                        self.notify("توکن امنیتی جدید ساخته شد.");
                    }
                });

                let url = format!(
                    "http://{}:{}/?token={}",
                    self.local_ip,
                    self.state.settings.phone_sync_port,
                    self.state.settings.phone_sync_token
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&url).size(11.5).color(p.cyan));
                    if ui.small_button(fa("کپی لینک")).clicked() {
                        self.copy_clipboard(&url);
                    }
                });

                if let Some(srv) = &self.sync_server {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [220.0, 26.0],
                            egui::TextEdit::singleline(&mut self.sync_send_buf)
                                .hint_text(fa("ارسال متن یا لینک به گوشی...")),
                        );
                        if ui.button(fa("ارسال")).clicked() && !self.sync_send_buf.trim().is_empty()
                        {
                            srv.push_from_pc(self.sync_send_buf.trim().to_string());
                            self.sync_send_buf.clear();
                        }
                    });
                    ui.separator();
                    let msgs: Vec<SyncMessage> = srv
                        .messages
                        .lock()
                        .map(|m| m.clone())
                        .unwrap_or_default();
                    for m in msgs {
                        let sender = if m.from_phone { "📱 گوشی" } else { "💻 رایانه" };
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(fa(&format!("{sender} ({}): {}", m.time, m.text)))
                                    .size(12.0),
                            );
                        });
                    }
                }
            });
        });
    }

    fn draw_settings(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
        let wa = win32_shell::get_primary_work_area();
        Self::card_frame(p, p.card, 18.0).show(ui, |ui| {
            ui.label(
                egui::RichText::new(fa("تنظیمات نمایشی و ایمنی ویندوز"))
                    .size(16.0)
                    .strong(),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(fa(&format!(
                    "ناحیه امن ویندوز (rcWork): چپ={} | بالا={} | عرض={} | ارتفاع={}",
                    wa.left,
                    wa.top,
                    wa.width(),
                    wa.height()
                )))
                .size(12.0)
                .color(p.emerald),
            );
            ui.add_space(10.0);

            if ui
                .checkbox(&mut self.state.settings.dark_theme, fa("پوسته تیره اتمسفریک"))
                .changed()
            {
                self.apply_egui_visuals(ctx);
                self.persist();
            }

            if ui
                .checkbox(
                    &mut self.state.settings.appbar_dock_enabled,
                    fa("فعال‌سازی داک پایین با رزرو ایمن Windows AppBar (بدون همپوشانی با پنجره‌ها)"),
                )
                .changed()
            {
                win32_shell::set_appbar_bottom_reservation(
                    self.state.settings.appbar_dock_enabled,
                    self.state.settings.appbar_height_px,
                );
                self.persist();
            }

            if ui
                .checkbox(
                    &mut self.state.settings.hide_on_fullscreen,
                    fa("مخفی‌سازی خودکار داک هنگام بازی یا ویدیوی تمام‌صفحه"),
                )
                .changed()
            {
                self.persist();
            }

            if ui
                .checkbox(
                    &mut self.state.settings.autostart,
                    fa("اجرای خودکار همراه با روشن‌شدن ویندوز"),
                )
                .changed()
            {
                match win32_shell::set_autostart(self.state.settings.autostart) {
                    Ok(_) => self.persist(),
                    Err(e) => self.notify(e),
                }
            }

            ui.add_space(6.0);
            if ui
                .checkbox(
                    &mut self.state.settings.replace_taskbar,
                    fa("مخفی‌سازی موقت نوار وظیفه ویندوز (اختیاری — در خروج یا خطا خودکار برمی‌گردد)"),
                )
                .changed()
            {
                win32_shell::set_windows_taskbar_visible(!self.state.settings.replace_taskbar);
                self.persist();
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(fa("بودجه ماهانه:"));
                if ui
                    .add(
                        egui::DragValue::new(&mut self.state.settings.monthly_budget)
                            .speed(500_000.0)
                            .range(100_000.0..=5_000_000_000.0),
                    )
                    .changed()
                {
                    self.persist();
                }
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(fa("پشتیبان‌گیری JSON")).clicked() {
                    if let Some(dest) = rfd::FileDialog::new()
                        .set_file_name("mizkar-rust-backup.json")
                        .save_file()
                    {
                        match models::export_backup(&self.state, &dest) {
                            Ok(_) => self.notify("فایل پشتیبان ذخیره شد."),
                            Err(e) => self.notify(e),
                        }
                    }
                }
                if ui.button(fa("بازیابی JSON")).clicked() {
                    if let Some(src) = rfd::FileDialog::new().pick_file() {
                        match models::import_backup(&src) {
                            Ok(st) => {
                                self.state = st;
                                self.apply_egui_visuals(ctx);
                                self.persist();
                                self.notify("پشتیبان بازیابی شد.");
                            }
                            Err(e) => self.notify(e),
                        }
                    }
                }
                if ui.button(fa("بازگردانی اضطراری نوار وظیفه")).clicked() {
                    self.state.settings.replace_taskbar = false;
                    self.state.settings.appbar_dock_enabled = false;
                    win32_shell::emergency_restore_windows_shell();
                    self.persist();
                    self.notify("فضای نمایشی و نوار وظیفه ویندوز بازیابی شد.");
                }
            });
        });
    }

    fn draw_spotlight(&mut self, ctx: &egui::Context, p: &Palette) {
        if !self.spotlight_open {
            return;
        }
        let mut close_it = false;
        egui::Window::new(fa("جستجوی سریع میزکار"))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 90.0))
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(500.0, 320.0))
            .frame(
                egui::Frame::none()
                    .fill(p.card)
                    .stroke(Stroke::new(1.5, p.orange))
                    .rounding(Rounding::same(18.0))
                    .inner_margin(egui::Margin::same(14.0)),
            )
            .show(ctx, |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.spotlight_query)
                        .desired_width(f32::INFINITY)
                        .hint_text(fa("نام برنامه، پوشه یا عبارت ریاضی مثل 250000*12")),
                );
                edit.request_focus();

                if let Some(val) = math_eval::evaluate(&self.spotlight_query) {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("= {}", format_money_fa(val)))
                            .size(18.0)
                            .strong()
                            .color(p.emerald),
                    );
                }

                ui.add_space(8.0);
                ui.separator();
                let q = normalize_search(&self.spotlight_query);
                egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                    for app_item in self.state.apps.clone() {
                        if q.is_empty()
                            || normalize_search(&app_item.name).contains(&q)
                            || normalize_search(&app_item.target).contains(&q)
                        {
                            if ui
                                .selectable_label(false, fa(&format!("↗  {}", app_item.name)))
                                .clicked()
                            {
                                let _ = win32_shell::open_target(&app_item.target);
                                close_it = true;
                            }
                        }
                    }
                    for fld in self.state.folders.clone() {
                        if !q.is_empty() && normalize_search(&fld.name).contains(&q) {
                            if ui
                                .selectable_label(false, fa(&format!("📁  {}", fld.name)))
                                .clicked()
                            {
                                self.fm_dir = PathBuf::from(&fld.path);
                                self.section = Section::Folders;
                                self.refresh_dir();
                                close_it = true;
                            }
                        }
                    }
                });

                ui.add_space(6.0);
                if ui.button(fa("بستن (Esc)")).clicked() {
                    close_it = true;
                }
            });

        if close_it || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.spotlight_open = false;
        }
    }
}

impl eframe::App for MizkarApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Low-CPU idle tick: 1s normally, 250ms while Pomodoro counts down.
        let repaint_ms = if self.pomo_running { 250 } else { 1000 };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));

        self.refresh_metrics();

        // Global Alt+Space hotkey trigger
        if self.hotkey_flag.swap(false, Ordering::SeqCst) {
            self.spotlight_open = true;
            self.spotlight_query.clear();
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        // Ctrl+K inside app
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::K)) {
            self.spotlight_open = !self.spotlight_open;
            self.spotlight_query.clear();
        }

        // Pomodoro countdown
        if self.pomo_running && self.last_pomo_tick.elapsed() >= Duration::from_secs(1) {
            self.last_pomo_tick = Instant::now();
            if self.pomo_remaining_secs > 0 {
                self.pomo_remaining_secs -= 1;
            } else {
                self.pomo_running = false;
                self.notify("زمان تمرکز به پایان رسید!");
            }
        }

        // Auto-lock encrypted vault
        if self.vault_unlocked
            && self.vault_last_activity.elapsed().as_secs()
                >= self.state.settings.vault_auto_lock_secs
        {
            self.lock_vault();
            self.notify("گاوصندوق به صورت خودکار قفل شد.");
        }

        let p = Palette::from_theme(self.state.settings.dark_theme);
        self.draw_sidebar(ctx, &p);
        self.draw_topbar(ctx, &p);
        self.draw_bottom_dock(ctx, &p);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(p.canvas)
                    .inner_margin(egui::Margin::same(16.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| match self.section {
                    Section::Home => self.draw_home(ui, &p),
                    Section::Folders => self.draw_folders(ui, &p),
                    Section::Notes => self.draw_notes(ui, &p),
                    Section::Finance => self.draw_finance(ui, &p),
                    Section::Vault => self.draw_vault(ui, &p),
                    Section::Network => self.draw_network(ui, &p),
                    Section::Settings => self.draw_settings(ctx, ui, &p),
                });
            });

        self.draw_spotlight(ctx, &p);

        // Toast pill
        if let Some((msg, at)) = self.toast.clone() {
            if at.elapsed() < Duration::from_secs(3) {
                egui::Area::new(egui::Id::new("mizkar_toast"))
                    .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -56.0))
                    .show(ctx, |ui| {
                        egui::Frame::none()
                            .fill(p.card)
                            .stroke(Stroke::new(1.0, p.orange))
                            .rounding(Rounding::same(99.0))
                            .inner_margin(egui::Margin::symmetric(16.0, 8.0))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(fa(&msg)).size(12.5).color(p.text));
                            });
                    });
            } else {
                self.toast = None;
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.lock_vault();
        self.sync_server = None;
        win32_shell::emergency_restore_windows_shell();
    }
}
