use super::binding::{
    ally_back_buttons, gamepad, is_windows_modifier_scan_code, windows_scan_code,
    windows_virtual_key_scan_code, Backend, ComboMatcher, HotkeyMatcher, Modifiers, TriggerSource,
    WindowsShiftTracker,
};
use super::{BackendResult, Context, PlatformStatus, StartOptions};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, MAPVK_VK_TO_VSC_EX, VK_CONTROL, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, RegisterRawInputDevices,
    HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICELIST, RAWINPUTHEADER, RIDEV_INPUTSINK,
    RIDEV_REMOVE, RIDI_DEVICEINFO, RIDI_DEVICENAME, RID_DEVICE_INFO, RID_INPUT, RIM_TYPEHID,
    RIM_TYPEKEYBOARD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer,
    PeekMessageW, PostThreadMessageW, RegisterClassW, SetTimer, UnregisterClassW, HWND_MESSAGE,
    MSG, PM_NOREMOVE, RI_KEY_BREAK, WM_INPUT, WM_QUIT, WM_TIMER, WNDCLASSW,
};

const BACK_BUTTON_TIMER_IDS: [usize; 2] = [1, 2];
const READY_TIMEOUT: Duration = Duration::from_secs(2);
const XINPUT_POLL_INTERVAL: Duration = Duration::from_millis(16);
const XINPUT_RECONNECT_INTERVAL: Duration = Duration::from_secs(1);
const XINPUT_USER_COUNT: usize = 4;
const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;
const KEYBOARD_OVERRUN_MAKE_CODE: u16 = 0xFF;
const PRINT_SCREEN_SCAN_CODE: u16 = 0xE037;
const PRINT_SCREEN_MODIFIER_GRACE: Duration = Duration::from_millis(500);

#[derive(Default)]
struct RawInputControl {
    thread_id: AtomicU32,
    cancelled: AtomicBool,
}

impl RawInputControl {
    fn publish_thread(&self, context: &Context) -> bool {
        self.thread_id
            .store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        !self.cancelled.load(Ordering::SeqCst) && !context.is_stopped()
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let thread_id = self.thread_id.load(Ordering::SeqCst);
        if thread_id != 0 {
            unsafe {
                PostThreadMessageW(thread_id, WM_QUIT, 0, 0);
            }
        }
    }
}

struct RawInputThread {
    handle: JoinHandle<()>,
    control: Arc<RawInputControl>,
}

pub struct Runtime {
    keyboard: Option<RawInputThread>,
    gamepad: Option<JoinHandle<()>>,
    back_buttons: Option<RawInputThread>,
}

impl Runtime {
    pub fn stop(self) {
        if let Some(keyboard) = self.keyboard {
            keyboard.control.cancel();
            let _ = keyboard.handle.join();
        }
        if let Some(gamepad) = self.gamepad {
            gamepad.thread().unpark();
            let _ = gamepad.join();
        }
        if let Some(back_buttons) = self.back_buttons {
            back_buttons.control.cancel();
            let _ = back_buttons.handle.join();
        }
    }
}

pub fn probe(options: StartOptions) -> PlatformStatus {
    PlatformStatus {
        keyboard: if options.keyboard {
            BackendResult::active(Backend::WindowsRawInput)
        } else {
            BackendResult::disabled()
        },
        gamepad: if options.gamepad {
            BackendResult::active(Backend::XInput)
        } else {
            BackendResult::disabled()
        },
        wayland_session: false,
    }
}

