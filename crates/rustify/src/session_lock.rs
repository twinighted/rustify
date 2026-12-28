//! Watches for a locked session or a screen that is off, so that the window stops every frame
//! and every timer while nobody can see it. One blocking wait per system event, no polling.
use std::sync::atomic::{AtomicBool, Ordering};

static AWAY: AtomicBool = AtomicBool::new(false);

/// True while the session is locked, the screen is off or the system is going to sleep.
pub fn away() -> bool {
    AWAY.load(Ordering::Relaxed)
}

/// Starts watching for the state of the session and the screen. `waker` wakes the window when
/// the state may have changed. Does nothing on systems where this cannot be watched.
pub fn start(waker: Option<rust_glass::Waker>) {
    #[cfg(any(target_os = "linux", windows))]
    if let Some(waker) = waker {
        watch::start(waker);
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = waker;
}

#[cfg(target_os = "linux")]
mod watch {
    use super::Ordering;
    use rust_glass::Waker;
    use std::sync::OnceLock;
    use std::sync::atomic::AtomicBool;
    use zbus::blocking::{Connection, MessageIterator, Proxy};

    const SERVICE: &str = "org.freedesktop.login1";
    const MANAGER: &str = "/org/freedesktop/login1";
    const MANAGER_IFACE: &str = "org.freedesktop.login1.Manager";
    const SESSION_IFACE: &str = "org.freedesktop.login1.Session";

    static WAKER: OnceLock<Waker> = OnceLock::new();
    static LOCKED: AtomicBool = AtomicBool::new(false);
    static SLEEPING: AtomicBool = AtomicBool::new(false);

    pub(super) fn start(waker: Waker) {
        if WAKER.set(waker).is_err() {
            return;
        }
        let _ = std::thread::Builder::new().name("session-watch".into()).spawn(session);
        let _ = std::thread::Builder::new().name("sleep-watch".into()).spawn(sleep);
    }

    /// Publishes the state of both flags and wakes the window when it changed.
    fn update() {
        let away = LOCKED.load(Ordering::Relaxed) || SLEEPING.load(Ordering::Relaxed);
        if super::AWAY.swap(away, Ordering::Relaxed) != away {
            if let Some(waker) = WAKER.get() {
                waker.wake();
            }
        }
    }

    /// The session object of this process on the system bus.
    fn session_path(conn: &Connection) -> Option<zbus::zvariant::OwnedObjectPath> {
        let manager = Proxy::new(conn, SERVICE, MANAGER, MANAGER_IFACE).ok()?;
        manager.call("GetSessionByPID", &std::process::id()).ok()
    }

    /// Blocks on Lock and Unlock of the session. The signal stream is registered before the
    /// current state is read, so a lock or unlock that happens in between is never lost.
    fn session() {
        let Ok(conn) = Connection::system() else { return };
        let Some(path) = session_path(&conn) else { return };
        let rule = format!(
            "type='signal',sender='{SERVICE}',path='{}',interface='{SESSION_IFACE}'",
            path.as_str()
        );
        let Ok(signals) = MessageIterator::for_match_rule(rule.as_str(), &conn, Some(32)) else {
            return;
        };
        if let Ok(proxy) = Proxy::new(&conn, SERVICE, path.as_str().to_owned(), SESSION_IFACE) {
            if let Ok(locked) = proxy.get_property::<bool>("LockedHint") {
                LOCKED.store(locked, Ordering::Relaxed);
                update();
            }
        }
        for msg in signals {
            let Ok(msg) = msg else { break };
            let header = msg.header();
            let locked = match header.member().map(|m| m.as_str()) {
                Some("Lock") => Some(true),
                Some("Unlock") => Some(false),
                _ => None,
            };
            if let Some(locked) = locked {
                LOCKED.store(locked, Ordering::Relaxed);
                update();
            }
        }
    }

    /// Blocks on logind's PrepareForSleep. `true` means the system is about to sleep, `false`
    /// that it is awake again; the session lock state is read again then.
    fn sleep() {
        let Ok(conn) = Connection::system() else { return };
        let Ok(manager) = Proxy::new(&conn, SERVICE, MANAGER, MANAGER_IFACE) else {
            return;
        };
        let Ok(signals) = manager.receive_signal("PrepareForSleep") else { return };
        for msg in signals {
            let Ok((active,)) = msg.body().deserialize::<(bool,)>() else { continue };
            SLEEPING.store(active, Ordering::Relaxed);
            if !active {
                if let Some(path) = session_path(&conn) {
                    if let Ok(proxy) = Proxy::new(&conn, SERVICE, path.as_str().to_owned(), SESSION_IFACE) {
                        if let Ok(locked) = proxy.get_property::<bool>("LockedHint") {
                            LOCKED.store(locked, Ordering::Relaxed);
                        }
                    }
                }
            }
            update();
        }
    }
}

#[cfg(windows)]
mod watch {
    //! A message-only window on its own thread. WTS and power notifications arrive as window
    //! messages, so the thread sleeps in `GetMessageW` until Windows has something to say.
    use super::Ordering;
    use rust_glass::Waker;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::OnceLock;
    use std::sync::atomic::AtomicBool;

    type Hwnd = *mut c_void;
    type Hinstance = *mut c_void;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    #[repr(C)]
    struct WndClassExW {
        size: u32,
        style: u32,
        wnd_proc: Option<WndProc>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: Hinstance,
        icon: *mut c_void,
        cursor: *mut c_void,
        brush: *mut c_void,
        menu: *const u16,
        class_name: *const u16,
        icon_small: *mut c_void,
    }

    #[repr(C)]
    struct Message {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    /// `GUID_CONSOLE_DISPLAY_STATE`: the display is off, on or dimmed.
    const DISPLAY_STATE: Guid =
        Guid { data1: 0x6fe6_9556, data2: 0x704a, data3: 0x47a0, data4: [0x8f, 0x24, 0xc2, 0x8d, 0x93, 0x6f, 0xda, 0x47] };

    #[repr(C)]
    struct PowerSetting {
        guid: Guid,
        len: u32,
        data: [u8; 4],
    }

    const WM_POWERBROADCAST: u32 = 0x0218;
    const WM_WTSSESSION_CHANGE: u32 = 0x02b1;
    const PBT_POWERSETTINGCHANGE: usize = 0x8013;
    const WTS_CONSOLE_CONNECT: usize = 0x1;
    const WTS_CONSOLE_DISCONNECT: usize = 0x2;
    const WTS_SESSION_LOCK: usize = 0x7;
    const WTS_SESSION_UNLOCK: usize = 0x8;

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(class: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex_style: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32,
            w: i32, h: i32, parent: Hwnd, menu: *mut c_void, instance: Hinstance,
            param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(msg: *mut Message, hwnd: Hwnd, first: u32, last: u32) -> i32;
        fn DispatchMessageW(msg: *const Message) -> isize;
        fn RegisterPowerSettingNotification(
            handle: Hwnd, guid: *const Guid, flags: u32,
        ) -> *mut c_void;
    }
    #[link(name = "wtsapi32")]
    extern "system" {
        fn WTSRegisterSessionNotification(hwnd: Hwnd, flags: u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Hinstance;
    }

    static WAKER: OnceLock<Waker> = OnceLock::new();
    static LOCKED: AtomicBool = AtomicBool::new(false);
    static DISPLAY_OFF: AtomicBool = AtomicBool::new(false);

    fn update() {
        let away = LOCKED.load(Ordering::Relaxed) || DISPLAY_OFF.load(Ordering::Relaxed);
        if super::AWAY.swap(away, Ordering::Relaxed) != away {
            if let Some(waker) = WAKER.get() {
                waker.wake();
            }
        }
    }

    unsafe extern "system" fn window_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub(super) fn start(waker: Waker) {
        if WAKER.set(waker).is_err() {
            return;
        }
        let _ = std::thread::Builder::new().name("lock-watch".into()).spawn(watch);
    }

    fn watch() {
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class_name: Vec<u16> = "RustifySessionWatch\0".encode_utf16().collect();
            let class = WndClassExW {
                size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0,
                wnd_proc: Some(window_proc),
                cls_extra: 0,
                wnd_extra: 0,
                instance,
                icon: null_mut(),
                cursor: null_mut(),
                brush: null_mut(),
                menu: std::ptr::null(),
                class_name: class_name.as_ptr(),
                icon_small: null_mut(),
            };
            if RegisterClassExW(&class) == 0 {
                return;
            }
            let hwnd = CreateWindowExW(
                0, class_name.as_ptr(), class_name.as_ptr(), 0, 0, 0, 0, 0,
                (-3isize) as Hwnd, // HWND_MESSAGE
                null_mut(), instance, null_mut(),
            );
            if hwnd.is_null() {
                return;
            }
            // Session lock, unlock and console switches (fast user switching, secure desktop).
            WTSRegisterSessionNotification(hwnd, 0); // NOTIFY_FOR_THIS_SESSION
            // Display on, off and dimmed.
            RegisterPowerSettingNotification(hwnd, &DISPLAY_STATE, 0); // DEVICE_NOTIFY_WINDOW_HANDLE
            let mut msg: Message = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                match msg.message {
                    WM_WTSSESSION_CHANGE => {
                        let locked = match msg.wparam {
                            WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT => Some(true),
                            WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT => Some(false),
                            _ => None,
                        };
                        if let Some(locked) = locked {
                            LOCKED.store(locked, Ordering::Relaxed);
                            update();
                        }
                    }
                    WM_POWERBROADCAST if msg.wparam == PBT_POWERSETTINGCHANGE => {
                        let setting = &*(msg.lparam as *const PowerSetting);
                        if setting.guid == DISPLAY_STATE {
                            // 0 is off, 1 is on, 2 is dimmed.
                            DISPLAY_OFF.store(setting.data[0] == 0, Ordering::Relaxed);
                            update();
                        }
                    }
                    _ => {}
                }
                DispatchMessageW(&msg);
            }
        }
    }
}
