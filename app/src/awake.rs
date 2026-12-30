//! Keeps the system from slowing the app down, or falling asleep, while it does what the user waits for.

/// Lasts until it is dropped.
pub struct Awake {
    /// An app whose windows are hidden takes a nap on macOS: its threads run on the slow cores.
    #[cfg(target_os = "macos")]
    activity: objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2::runtime::NSObjectProtocol>>,
}

impl Awake {
    pub fn begin() -> Self {
        #[cfg(windows)]
        full_speed(true);
        Self {
            #[cfg(target_os = "macos")]
            activity: objc2_foundation::NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                objc2_foundation::NSActivityOptions::UserInitiated,
                objc2_foundation::ns_string!("Analysing a song"),
            ),
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: This is what the beginning of the activity returned.
        unsafe { objc2_foundation::NSProcessInfo::processInfo().endActivity(&self.activity) }
    }
}

#[cfg(windows)]
impl Drop for Awake {
    fn drop(&mut self) {
        full_speed(false);
    }
}

/// Windows may put an app whose window is not in focus on the efficient cores alone, unless the app refuses. Without
/// `wanted` Windows decides again.
#[cfg(windows)]
fn full_speed(wanted: bool) {
    use windows::Win32::System::Threading;

    let state = Threading::PROCESS_POWER_THROTTLING_STATE {
        Version: Threading::PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if wanted {
            Threading::PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
        StateMask: 0,
    };
    // SAFETY: The pointer and the size are those of `state`, which outlives the call.
    // Windows 10 before 1709 does not know this, and the analysis is only slower without it.
    let _ = unsafe {
        Threading::SetProcessInformation(
            Threading::GetCurrentProcess(),
            Threading::ProcessPowerThrottling,
            (&raw const state).cast(),
            size_of_val(&state) as u32,
        )
    };
}