pub fn start(context: Arc<Context>, options: StartOptions) -> (Runtime, PlatformStatus) {
    let mut status = probe(options);
    let mut runtime = Runtime {
        keyboard: None,
        gamepad: None,
        back_buttons: None,
    };

    // Raw Input keyboard delivery goes to one window per process: when the
    // back buttons are remapped to keys, their thread also serves the hotkey.
    let shared_keyboard = options.back_buttons && options.back_button_keys.has_keys();

    if options.keyboard && !shared_keyboard {
        let (ready, receiver) = mpsc::sync_channel(1);
        let control = Arc::new(RawInputControl::default());
        let thread_control = control.clone();
        let thread_context = context.clone();
        match thread::Builder::new()
            .name("hydra-screenshot-raw-input".into())
            .spawn(move || run_raw_input(&thread_context, &thread_control, ready))
        {
            Ok(handle) => match receiver.recv_timeout(READY_TIMEOUT) {
                Ok(Ok(())) => runtime.keyboard = Some(RawInputThread { handle, control }),
                Ok(Err(error)) => {
                    status.keyboard = BackendResult::unavailable(error);
                    let _ = handle.join();
                }
                Err(_) => {
                    status.keyboard = BackendResult::unavailable("raw-input-timeout");
                    control.cancel();
                    runtime.keyboard = Some(RawInputThread { handle, control });
                }
            },
            Err(_) => status.keyboard = BackendResult::unavailable("thread-failed"),
        }
    }

    if options.gamepad {
        let thread_context = context.clone();
        match thread::Builder::new()
            .name("hydra-screenshot-xinput".into())
            .spawn(move || run_xinput(&thread_context))
        {
            Ok(handle) => runtime.gamepad = Some(handle),
            Err(_) => status.gamepad = BackendResult::unavailable("thread-failed"),
        }
    }

    if options.back_buttons {
        runtime.back_buttons = start_back_buttons(
            &context,
            options.back_button_keys,
            options.keyboard && shared_keyboard,
        );
        if options.keyboard && shared_keyboard && runtime.back_buttons.is_none() {
            status.keyboard = BackendResult::unavailable("raw-input-failed");
        }
    }

    (runtime, status)
}

/// Listens to the ROG Ally M1/M2 back buttons. Best effort: on a machine
/// without the ASUS collection the registration simply receives nothing.
fn start_back_buttons(
    context: &Arc<Context>,
    keys: ally_back_buttons::KeyMap,
    hotkey: bool,
) -> Option<RawInputThread> {
    let (ready, receiver) = mpsc::sync_channel(1);
    let control = Arc::new(RawInputControl::default());
    let thread_control = control.clone();
    let thread_context = context.clone();
    let handle = thread::Builder::new()
        .name("hydra-screenshot-ally-back-buttons".into())
        .spawn(move || run_back_buttons(&thread_context, &thread_control, ready, keys, hotkey))
        .ok()?;
    match receiver.recv_timeout(READY_TIMEOUT) {
        Ok(Ok(())) => Some(RawInputThread { handle, control }),
        Ok(Err(_)) => {
            let _ = handle.join();
            None
        }
        Err(_) => {
            control.cancel();
            Some(RawInputThread { handle, control })
        }
    }
}

fn register_back_buttons(window: HWND, remove: bool) -> bool {
    let device = RAWINPUTDEVICE {
        usUsagePage: ally_back_buttons::USAGE_PAGE,
        usUsage: ally_back_buttons::USAGE,
        dwFlags: if remove {
            RIDEV_REMOVE
        } else {
            RIDEV_INPUTSINK
        },
        hwndTarget: if remove { null_mut() } else { window },
    };
    unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
}

