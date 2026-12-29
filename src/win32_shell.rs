//! Zero-interference Windows display area management & native Win32 shell utilities.
//!
//! Guarantees:
//! - Respects Windows `MonitorInfo.rcWork` and `SPI_GETWORKAREA` so windows never cover the taskbar.
//! - Uses Windows AppBar (`SHAppBarMessage`) if dock reservation is enabled, and ALWAYS removes
//!   the reservation cleanly via `Drop` and panic hooks.
//! - Auto-detects fullscreen apps/games (`SHQueryUserNotificationState` + rect coverage).
//! - Leaves the Windows taskbar visible by default and guarantees restoration on exit.

use std::sync::atomic::{AtomicBool, Ordering};

static TASKBAR_HIDDEN: AtomicBool = AtomicBool::new(false);
static APPBAR_REGISTERED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WorkArea {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(320)
    }
    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(240)
    }
}

#[derive(Debug, Clone)]
pub struct RunningWindow {
    pub hwnd: isize,
    pub title: String,
    pub process_hint: String,
}

#[derive(Debug, Clone)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: String,
}

/// Restores any reserved Windows AppBar area or hidden taskbar safely.
/// Called from normal shutdown AND from the global panic hook.
pub fn emergency_restore_windows_shell() {
    #[cfg(windows)]
    {
        if APPBAR_REGISTERED.swap(false, Ordering::SeqCst) {
            win_impl::unregister_appbar();
        }
        if TASKBAR_HIDDEN.swap(false, Ordering::SeqCst) {
            win_impl::set_taskbar_visible(true);
        }
    }
}

