//! Persistent launcher models, atomic JSON storage, CSV export, and ZIP utilities.

use crate::vault::VaultBlob;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Section {
    Home,
    Folders,
    Notes,
    Finance,
    Vault,
    Network,
    Settings,
}

impl Default for Section {
    fn default() -> Self {
        Self::Home
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub accent_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppShortcut {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub target: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickFolder {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: String,
    pub title: String,
    pub body: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkItem {
    pub id: String,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutineItem {
    pub id: String,
    pub name: String,
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderItem {
    pub id: String,
    pub text: String,
    pub time_label: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerTx {
    pub id: String,
    pub kind: String, // "income" | "expense"
    pub title: String,
    pub amount: f64,
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherSettings {
    pub dark_theme: bool,
    pub appbar_dock_enabled: bool,
    pub appbar_height_px: i32,
    pub hide_on_fullscreen: bool,
    pub replace_taskbar: bool, // ALWAYS false by default for zero Windows display interference
    pub autostart: bool,
    pub monthly_budget: f64,
    pub pomodoro_minutes: u32,
    pub phone_sync_port: u16,
    pub phone_sync_token: String,
    pub vault_auto_lock_secs: u64,
    pub dimmer_percent: u8,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            dark_theme: true,
            appbar_dock_enabled: false,
            appbar_height_px: 52,
            hide_on_fullscreen: true,
            replace_taskbar: false,
            autostart: false,
            monthly_budget: 25_000_000.0,
            pomodoro_minutes: 25,
            phone_sync_port: 8787,
            phone_sync_token: generate_token(8),
            vault_auto_lock_secs: 180,
            dimmer_percent: 72,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherState {
    pub active_workspace_id: String,
    pub workspaces: Vec<Workspace>,
    pub apps: Vec<AppShortcut>,
    pub folders: Vec<QuickFolder>,
    pub notes: Vec<NoteItem>,
    pub bookmarks: Vec<BookmarkItem>,
    pub routines: Vec<RoutineItem>,
    pub reminders: Vec<ReminderItem>,
    pub ledger: Vec<LedgerTx>,
    pub weekly_focus_hours: [f32; 7],
    pub vault_blob: Option<VaultBlob>,
    pub settings: LauncherSettings,
}

impl Default for LauncherState {
    fn default() -> Self {
        let user_home = home_dir_string();
        let desktop = format!("{user_home}\\Desktop");
        let downloads = format!("{user_home}\\Downloads");
        let documents = format!("{user_home}\\Documents");

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();

        Self {
            active_workspace_id: "ws-main".to_string(),
            workspaces: vec![
                Workspace {
                    id: "ws-main".into(),
                    name: "کار روزانه".into(),
                    subtitle: "ابزارهای پرکاربرد".into(),
                    accent_hex: "#F97316".into(),
                },
                Workspace {
                    id: "ws-dev".into(),
                    name: "برنامه‌نویسی".into(),
                    subtitle: "کد و ترمینال".into(),
                    accent_hex: "#2DD4BF".into(),
                },
                Workspace {
                    id: "ws-media".into(),
                    name: "رسانه".into(),
                    subtitle: "مرورگر و فایل‌ها".into(),
                    accent_hex: "#38BDF8".into(),
                },
            ],
            apps: vec![
                AppShortcut {
                    id: "app-1".into(),
                    workspace_id: "ws-main".into(),
                    name: "مرورگر فایل".into(),
                    target: "explorer.exe".into(),
                    pinned: true,
                },
                AppShortcut {
                    id: "app-2".into(),
                    workspace_id: "ws-main".into(),
                    name: "یادداشت‌بردار".into(),
                    target: "notepad.exe".into(),
                    pinned: true,
                },
                AppShortcut {
                    id: "app-3".into(),
                    workspace_id: "ws-main".into(),
                    name: "ماشین‌حساب ویندوز".into(),
                    target: "calc.exe".into(),
                    pinned: true,
                },
                AppShortcut {
                    id: "app-4".into(),
                    workspace_id: "ws-dev".into(),
                    name: "پاورشل".into(),
                    target: "powershell.exe".into(),
                    pinned: true,
                },
                AppShortcut {
                    id: "app-5".into(),
                    workspace_id: "ws-dev".into(),
                    name: "تنظیمات ویندوز".into(),
                    target: "ms-settings:".into(),
                    pinned: false,
                },
                AppShortcut {
                    id: "app-6".into(),
                    workspace_id: "ws-media".into(),
                    name: "مدیریت وظایف".into(),
                    target: "taskmgr.exe".into(),
                    pinned: true,
                },
            ],
            folders: vec![
                QuickFolder {
                    id: "fld-1".into(),
                    name: "دسکتاپ".into(),
                    path: desktop,
                },
                QuickFolder {
                    id: "fld-2".into(),
                    name: "دانلودها".into(),
                    path: downloads,
                },
                QuickFolder {
                    id: "fld-3".into(),
                    name: "اسناد".into(),
                    path: documents,
                },
            ],
            notes: vec![NoteItem {
                id: "note-1".into(),
                title: "خوش آمدید به میزکار Rust".into(),
                body: "این نسخه بومی بدون مرورگر داخلی اجرا می‌شود، رم بسیار کمی مصرف می‌کند و هیچ تداخلی با نوار وظیفه یا نواحی نمایشی ویندوز ندارد.".into(),
                updated_at: today.clone(),
            }],
            bookmarks: vec![
                BookmarkItem {
                    id: "bm-1".into(),
                    title: "جستجوی وب".into(),
                    url: "https://duckduckgo.com".into(),
                },
                BookmarkItem {
                    id: "bm-2".into(),
                    title: "گیت‌هاب".into(),
                    url: "https://github.com".into(),
                },
            ],
            routines: vec![RoutineItem {
                id: "rt-1".into(),
                name: "شروع سریع کار".into(),
                targets: vec!["explorer.exe".into(), "notepad.exe".into()],
            }],
            reminders: vec![
                ReminderItem {
                    id: "rm-1".into(),
                    text: "بررسی کارهای مهم امروز".into(),
                    time_label: "09:30".into(),
                    done: false,
                },
                ReminderItem {
                    id: "rm-2".into(),
                    text: "پشتیبان‌گیری از یادداشت‌ها".into(),
                    time_label: "20:00".into(),
                    done: false,
                },
            ],
            ledger: vec![
                LedgerTx {
                    id: "tx-1".into(),
                    kind: "income".into(),
                    title: "درآمد نمونه".into(),
                    amount: 12_000_000.0,
                    date: today.clone(),
                },
                LedgerTx {
                    id: "tx-2".into(),
                    kind: "expense".into(),
                    title: "هزینه اینترنت و ابزار".into(),
                    amount: 1_250_000.0,
                    date: today,
                },
            ],
            weekly_focus_hours: [3.2, 4.5, 2.8, 6.4, 3.6, 4.9, 2.4],
            vault_blob: None,
            settings: LauncherSettings::default(),
        }
    }
}

pub fn home_dir_string() -> String {
    if let Some(dirs) = directories::UserDirs::new() {
        return dirs.home_dir().to_string_lossy().to_string();
    }
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string())
}

pub fn data_file_path() -> PathBuf {
    if let Some(proj) = directories::ProjectDirs::from("ir", "Mizkar", "MizkarRust") {
        let dir = proj.config_dir();
        let _ = fs::create_dir_all(dir);
        return dir.join("data.json");
    }
    PathBuf::from("mizkar_rust_data.json")
}

pub fn load_state() -> LauncherState {
    let path = data_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return LauncherState::default();
    };
    serde_json::from_str::<LauncherState>(&raw).unwrap_or_default()
}

/// Atomic save (temp write + rename) to prevent JSON corruption on sudden shutdown.
pub fn save_state(state: &LauncherState) -> Result<(), String> {
    let path = data_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    {
        let mut f = File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().ok();
    }
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

pub fn export_backup(state: &LauncherState, dest: &Path) -> Result<(), String> {
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(dest, json).map_err(|e| e.to_string())
}

pub fn import_backup(src: &Path) -> Result<LauncherState, String> {
    let raw = fs::read_to_string(src).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|_| "ساختار فایل پشتیبان نامعتبر است".to_string())
}

/// Exports ledger transactions to CSV with UTF-8 BOM so Excel opens Persian text properly.
pub fn export_ledger_csv(txs: &[LedgerTx], dest: &Path) -> Result<(), String> {
    let mut out = String::from("\u{FEFF}تاریخ,نوع,عنوان,مبلغ\r\n");
    for tx in txs {
        let kind_fa = if tx.kind == "income" { "درآمد" } else { "هزینه" };
        let clean_title = tx.title.replace('"', "\"\"");
        out.push_str(&format!(
            "{},{},\"{}\",{}\r\n",
            tx.date,
            kind_fa,
            clean_title,
            tx.amount.round() as i64
        ));
    }
    fs::write(dest, out.as_bytes()).map_err(|e| e.to_string())
}

pub fn new_id(prefix: &str) -> String {
    let ts = chrono::Local::now().timestamp_nanos_opt().unwrap_or(0);
    format!("{prefix}-{ts}")
}

pub fn generate_token(len: usize) -> String {
    use rand::Rng;
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| CHARSET[rng.gen_range(0..CHARSET.len())] as char)
        .collect()
}

/// Recursively compresses a file or folder into a `.zip` archive using DEFLATE.
pub fn compress_to_zip(src: &Path, zip_dest: &Path) -> Result<(), String> {
    let file = File::create(zip_dest).map_err(|e| e.to_string())?;
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    if src.is_file() {
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        add_file_to_zip(&mut writer, src, &name, options)?;
    } else if src.is_dir() {
        add_dir_recursive(&mut writer, src, src, options)?;
    } else {
        return Err("مسیر انتخاب‌شده وجود ندارد".to_string());
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn add_dir_recursive(
    writer: &mut zip::ZipWriter<File>,
    root: &Path,
    current: &Path,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    let entries = fs::read_dir(current).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            writer
                .add_directory(format!("{rel}/"), options)
                .map_err(|e| e.to_string())?;
            add_dir_recursive(writer, root, &path, options)?;
        } else {
            add_file_to_zip(writer, &path, &rel, options)?;
        }
    }
    Ok(())
}

fn add_file_to_zip(
    writer: &mut zip::ZipWriter<File>,
    path: &Path,
    archive_name: &str,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    writer
        .start_file(archive_name, options)
        .map_err(|e| e.to_string())?;
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    writer.write_all(&buf).map_err(|e| e.to_string())
}

/// Safely extracts a `.zip` archive while preventing zip-slip path traversal.
pub fn extract_zip(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(safe_rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(safe_rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Copies a directory tree recursively (used by file manager Copy/Move).
pub fn copy_path_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_file() {
        fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
    } else if src.is_dir() {
        fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            let p = entry.path();
            let target = dst.join(entry.file_name());
            copy_path_recursive(&p, &target)?;
        }
        Ok(())
    } else {
        Err("فایل یا پوشه مبدا یافت نشد".to_string())
    }
}