fn run_back_buttons(
    context: &Context,
    control: &RawInputControl,
    ready: mpsc::SyncSender<Result<(), &'static str>>,
    keys: ally_back_buttons::KeyMap,
    hotkey: bool,
) {
    let mut message: MSG = unsafe { zeroed() };
    unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE) };
    if !control.publish_thread(context) {
        let _ = ready.send(Err("raw-input-cancelled"));
        return;
    }

    let class_name = wide("HydraScreenshotAllyBackButtons");
    let instance = unsafe { GetModuleHandleW(null()) };
    let class = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        hInstance: instance,
        lpszClassName: class_name.as_ptr(),
        ..unsafe { zeroed() }
    };
    if unsafe { RegisterClassW(&class) } == 0
        && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
    {
        let _ = ready.send(Err("raw-input-failed"));
        return;
    }
    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null(),
        )
    };
    let wants_keyboard = keys.has_keys();
    if window.is_null()
        || !register_back_buttons(window, false)
        || (wants_keyboard && !register_keyboard(window, false))
    {
        unsafe {
            if !window.is_null() {
                DestroyWindow(window);
            }
            UnregisterClassW(class_name.as_ptr(), instance);
        }
        let _ = ready.send(Err("raw-input-failed"));
        return;
    }
    let _ = ready.send(Ok(()));

    let mut matchers: [ally_back_buttons::PressMatcher; 2] = Default::default();
    let mut asus_keyboards: HashMap<usize, bool> = HashMap::new();
    let mut keyboard = KeyboardState {
        hotkey: HotkeyMatcher::default(),
        shift: WindowsShiftTracker::new(key_down(VK_LSHIFT), key_down(VK_RSHIFT)),
        print_screen_down: false,
        modifier_releases: ModifierReleases::default(),
    };
    let mut buffer: Vec<u8> = Vec::new();
    let mut events: Vec<(ally_back_buttons::Button, ally_back_buttons::PressEvent)> = Vec::new();
    loop {
        match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
            0 | -1 => break,
            _ => {}
        }
        let now = Instant::now();
        if message.message == WM_INPUT {
            if let Some(key) = read_keyboard_key(message.lParam) {
                let is_asus = *asus_keyboards
                    .entry(key.device as usize)
                    .or_insert_with(|| {
                        device_name(key.device)
                            .is_some_and(|name| name.to_ascii_uppercase().contains("VID_0B05"))
                    });
                match keys.button_for_key(key.code).filter(|_| is_asus) {
                    Some(button) => events.extend(
                        matchers[button as usize]
                            .on_state(key.pressed, now)
                            .map(|event| (button, event)),
                    ),
                    None if hotkey => handle_raw_input(context, &mut keyboard, message.lParam),
                    None => {}
                }
            } else if let Some(button) = keys.button_for_report() {
                read_hid_reports(message.lParam, &mut buffer, |report| {
                    events.extend(
                        matchers[button as usize]
                            .on_report(report, now)
                            .map(|event| (button, event)),
                    );
                });
            }
        } else if message.message == WM_TIMER {
            for button in [ally_back_buttons::Button::M1, ally_back_buttons::Button::M2] {
                if message.wParam == BACK_BUTTON_TIMER_IDS[button as usize] {
                    events.extend(
                        matchers[button as usize]
                            .on_tick(now)
                            .map(|event| (button, event)),
                    );
                }
            }
        }
        for (button, event) in events.drain(..) {
            let timer_id = BACK_BUTTON_TIMER_IDS[button as usize];
            match event {
                ally_back_buttons::PressEvent::Pressed => unsafe {
                    SetTimer(
                        window,
                        timer_id,
                        ally_back_buttons::LONG_PRESS.as_millis() as u32,
                        None,
                    );
                },
                ally_back_buttons::PressEvent::Short | ally_back_buttons::PressEvent::Long => {
                    unsafe { KillTimer(window, timer_id) };
                    let long = event == ally_back_buttons::PressEvent::Long;
                    context.emit(button.trigger(long), Backend::WindowsRawInput);
                }
            }
        }
        unsafe { DispatchMessageW(&message) };
    }

    for timer_id in BACK_BUTTON_TIMER_IDS {
        unsafe { KillTimer(window, timer_id) };
    }
    if wants_keyboard {
        register_keyboard(window, true);
    }
    register_back_buttons(window, true);
    unsafe {
        DestroyWindow(window);
        UnregisterClassW(class_name.as_ptr(), instance);
    }
}

struct KeyboardKey {
    device: windows_sys::Win32::Foundation::HANDLE,
    code: u16,
    pressed: bool,
}

