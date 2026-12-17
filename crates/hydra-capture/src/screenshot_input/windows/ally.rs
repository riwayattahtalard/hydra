//! Dev-OS fork: the ROG Ally M1/M2 back buttons (Windows Raw Input), ported
//! from the 4.x fork's hydra-native. A child of `windows` so it shares its
//! keyboard state and Raw Input plumbing.

use super::super::ally_back_buttons;
use super::super::binding::{windows_scan_code, Backend, HotkeyMatcher, WindowsShiftTracker};
use super::super::Context;
use super::{
    handle_raw_input, key_down, register_keyboard, scan_code_from_virtual_key, wide,
    KeyboardState, ModifierReleases, RawInputControl, RawInputThread, KEYBOARD_OVERRUN_MAKE_CODE,
    READY_TIMEOUT,
};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Instant;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LSHIFT, VK_RSHIFT};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, RegisterRawInputDevices,
    HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICELIST, RAWINPUTHEADER, RIDEV_INPUTSINK,
    RIDEV_REMOVE, RIDI_DEVICEINFO, RIDI_DEVICENAME, RID_DEVICE_INFO, RID_INPUT, RIM_TYPEHID,
    RIM_TYPEKEYBOARD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer,
    PeekMessageW, RegisterClassW, SetTimer, UnregisterClassW, HWND_MESSAGE, MSG, PM_NOREMOVE,
    RI_KEY_BREAK, WM_INPUT, WM_TIMER, WNDCLASSW,
};

const BACK_BUTTON_TIMER_IDS: [usize; 2] = [1, 2];

/// Listens to the ROG Ally M1/M2 back buttons. Best effort: on a machine
/// without the ASUS collection the registration simply receives nothing.
pub(super) fn start_back_buttons(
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
        previews: crate::screenshot_input::OverlayPreviewKeys::default(),
        hotkey: HotkeyMatcher::default(),
        overlay_hotkey: HotkeyMatcher::default(),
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

/// True when running on an ASUS ROG Ally / ROG Xbox Ally (either BIOS
/// identity or the Ally HID collection).
pub fn is_rog_ally() -> bool {
    static BIOS_ALLY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let bios = *BIOS_ALLY.get_or_init(|| {
        let Ok(key) = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey("HARDWARE\\DESCRIPTION\\System\\BIOS")
        else {
            return false;
        };
        let matches_ally = |name: &str| {
            key.get_value::<String, _>(name).is_ok_and(|value| {
                let lower = value.to_ascii_lowercase();
                lower.contains("rog ally") || lower.contains("rog xbox ally")
            })
        };
        matches_ally("SystemProductName") || matches_ally("SystemFamily")
    });
    bios || has_ally_back_buttons()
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
