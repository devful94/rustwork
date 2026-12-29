#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod math_eval;
mod models;
mod persian_text;
mod phone_sync;
mod vault;
mod win32_shell;

use eframe::egui;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn load_persian_font(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\tahoma.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts
                .font_data
                .insert("mizkar_fa".to_owned(), egui::FontData::from_owned(bytes));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "mizkar_fa".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "mizkar_fa".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

fn main() -> eframe::Result<()> {
    // Ensure crisp Per-Monitor V2 scaling on both MSVC and GNU Windows builds.
    win32_shell::enable_per_monitor_v2_dpi();

    // Always restore Windows AppBar / taskbar reservations if a panic ever happens.
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        win32_shell::emergency_restore_windows_shell();
        prev_hook(info);
    }));

    let _shell_guard = win32_shell::ShellGuard;

    if !win32_shell::acquire_single_instance() {
        return Ok(());
    }

    let hotkey_flag = Arc::new(AtomicBool::new(false));
    win32_shell::spawn_global_hotkey_listener(Arc::clone(&hotkey_flag));

    // Clamp initial launcher geometry strictly inside Windows rcWork (never covers taskbar).
    let (size, pos) = win32_shell::compute_safe_launcher_geometry(1180.0, 740.0);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_position(pos)
            .with_min_inner_size([860.0, 580.0])
            .with_title("میزکار — Native Rust Launcher"),
        ..Default::default()
    };

    eframe::run_native(
        "میزکار — Native Rust Launcher",
        options,
        Box::new(move |cc| {
            load_persian_font(&cc.egui_ctx);
            Ok(Box::new(app::MizkarApp::new(cc, hotkey_flag)))
        }),
    )
}