/// The device, scan code and state of a keyboard WM_INPUT message.
fn read_keyboard_key(lparam: LPARAM) -> Option<KeyboardKey> {
    let mut input: RAWINPUT = unsafe { zeroed() };
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            (&mut input as *mut RAWINPUT).cast::<c_void>(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || read == 0 || input.header.dwType != RIM_TYPEKEYBOARD {
        return None;
    }
    let keyboard = unsafe { input.data.keyboard };
    let code = if keyboard.MakeCode == 0 || keyboard.MakeCode == KEYBOARD_OVERRUN_MAKE_CODE {
        scan_code_from_virtual_key(keyboard.VKey, keyboard.Flags)?
    } else {
        windows_scan_code(keyboard.MakeCode, keyboard.Flags)
    };
    Some(KeyboardKey {
        device: input.header.hDevice,
        code,
        pressed: u32::from(keyboard.Flags) & RI_KEY_BREAK == 0,
    })
}

/// True when this machine exposes the ROG Ally back-button collection.
pub fn has_ally_back_buttons() -> bool {
    let entry_size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    if unsafe { GetRawInputDeviceList(null_mut(), &mut count, entry_size) } == u32::MAX {
        return false;
    }
    let mut devices: Vec<RAWINPUTDEVICELIST> = vec![unsafe { zeroed() }; count as usize];
    let listed = unsafe { GetRawInputDeviceList(devices.as_mut_ptr(), &mut count, entry_size) };
    if listed == u32::MAX {
        return false;
    }
    devices.truncate(listed as usize);
    devices.iter().any(|device| {
        if device.dwType != RIM_TYPEHID {
            return false;
        }
        let mut info: RID_DEVICE_INFO = unsafe { zeroed() };
        info.cbSize = size_of::<RID_DEVICE_INFO>() as u32;
        let mut size = info.cbSize;
        let read = unsafe {
            GetRawInputDeviceInfoW(
                device.hDevice,
                RIDI_DEVICEINFO,
                (&mut info as *mut RID_DEVICE_INFO).cast::<c_void>(),
                &mut size,
            )
        };
        if read == u32::MAX || read == 0 {
            return false;
        }
        let hid = unsafe { info.Anonymous.hid };
        hid.usUsagePage == ally_back_buttons::USAGE_PAGE
            && hid.usUsage == ally_back_buttons::USAGE
            && device_name(device.hDevice)
                .is_some_and(|name| name.to_ascii_uppercase().contains("VID_0B05"))
    })
}

fn device_name(device: windows_sys::Win32::Foundation::HANDLE) -> Option<String> {
    let mut length = 0u32;
    unsafe { GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, null_mut(), &mut length) };
    if length == 0 {
        return None;
    }
    let mut name = vec![0u16; length as usize];
    let read = unsafe {
        GetRawInputDeviceInfoW(
            device,
            RIDI_DEVICENAME,
            name.as_mut_ptr().cast::<c_void>(),
            &mut length,
        )
    };
    if read == u32::MAX || read == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&name[..read as usize]))
}

/// Calls `on_report` for each HID report of one WM_INPUT message.
fn read_hid_reports(lparam: LPARAM, buffer: &mut Vec<u8>, mut on_report: impl FnMut(&[u8])) {
    let header_size = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0u32;
    let probed = unsafe {
        GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            null_mut(),
            &mut size,
            header_size,
        )
    };
    if probed != 0 || size == 0 {
        return;
    }
    buffer.resize(size as usize, 0);
    let read = unsafe {
        GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            buffer.as_mut_ptr().cast::<c_void>(),
            &mut size,
            header_size,
        )
    };
    let header_len = header_size as usize;
    if read == u32::MAX || (read as usize) < header_len + 8 {
        return;
    }
    let header = unsafe { buffer.as_ptr().cast::<RAWINPUTHEADER>().read_unaligned() };
    if header.dwType != RIM_TYPEHID {
        return;
    }
    let field = |offset: usize| {
        u32::from_le_bytes(buffer[offset..offset + 4].try_into().unwrap_or_default()) as usize
    };
    let report_size = field(header_len);
    let count = field(header_len + 4);
    let data = &buffer[header_len + 8..read as usize];
    if report_size == 0 {
        return;
    }
    for report in data.chunks_exact(report_size).take(count) {
        on_report(report);
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn register_keyboard(window: HWND, remove: bool) -> bool {
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC,
        usUsage: HID_USAGE_GENERIC_KEYBOARD,
        dwFlags: if remove {
            RIDEV_REMOVE
        } else {
            RIDEV_INPUTSINK
        },
        hwndTarget: if remove { null_mut() } else { window },
    };
    unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
}

