//! What an analysis runs on.

/// Whether the encoder of songs, by far the largest network, can run on a graphics card of this system.
const HAS_WAY: bool = cfg!(any(windows, target_os = "macos"));

/// The name of the graphics card that an analysis would use now, or why there is none.
pub fn card(models: &crate::model::Models) -> Result<String, scoregen_core::message::Message> {
    if !HAS_WAY {
        return Err("device.no-way".into());
    }
    // ONNX Runtime itself is asked first, since only it knows whether it can use a card.
    models
        .reach_card()
        .ok()
        .and_then(|()| name())
        .ok_or_else(|| "device.no-card".into())
}

/// The driver's name for the adapter that DirectML takes when it is asked for high performance.
///
/// ONNX Runtime looks for it with DXCore, in `DMLProviderFactoryCreator::CreateFromDeviceOptions`. DXGI may put the
/// adapters in another order, so this does the same as ONNX Runtime does.
#[cfg(windows)]
fn name() -> Option<String> {
    use windows::Win32::Graphics::DXCore;
    use windows::Win32::System::LibraryLoader;
    use windows::core::Interface;

    /// DXCORE_ADAPTER_ATTRIBUTE_D3D12_GENERIC_ML, which the crate does not have.
    const LEARNING: windows::core::GUID = windows::core::GUID::from_u128(0xb71b0d41_1088_422f_a27c_0250b7d3a988);
    type Create =
        unsafe extern "system" fn(*const windows::core::GUID, *mut *mut std::ffi::c_void) -> windows::core::HRESULT;

    // SAFETY: The functions are called as their documentation says, and `Create` is the type of that function.
    unsafe {
        // Windows before 2020 lacks this library, and the app would not even start if it were linked.
        let library = LibraryLoader::LoadLibraryExW(
            windows::core::w!("dxcore.dll"),
            None,
            LibraryLoader::LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
        .ok()?;
        let create = LibraryLoader::GetProcAddress(library, windows::core::s!("DXCoreCreateAdapterFactory"))?;
        let create: Create = std::mem::transmute(create);
        let mut factory = std::ptr::null_mut();
        create(&DXCore::IDXCoreAdapterFactory::IID, &mut factory).ok().ok()?;
        let factory = DXCore::IDXCoreAdapterFactory::from_raw(factory);
        let mut adapters: DXCore::IDXCoreAdapterList = factory.CreateAdapterList(&[LEARNING]).ok()?;
        if adapters.GetAdapterCount() == 0 {
            let computing = DXCore::DXCORE_ADAPTER_ATTRIBUTE_D3D12_CORE_COMPUTE;
            adapters = factory.CreateAdapterList(&[computing]).ok()?;
        }
        if adapters.GetAdapterCount() > 1 {
            adapters.Sort(&[DXCore::HighPerformance]).ok()?;
        }
        let property = |adapter: &DXCore::IDXCoreAdapter, property| {
            let mut value = vec![0_u8; adapter.GetPropertySize(property).ok()?];
            adapter
                .GetProperty(property, value.len(), value.as_mut_ptr().cast())
                .ok()?;
            Some(value)
        };
        let adapter = (0..adapters.GetAdapterCount())
            .filter_map(|i| adapters.GetAdapter::<DXCore::IDXCoreAdapter>(i).ok())
            .find(|a| {
                property(a, DXCore::IsHardware).is_some_and(|v| v[0] != 0)
                    && a.IsAttributeSupported(&DXCore::DXCORE_ADAPTER_ATTRIBUTE_D3D12_GRAPHICS)
            })?;
        let name = property(&adapter, DXCore::DriverDescription)?;
        Some(String::from_utf8_lossy(&name).trim_end_matches('\0').to_string())
    }
}

/// The WebGPU plugin takes the default device, and Macs with Apple silicon have no other.
#[cfg(target_os = "macos")]
fn name() -> Option<String> {
    use objc2_metal::MTLDevice;

    Some(objc2_metal::MTLCreateSystemDefaultDevice()?.name().to_string())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn name() -> Option<String> {
    None
}
