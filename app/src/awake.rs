//! Keeps the system from slowing the app down, or falling asleep, while it does what the user waits for.

/// Lasts until it is dropped.
pub struct Awake {
    /// An app whose windows are hidden takes a nap on macOS: its threads run on the slow cores.
    #[cfg(target_os = "macos")]
    activity: objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2::runtime::NSObjectProtocol>>,
}

impl Awake {
    pub fn begin() -> Self {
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