fn run_raw_input(
    context: &Context,
    control: &RawInputControl,
    ready: mpsc::SyncSender<Result<(), &'static str>>,
) {
    let mut message: MSG = unsafe { zeroed() };
    unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE) };
    if !control.publish_thread(context) {
        let _ = ready.send(Err("raw-input-cancelled"));
        return;
    }

    let class_name = wide("HydraScreenshotRawInput");
    let instance = unsafe { GetModuleHandleW(null()) };
    let class = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        hInstance: instance,
        lpszClassName: class_name.as_ptr(),
        ..unsafe { zeroed() }
    };
    if unsafe { RegisterClassW(&class) } == 0
        && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
    {
        let _ = ready.send(Err("raw-input-failed"));
        return;
    }

    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        unsafe { UnregisterClassW(class_name.as_ptr(), instance) };
        let _ = ready.send(Err("raw-input-failed"));
        return;
    }

    if !register_keyboard(window, false) {
        unsafe {
            DestroyWindow(window);
            UnregisterClassW(class_name.as_ptr(), instance);
        }
        let _ = ready.send(Err("raw-input-failed"));
        return;
    }

    let _ = ready.send(Ok(()));

    let mut keyboard = KeyboardState {
        hotkey: HotkeyMatcher::default(),
        shift: WindowsShiftTracker::new(key_down(VK_LSHIFT), key_down(VK_RSHIFT)),
        print_screen_down: false,
        modifier_releases: ModifierReleases::default(),
    };
    let failed = loop {
        match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
            0 => break false,
            -1 => break true,
            _ => {}
        }
        if message.message == WM_INPUT {
            handle_raw_input(context, &mut keyboard, message.lParam);
        }
        unsafe { DispatchMessageW(&message) };
    };

    register_keyboard(window, true);
    unsafe {
        DestroyWindow(window);
        UnregisterClassW(class_name.as_ptr(), instance);
    }
    if failed {
        context.report_stopped(TriggerSource::Keyboard, Backend::WindowsRawInput);
    }
}

fn key_down(virtual_key: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(virtual_key)) as u16 & 0x8000 != 0 }
}

fn is_shift_virtual_key(virtual_key: u16) -> bool {
    matches!(virtual_key, VK_SHIFT | VK_LSHIFT | VK_RSHIFT)
}

fn is_modifier_virtual_key(virtual_key: u16) -> bool {
    is_shift_virtual_key(virtual_key)
        || matches!(
            virtual_key,
            VK_CONTROL
                | VK_LCONTROL
                | VK_RCONTROL
                | VK_MENU
                | VK_LMENU
                | VK_RMENU
                | VK_LWIN
                | VK_RWIN
        )
}

#[derive(Default)]
struct ModifierReleases {
    ctrl: Option<Instant>,
    alt: Option<Instant>,
    shift: Option<Instant>,
    meta: Option<Instant>,
}

impl ModifierReleases {
    fn on_key(&mut self, virtual_key: u16, pressed: bool, now: Instant) {
        let slot = match virtual_key {
            VK_CONTROL | VK_LCONTROL | VK_RCONTROL => &mut self.ctrl,
            VK_MENU | VK_LMENU | VK_RMENU => &mut self.alt,
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT => &mut self.shift,
            VK_LWIN | VK_RWIN => &mut self.meta,
            _ => return,
        };
        *slot = if pressed { None } else { Some(now) };
    }

    fn within_grace(&self, now: Instant) -> Modifiers {
        let recent = |released: Option<Instant>| {
            released.is_some_and(|at| now.duration_since(at) <= PRINT_SCREEN_MODIFIER_GRACE)
        };
        Modifiers {
            ctrl: recent(self.ctrl),
            alt: recent(self.alt),
            shift: recent(self.shift),
            meta: recent(self.meta),
        }
    }
}

struct KeyboardState {
    hotkey: HotkeyMatcher,
    shift: WindowsShiftTracker,
    print_screen_down: bool,
    modifier_releases: ModifierReleases,
}

impl KeyboardState {
    fn current_modifiers(&self) -> Modifiers {
        Modifiers {
            ctrl: key_down(VK_CONTROL),
            alt: key_down(VK_MENU),
            shift: self.shift.is_held(key_down(VK_SHIFT)),
            meta: key_down(VK_LWIN) || key_down(VK_RWIN),
        }
    }
}

fn scan_code_from_virtual_key(virtual_key: u16, flags: u16) -> Option<u16> {
    let mapped = unsafe { MapVirtualKeyW(u32::from(virtual_key), MAPVK_VK_TO_VSC_EX) };
    windows_virtual_key_scan_code(mapped, flags)
}

