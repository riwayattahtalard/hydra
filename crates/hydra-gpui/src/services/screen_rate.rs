//! Dev-OS fork: the main screen's refresh rate, for the time of a game. The
//! change isn't written in Windows' settings: they come back with `restore`.

#[cfg(windows)]
mod os {
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Graphics::Gdi::{
        ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY,
        ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW,
    };

    fn mode(index: u32) -> Option<DEVMODEW> {
        let mut mode: DEVMODEW = unsafe { zeroed() };
        mode.dmSize = size_of::<DEVMODEW>() as u16;
        (unsafe { EnumDisplaySettingsW(null(), index, &mut mode) } != 0).then_some(mode)
    }

    pub fn current() -> Option<u32> {
        mode(ENUM_CURRENT_SETTINGS).map(|m| m.dmDisplayFrequency)
    }

    pub fn rates() -> Vec<u32> {
        let Some(now) = mode(ENUM_CURRENT_SETTINGS) else {
            return Vec::new();
        };
        let mut rates: Vec<u32> = (0..)
            .map_while(mode)
            .filter(|m| {
                m.dmPelsWidth == now.dmPelsWidth
                    && m.dmPelsHeight == now.dmPelsHeight
                    && m.dmBitsPerPel == now.dmBitsPerPel
            })
            .map(|m| m.dmDisplayFrequency)
            .filter(|rate| *rate >= 30)
            .collect();
        rates.sort_unstable();
        rates.dedup();
        rates
    }

    pub fn set(rate: u32) -> bool {
        let Some(mut mode) = mode(ENUM_CURRENT_SETTINGS) else {
            return false;
        };
        mode.dmDisplayFrequency = rate;
        mode.dmFields = DM_DISPLAYFREQUENCY;
        let result = unsafe { ChangeDisplaySettingsExW(null(), &mode, null_mut(), 0, null()) };
        result == DISP_CHANGE_SUCCESSFUL
    }

    pub fn restore() {
        unsafe { ChangeDisplaySettingsExW(null(), null(), null_mut(), 0, null()) };
    }
}

#[cfg(not(windows))]
mod os {
    pub fn current() -> Option<u32> {
        None
    }
    pub fn rates() -> Vec<u32> {
        Vec::new()
    }
    pub fn set(_: u32) -> bool {
        false
    }
    pub fn restore() {}
}

/// What the screen can do at its definition: 59 Hz is left out beside 60.
pub fn rates() -> Vec<u32> {
    let all = os::rates();
    all.iter()
        .copied()
        .filter(|rate| !all.contains(&(rate + 1)))
        .collect()
}

/// True when the rate was changed (and has to be given back).
pub fn set(rate: u32) -> bool {
    if os::current() == Some(rate)
        || !rates().contains(&rate)
        || hydra_core::test_mode::block("screen refresh rate")
    {
        return false;
    }
    let done = os::set(rate);
    log::info!("[screen-rate] {rate} Hz: {done}");
    done
}

pub fn restore() {
    if !hydra_core::test_mode::block("screen refresh rate") {
        os::restore();
        log::info!("[screen-rate] back to Windows' settings");
    }
}
