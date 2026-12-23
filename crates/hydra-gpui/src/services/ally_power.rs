//! Dev-OS fork: the power limit of a ROG Ally, asked of the ASUS driver
//! (`ATKACPI`) as Armoury Crate does. Nothing here runs on another machine.

/// What can be chosen, in watts.
pub const WATTS: [u32; 8] = [7, 9, 13, 17, 20, 25, 30, 35];

pub fn available() -> bool {
    crate::screenshots::ally_xbox::is_rog_ally() || std::env::var_os("HYDRA_DEV_ALLY").is_some()
}

/// The mode whose fans suit `watts`: silent, performance or turbo.
#[cfg_attr(not(windows), allow(dead_code))]
fn fan_mode(watts: u32) -> u32 {
    match watts {
        0..=13 => 2,
        14..=20 => 0,
        _ => 1,
    }
}

/// Sets the limit; the mode that was on, to give back with `restore`.
pub fn set(watts: u32) -> Option<u32> {
    if !crate::screenshots::ally_xbox::is_rog_ally()
        || hydra_core::test_mode::block("Ally power limit")
    {
        return None;
    }
    #[cfg(windows)]
    {
        let watts = watts.clamp(WATTS[0], WATTS[WATTS.len() - 1]);
        let driver = driver::Driver::open()?;
        // an unknown mode goes back to "performance", the machine's own
        let before = driver.mode().unwrap_or(0);
        driver.set_mode(fan_mode(watts));
        driver.limit(watts).then(|| {
            log::info!("[ally-power] {watts} W (the mode was {before})");
            before
        })
    }
    #[cfg(not(windows))]
    {
        let _ = watts;
        None
    }
}

/// Back to `mode`: the firmware puts its own limits back with it.
pub fn restore(mode: u32) {
    if !crate::screenshots::ally_xbox::is_rog_ally()
        || hydra_core::test_mode::block("Ally power limit")
    {
        return;
    }
    #[cfg(windows)]
    if let Some(driver) = driver::Driver::open() {
        driver.set_mode(mode);
        log::info!("[ally-power] back to mode {mode}");
    }
    #[cfg(not(windows))]
    let _ = mode;
}

#[cfg(windows)]
mod driver {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const CALL: u32 = 0x0022_240C;
    /// The firmware's methods: read a setting, write one.
    const DSTS: u32 = 0x5354_5344;
    const DEVS: u32 = 0x5356_4544;
    const MODE: u32 = 0x0012_0075;
    /// The sustained, slow and fast limits.
    const SUSTAINED: u32 = 0x0012_00A3;
    const SLOW: u32 = 0x0012_00A0;
    const FAST: u32 = 0x0012_00C1;
    /// A setting the machine has answers with this bit.
    const PRESENT: u32 = 0x0001_0000;

    pub struct Driver(HANDLE);

    impl Driver {
        pub fn open() -> Option<Self> {
            let name: Vec<u16> = "\\\\.\\ATKACPI\0".encode_utf16().collect();
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                log::warn!("[ally-power] the ASUS driver can't be opened");
                return None;
            }
            Some(Driver(handle))
        }

        fn call(&self, method: u32, setting: u32, value: u32) -> Option<u32> {
            let mut input = [0u8; 16];
            for (i, word) in [method, 8, setting, value].into_iter().enumerate() {
                input[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
            }
            let mut output = [0u8; 16];
            let mut read = 0;
            let done = unsafe {
                DeviceIoControl(
                    self.0,
                    CALL,
                    input.as_ptr().cast(),
                    input.len() as u32,
                    output.as_mut_ptr().cast(),
                    output.len() as u32,
                    &mut read,
                    null_mut(),
                )
            };
            (done != 0).then(|| u32::from_le_bytes([output[0], output[1], output[2], output[3]]))
        }

        pub fn mode(&self) -> Option<u32> {
            let answer = self.call(DSTS, MODE, 0)?;
            let mode = answer & 0xFF;
            (answer & PRESENT != 0 && mode <= 4).then_some(mode)
        }

        pub fn set_mode(&self, mode: u32) {
            self.call(DEVS, MODE, mode);
        }

        /// The three limits at once, so none holds the others back.
        pub fn limit(&self, watts: u32) -> bool {
            let set = |setting| self.call(DEVS, setting, watts) == Some(1);
            let sustained = set(SUSTAINED);
            let (slow, fast) = (set(SLOW), set(FAST));
            log::info!("[ally-power] sustained {sustained}, slow {slow}, fast {fast}");
            sustained
        }
    }

    impl Drop for Driver {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
}