fn handle_raw_input(context: &Context, state: &mut KeyboardState, lparam: LPARAM) {
    let mut input: RAWINPUT = unsafe { zeroed() };
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            (&mut input as *mut RAWINPUT).cast::<c_void>(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || read == 0 || input.header.dwType != RIM_TYPEKEYBOARD {
        return;
    }

    let keyboard = unsafe { input.data.keyboard };
    let code = if keyboard.MakeCode == 0 || keyboard.MakeCode == KEYBOARD_OVERRUN_MAKE_CODE {
        match scan_code_from_virtual_key(keyboard.VKey, keyboard.Flags) {
            Some(code) => code,
            None => return,
        }
    } else {
        windows_scan_code(keyboard.MakeCode, keyboard.Flags)
    };
    let pressed = u32::from(keyboard.Flags) & RI_KEY_BREAK == 0;
    let mut release_without_press = false;
    if code == PRINT_SCREEN_SCAN_CODE {
        release_without_press = !pressed && !state.print_screen_down;
        state.print_screen_down = pressed;
    }
    if is_windows_modifier_scan_code(code) {
        state
            .modifier_releases
            .on_key(keyboard.VKey, pressed, Instant::now());
    }

    if state.shift.on_key(code, pressed) {
        return;
    }
    if is_modifier_virtual_key(keyboard.VKey) && !is_windows_modifier_scan_code(code) {
        if is_shift_virtual_key(keyboard.VKey) {
            state.shift.on_system_shift();
        }
        return;
    }

    let Some(binding) = context.binding().hotkey else {
        return;
    };
    if code != binding.key.platform_code() {
        return;
    }
    let mut modifiers = state.current_modifiers();
    if release_without_press && !binding.matches_modifiers(modifiers) {
        modifiers = modifiers.union(state.modifier_releases.within_grace(Instant::now()));
    }
    let fired = state
        .hotkey
        .on_key(code, pressed || release_without_press, &binding, modifiers);
    if release_without_press {
        state.hotkey.on_key(code, false, &binding, modifiers);
    }
    if fired {
        context.emit(TriggerSource::Keyboard, Backend::WindowsRawInput);
    }
}

fn run_xinput(context: &Context) {
    let mut combos: [ComboMatcher; XINPUT_USER_COUNT] = Default::default();
    let mut next_probe: [Option<Instant>; XINPUT_USER_COUNT] = [None; XINPUT_USER_COUNT];

    while !context.is_stopped() {
        let combo = context.binding().gamepad_mask;
        let now = Instant::now();
        for user in 0..XINPUT_USER_COUNT {
            if next_probe[user].is_some_and(|deadline| now < deadline) {
                continue;
            }
            let mut state: XINPUT_STATE = unsafe { zeroed() };
            if unsafe { XInputGetState(user as u32, &mut state) } != 0 {
                next_probe[user] = Some(now + XINPUT_RECONNECT_INTERVAL);
                combos[user] = ComboMatcher::default();
                continue;
            }
            next_probe[user] = None;
            let buttons = gamepad::xinput_mask(
                state.Gamepad.wButtons,
                state.Gamepad.bLeftTrigger,
                state.Gamepad.bRightTrigger,
            );
            if combos[user].update(buttons, combo) {
                context.emit(TriggerSource::Gamepad, Backend::XInput);
            }
        }
        thread::park_timeout(xinput_wait(&next_probe, Instant::now()));
    }
}

fn xinput_wait(next_probe: &[Option<Instant>; XINPUT_USER_COUNT], now: Instant) -> Duration {
    let mut earliest_probe: Option<Instant> = None;
    for deadline in next_probe {
        let Some(deadline) = *deadline else {
            return XINPUT_POLL_INTERVAL;
        };
        earliest_probe = Some(earliest_probe.map_or(deadline, |earliest| earliest.min(deadline)));
    }
    earliest_probe.map_or(XINPUT_POLL_INTERVAL, |deadline| {
        deadline
            .saturating_duration_since(now)
            .max(XINPUT_POLL_INTERVAL)
    })
}