/// Ensures only one instance of MizkarRust runs at a time. Returns `false` if already running.
pub fn acquire_single_instance() -> bool {
    #[cfg(windows)]
    {
        win_impl::acquire_single_instance()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Returns the active primary monitor's **work area** (excluding the Windows taskbar & docked AppBars).
pub fn get_primary_work_area() -> WorkArea {
    #[cfg(windows)]
    {
        win_impl::get_work_area()
    }
    #[cfg(not(windows))]
    {
        WorkArea {
            left: 0,
            top: 0,
            right: 1440,
            bottom: 860,
        }
    }
}

/// Enables Per-Monitor V2 DPI awareness at runtime (ensures sharp scaling on both MSVC and GNU builds).
pub fn enable_per_monitor_v2_dpi() {
    #[cfg(windows)]
    {
        win_impl::enable_per_monitor_v2_dpi();
    }
}

/// Computes safe initial window size & position strictly inside Windows `rcWork`.
pub fn compute_safe_launcher_geometry(desired_w: f32, desired_h: f32) -> ([f32; 2], [f32; 2]) {
    let wa = get_primary_work_area();
    let max_w = (wa.width() as f32 - 32.0).max(760.0);
    let max_h = (wa.height() as f32 - 32.0).max(520.0);
    let w = desired_w.min(max_w);
    let h = desired_h.min(max_h);
    let x = wa.left as f32 + ((wa.width() as f32 - w) * 0.5).max(0.0);
    let y = wa.top as f32 + ((wa.height() as f32 - h) * 0.5).max(0.0);
    ([w, h], [x, y])
}

/// Reserves or releases a non-overlapping bottom dock strip via Windows `SHAppBarMessage`.
pub fn set_appbar_bottom_reservation(enable: bool, height_px: i32) {
    #[cfg(windows)]
    {
        if enable {
            win_impl::register_bottom_appbar(height_px.clamp(40, 88));
            APPBAR_REGISTERED.store(true, Ordering::SeqCst);
        } else if APPBAR_REGISTERED.swap(false, Ordering::SeqCst) {
            win_impl::unregister_appbar();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (enable, height_px);
    }
}

/// Optionally hides/shows the Windows taskbar (OFF by default; ALWAYS restored on exit/panic).
pub fn set_windows_taskbar_visible(visible: bool) {
    #[cfg(windows)]
    {
        TASKBAR_HIDDEN.store(!visible, Ordering::SeqCst);
        win_impl::set_taskbar_visible(visible);
    }
    #[cfg(not(windows))]
    {
        let _ = visible;
    }
}

/// Detects whether a fullscreen game, video, or presentation owns the screen.
pub fn is_fullscreen_busy() -> bool {
    #[cfg(windows)]
    {
        win_impl::is_fullscreen_busy()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Starts a lightweight background Win32 thread listening for `Alt + Space` global hotkey.
pub fn spawn_global_hotkey_listener(on_trigger: std::sync::Arc<AtomicBool>) {
    #[cfg(windows)]
    {
        std::thread::Builder::new()
            .name("mizkar-hotkey".into())
            .spawn(move || win_impl::hotkey_loop(on_trigger))
            .ok();
    }
    #[cfg(not(windows))]
    {
        let _ = on_trigger;
    }
}

/// Opens a file, executable, folder, or URL using the OS default handler.
pub fn open_target(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("مسیر خالی است".to_string());
    }
    #[cfg(windows)]
    {
        win_impl::shell_execute(trimmed)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Opens a path in Windows File Explorer.
pub fn open_in_explorer(path: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let p = std::path::Path::new(path);
        let arg = if p.is_file() {
            format!("/select,\"{}\"", path)
        } else {
            format!("\"{}\"", path)
        };
        std::process::Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        open_target(path)
    }
}

/// Opens Windows Terminal or PowerShell at the specified directory.
pub fn open_terminal_at(dir: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let try_wt = std::process::Command::new("wt.exe")
            .args(["-d", dir])
            .spawn();
        if try_wt.is_ok() {
            return Ok(());
        }
        std::process::Command::new("powershell.exe")
            .args(["-NoExit", "-Command", &format!("Set-Location -LiteralPath '{}'", dir.replace('\'', "''"))])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Err("فقط در ویندوز پشتیبانی می‌شود".to_string())
    }
}

/// Lists visible desktop windows (excludes toolwindows and shell hosts).
pub fn list_open_windows() -> Vec<RunningWindow> {
    #[cfg(windows)]
    {
        win_impl::list_open_windows()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Restores/focuses or minimizes a window handle safely.
pub fn toggle_window_focus(hwnd: isize) {
    #[cfg(windows)]
    {
        win_impl::toggle_window_focus(hwnd);
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
    }
}

/// Sends standard Windows virtual media keys (`play_pause`, `next`, `prev`, `mute`, `vol_up`, `vol_down`).
pub fn send_media_key(action: &str) {
    #[cfg(windows)]
    {
        let vk: u8 = match action {
            "play_pause" => 0xB3,
            "next" => 0xB0,
            "prev" => 0xB1,
            "mute" => 0xAD,
            "vol_up" => 0xAF,
            "vol_down" => 0xAE,
            _ => return,
        };
        win_impl::press_vk(vk);
    }
    #[cfg(not(windows))]
    {
        let _ = action;
    }
}

/// Executes Windows power action (`lock`, `sleep`, `restart`, `shutdown`).
pub fn power_action(action: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_impl::power_action(action)
    }
    #[cfg(not(windows))]
    {
        let _ = action;
        Err("دستور برق سیستم فقط روی ویندوز فعال است".to_string())
    }
}

/// Enables/disables auto-start on Windows sign-in (`HKCU\...\Run`).
pub fn set_autostart(enable: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enable {
            let val = format!("\"{}\"", exe.display());
            let status = std::process::Command::new("reg")
                .args(["add", key, "/v", "MizkarRust", "/t", "REG_SZ", "/d", &val, "/f"])
                .status()
                .map_err(|e| e.to_string())?;
            if status.success() {
                Ok(())
            } else {
                Err("ثبت در استارتاپ ویندوز ناموفق بود".to_string())
            }
        } else {
            let _ = std::process::Command::new("reg")
                .args(["delete", key, "/v", "MizkarRust", "/f"])
                .status();
            Ok(())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
        Ok(())
    }
}

/// Checks current local IPv4 address using a non-blocking UDP socket connect.
pub fn get_local_ip() -> String {
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

/// Quick internet reachability check (non-blocking timeout).
pub fn check_internet() -> bool {
    let addr = std::net::SocketAddr::from(([1, 1, 1, 1], 53));
    std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(650)).is_ok()
}

/// Scans nearby Wi-Fi networks via `netsh` without blocking the UI thread.
pub fn scan_wifi_networks() -> Vec<WifiNetwork> {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("netsh")
            .args(["wlan", "show", "networks", "mode=bssid"])
            .output();
        let Ok(output) = out else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut results = Vec::new();
        let mut current_ssid = String::new();
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with("SSID ") && t.contains(':') {
                let parts: Vec<&str> = t.splitn(2, ':').collect();
                if parts.len() == 2 {
                    current_ssid = parts[1].trim().to_string();
                }
            } else if t.starts_with("Signal") && t.contains(':') && !current_ssid.is_empty() {
                let parts: Vec<&str> = t.splitn(2, ':').collect();
                let sig = parts.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
                if !results.iter().any(|w: &WifiNetwork| w.ssid == current_ssid) {
                    results.push(WifiNetwork {
                        ssid: current_ssid.clone(),
                        signal: sig,
                    });
                }
            }
        }
        results
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Guard object placed at top of `main()` so Windows display reservations are always cleaned up.
pub struct ShellGuard;
impl Drop for ShellGuard {
    fn drop(&mut self) {
        emergency_restore_windows_shell();
    }
}

/// Blocks deletion of critical Windows system directories.
pub fn is_protected_path(path: &std::path::Path) -> bool {
    let s = path.to_string_lossy().to_lowercase();
    if s.len() <= 3 && s.ends_with('\\') {
        return true;
    }
    let protected = [
        "c:\\windows",
        "c:\\program files",
        "c:\\program files (x86)",
        "c:\\users",
        "c:\\programdata",
    ];
    protected.iter().any(|p| s == *p)
}

#[cfg(windows)]
mod win_impl {
    use super::{RunningWindow, WorkArea};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    const SPI_GETWORKAREA: u32 = 0x0030;
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_MINIMIZE: i32 = 6;
    const SW_RESTORE: i32 = 9;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: i32 = 0x0000_0080;
    const WM_HOTKEY: u32 = 0x0312;
    const MOD_ALT: u32 = 0x0001;
    const VK_SPACE: u32 = 0x20;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const ABM_NEW: u32 = 0;
    const ABM_REMOVE: u32 = 1;
    const ABM_QUERYPOS: u32 = 2;
    const ABM_SETPOS: u32 = 3;
    const ABE_BOTTOM: u32 = 3;
    const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 3;
    const QUNS_BUSY: i32 = 2;
    const QUNS_PRESENTATION_MODE: i32 = 4;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct APPBARDATA {
        cb_size: u32,
        hwnd: isize,
        u_callback_message: u32,
        u_edge: u32,
        rc: RECT,
        l_param: isize,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MSG {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    type EnumWindowsProc = extern "system" fn(isize, isize) -> i32;

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(ui_action: u32, ui_param: u32, pv_param: *mut RECT, f_win_ini: u32) -> i32;
        fn FindWindowW(cls: *const u16, title: *const u16) -> isize;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowRect(hwnd: isize, rect: *mut RECT) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        fn GetWindowTextLengthW(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, buf: *mut u16, max_count: i32) -> i32;
        fn EnumWindows(cb: EnumWindowsProc, lparam: isize) -> i32;
        fn RegisterHotKey(hwnd: isize, id: i32, mods: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
        fn GetMessageW(msg: *mut MSG, hwnd: isize, min: u32, max: u32) -> i32;
        fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
        fn LockWorkStation() -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: isize, initial_owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
        fn LoadLibraryW(name: *const u16) -> isize;
        fn GetModuleHandleW(name: *const u16) -> isize;
        fn GetProcAddress(module: isize, name: *const u8) -> *const core::ffi::c_void;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show_cmd: i32,
        ) -> isize;
        fn SHAppBarMessage(dw_message: u32, p_data: *mut APPBARDATA) -> usize;
        fn SHQueryUserNotificationState(pquns: *mut i32) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn enable_per_monitor_v2_dpi() {
        let user32 = wide("user32.dll");
        unsafe {
            let mut hmod = GetModuleHandleW(user32.as_ptr());
            if hmod == 0 {
                hmod = LoadLibraryW(user32.as_ptr());
            }
            if hmod != 0 {
                let proc_name = b"SetProcessDpiAwarenessContext\0";
                let sym = GetProcAddress(hmod, proc_name.as_ptr());
                if !sym.is_null() {
                    let f: extern "system" fn(isize) -> i32 = std::mem::transmute(sym);
                    // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 == -4
                    f(-4isize);
                }
            }
        }
    }

    pub fn acquire_single_instance() -> bool {
        let name = wide("Mizkar_Rust_Native_Launcher_Mutex");
        unsafe {
            let handle = CreateMutexW(0, 1, name.as_ptr());
            if handle == 0 {
                return true;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let title = wide("میزکار — Native Rust Launcher");
                let existing = FindWindowW(std::ptr::null(), title.as_ptr());
                if existing != 0 {
                    if IsIconic(existing) != 0 {
                        ShowWindow(existing, SW_RESTORE);
                    }
                    SetForegroundWindow(existing);
                }
                return false;
            }
            true
        }
    }

    pub fn get_work_area() -> WorkArea {
        let mut r = RECT::default();
        unsafe {
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r, 0) != 0 && r.right > r.left {
                WorkArea {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                }
            } else {
                WorkArea {
                    left: 0,
                    top: 0,
                    right: GetSystemMetrics(0).max(1280),
                    bottom: (GetSystemMetrics(1) - 48).max(720),
                }
            }
        }
    }

    pub fn register_bottom_appbar(height_px: i32) {
        unsafe {
            let title = wide("میزکار — Native Rust Launcher");
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if hwnd == 0 {
                return;
            }
            let sw = GetSystemMetrics(0);
            let sh = GetSystemMetrics(1);
            let mut abd = APPBARDATA {
                cb_size: std::mem::size_of::<APPBARDATA>() as u32,
                hwnd,
                u_callback_message: 0x0400 + 211,
                u_edge: ABE_BOTTOM,
                rc: RECT {
                    left: 0,
                    top: (sh - height_px).max(0),
                    right: sw,
                    bottom: sh,
                },
                l_param: 0,
            };
            SHAppBarMessage(ABM_NEW, &mut abd);
            SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            abd.rc.top = (abd.rc.bottom - height_px).max(0);
            SHAppBarMessage(ABM_SETPOS, &mut abd);
        }
    }

    pub fn unregister_appbar() {
        unsafe {
            let title = wide("میزکار — Native Rust Launcher");
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            let mut abd = APPBARDATA {
                cb_size: std::mem::size_of::<APPBARDATA>() as u32,
                hwnd,
                u_callback_message: 0,
                u_edge: ABE_BOTTOM,
                rc: RECT::default(),
                l_param: 0,
            };
            SHAppBarMessage(ABM_REMOVE, &mut abd);
        }
    }

    pub fn set_taskbar_visible(visible: bool) {
        let cmd = if visible { SW_SHOW } else { SW_HIDE };
        let primary = wide("Shell_TrayWnd");
        let secondary = wide("Shell_SecondaryTrayWnd");
        unsafe {
            let h1 = FindWindowW(primary.as_ptr(), std::ptr::null());
            if h1 != 0 {
                ShowWindow(h1, cmd);
            }
            let h2 = FindWindowW(secondary.as_ptr(), std::ptr::null());
            if h2 != 0 {
                ShowWindow(h2, cmd);
            }
        }
    }

    pub fn is_fullscreen_busy() -> bool {
        unsafe {
            let mut state = 0i32;
            if SHQueryUserNotificationState(&mut state) == 0 {
                if matches!(state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE) {
                    return true;
                }
            }
            let fg = GetForegroundWindow();
            if fg == 0 {
                return false;
            }
            let mut r = RECT::default();
            if GetWindowRect(fg, &mut r) == 0 {
                return false;
            }
            let sw = GetSystemMetrics(0);
            let sh = GetSystemMetrics(1);
            r.left <= 0 && r.top <= 0 && r.right >= sw && r.bottom >= sh
        }
    }

    pub fn hotkey_loop(flag: Arc<AtomicBool>) {
        unsafe {
            if RegisterHotKey(0, 1, MOD_ALT, VK_SPACE) == 0 {
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    flag.store(true, Ordering::SeqCst);
                }
            }
            UnregisterHotKey(0, 1);
        }
    }

    pub fn shell_execute(target: &str) -> Result<(), String> {
        let op = wide("open");
        let file = wide(target);
        unsafe {
            let res = ShellExecuteW(0, op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOW);
            if res > 32 {
                Ok(())
            } else {
                Err(format!("خطا در اجرای هدف (کد {res})"))
            }
        }
    }

    extern "system" fn enum_proc(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            if (GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW) != 0 {
                return 1;
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return 1;
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
            if copied <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&buf[..copied as usize]);
            if matches!(title.as_str(), "Program Manager" | "Windows Input Experience" | "Settings") {
                return 1;
            }
            let list = &mut *(lparam as *mut Vec<RunningWindow>);
            let hint = title
                .rsplit(" - ")
                .next()
                .unwrap_or(&title)
                .chars()
                .take(18)
                .collect();
            list.push(RunningWindow {
                hwnd,
                title,
                process_hint: hint,
            });
            1
        }
    }

    pub fn list_open_windows() -> Vec<RunningWindow> {
        let mut list: Vec<RunningWindow> = Vec::new();
        unsafe {
            EnumWindows(enum_proc, (&mut list as *mut Vec<RunningWindow>) as isize);
        }
        list.truncate(24);
        list
    }

    pub fn toggle_window_focus(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            if GetForegroundWindow() == hwnd && IsIconic(hwnd) == 0 {
                ShowWindow(hwnd, SW_MINIMIZE);
            } else {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn press_vk(vk: u8) {
        unsafe {
            keybd_event(vk, 0, 0, 0);
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn power_action(action: &str) -> Result<(), String> {
        match action {
            "lock" => unsafe {
                LockWorkStation();
                Ok(())
            },
            "sleep" => unsafe {
                let lib_name = wide("powrprof.dll");
                let hmod = LoadLibraryW(lib_name.as_ptr());
                if hmod == 0 {
                    return Err("کتابخانه powrprof.dll بارگذاری نشد".to_string());
                }
                let sym = GetProcAddress(hmod, b"SetSuspendState\0".as_ptr());
                if sym.is_null() {
                    return Err("تابع SetSuspendState یافت نشد".to_string());
                }
                let set_suspend: extern "system" fn(i32, i32, i32) -> i32 =
                    std::mem::transmute(sym);
                set_suspend(0, 0, 0);
                Ok(())
            },
            "restart" => std::process::Command::new("shutdown")
                .args(["/r", "/t", "0"])
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "shutdown" => std::process::Command::new("shutdown")
                .args(["/s", "/t", "0"])
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string()),
            _ => Err("دستور نامعتبر است".to_string()),
        }
    }
}
