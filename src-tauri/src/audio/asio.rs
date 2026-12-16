// ASIO-specific configuration for Windows
// This module is only compiled when the "asio" feature is enabled

#[cfg(feature = "asio")]
use crate::audio::types::AudioConfig;

#[cfg(feature = "asio")]
pub fn configure_asio_device(
    config: &mut AudioConfig,
    device_name: &str,
) -> Result<(), crate::utils::error::AudioError> {
    // ASIO configuration would go here
    // For now, just validate the device exists
    use cpal::traits::HostTrait;
    let host = cpal::default_host();

    let device = host
        .output_devices()
        .map_err(|e| crate::utils::error::AudioError::DeviceNotFound(e.to_string()))?
        .find(|d| d.name().map(|n| n == device_name).unwrap_or(false))
        .ok_or_else(|| crate::utils::error::AudioError::DeviceNotFound(device_name.into()))?;

    // Check if device supports ASIO
    let name = device.name().unwrap_or_default();
    if !name.to_lowercase().contains("asio") {
        tracing::warn!("Device '{}' may not be an ASIO device", name);
    }

    config.device_name = Some(device_name.into());
    config.use_asio = true;
    Ok(())
}

#[cfg(not(feature = "asio"))]
pub fn configure_asio_device(
    _config: &mut AudioConfig,
    _device_name: &str,
) -> Result<(), crate::utils::error::AudioError> {
    Err(crate::utils::error::AudioError::UnsupportedFormat(
        "ASIO support not compiled in. Enable 'asio' feature.".into(),
    ))
}
