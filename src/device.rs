use data_url::DataUrl;
use image::load_from_memory_with_format;
use mirajazz::{device::Device as MirajazzDevice, error::MirajazzError, state::{DeviceStateUpdate, DeviceStateReader}};
use openaction::{OUTBOUND_EVENT_MANAGER, SetImageEvent};
use tokio_util::sync::CancellationToken;
use std::time::Duration;
use std::sync::Arc;

use crate::{
    DEVICES, TOKENS,
    inputs::opendeck_to_device,
    mappings::{CandidateDevice, Kind, get_image_format_for_key},
    akp05::Akp05Device,
};

/// Converts OpenDeck key index to device key index for AKP05
/// AKP05 has a 2x5 grid (10 buttons), so mapping is straightforward:
/// OpenDeck 0-9 maps directly to device key 0-9
/// The device expects 0-indexed keys, which will be converted to 1-indexed in akp05.rs
fn akp05_opendeck_to_device(key: u8) -> u8 {
    // AKP05 has 10 buttons (0-9), so just return the key as-is
    key
}

pub enum Device {
    Mirajazz(MirajazzDevice),
    Akp05(Akp05Device),
}

impl Device {
    pub async fn set_brightness(&self, value: u8) -> Result<(), MirajazzError> {
        match self {
            Device::Mirajazz(d) => d.set_brightness(value).await,
            Device::Akp05(d) => d.set_brightness(value).await.map_err(|_| MirajazzError::BadData),
        }
    }

    pub async fn clear_all_button_images(&self) -> Result<(), MirajazzError> {
        match self {
            Device::Mirajazz(d) => d.clear_all_button_images().await,
            Device::Akp05(d) => d.clear_all_button_images().await.map_err(|_| MirajazzError::BadData),
        }
    }

    pub async fn flush(&self) -> Result<(), MirajazzError> {
        match self {
            Device::Mirajazz(d) => d.flush().await,
            Device::Akp05(d) => d.flush().await.map_err(|_| MirajazzError::BadData),
        }
    }

    pub async fn shutdown(&self) -> Result<(), MirajazzError> {
        match self {
            Device::Mirajazz(d) => d.shutdown().await,
            Device::Akp05(d) => d.shutdown().await.map_err(|_| MirajazzError::BadData),
        }
    }

    pub async fn set_button_image(&self, key: u8, format: mirajazz::types::ImageFormat, image: image::DynamicImage) -> Result<(), MirajazzError> {
        match self {
            Device::Mirajazz(d) => d.set_button_image(key, format, image).await,
            Device::Akp05(d) => {
                log::debug!("AKP05: Processing image for key {}", key);
                
                // Resize to 100x100 and rotate 180 degrees (matching Node.js driver)
                let resized = image.resize_exact(100, 100, image::imageops::FilterType::Lanczos3);
                let rotated = resized.rotate180();
                
                // Convert to JPEG with quality 100
                let mut bytes: Vec<u8> = Vec::new();
                let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 100);
                encoder.encode_image(&rotated)
                    .map_err(|e| MirajazzError::ImageError(e))?;
                
                log::debug!("AKP05: Encoded image to {} bytes JPEG", bytes.len());
                d.set_button_image(key, bytes).await.map_err(|_| MirajazzError::BadData)
            }
        }
    }

    pub async fn clear_button_image(&self, key: u8) -> Result<(), MirajazzError> {
        match self {
            Device::Mirajazz(d) => d.clear_button_image(key).await,
            Device::Akp05(d) => d.clear_button_image(key).await.map_err(|_| MirajazzError::BadData),
        }
    }

    pub fn get_reader(&self) -> DeviceReaderWrapper {
        match self {
            Device::Mirajazz(d) => DeviceReaderWrapper::Mirajazz(d.get_reader(crate::inputs::process_input)),
            Device::Akp05(d) => DeviceReaderWrapper::Akp05(d.subscribe()),
        }
    }
    
    pub fn vid(&self) -> u16 {
        match self {
            Device::Mirajazz(d) => d.vid,
            Device::Akp05(_) => 0x0300, // Hardcoded for now
        }
    }

    pub fn pid(&self) -> u16 {
        match self {
            Device::Mirajazz(d) => d.pid,
            Device::Akp05(_) => 0x3004, // Hardcoded for now
        }
    }
}

pub enum DeviceReaderWrapper {
    Mirajazz(Arc<DeviceStateReader>),
    Akp05(tokio::sync::broadcast::Receiver<Vec<DeviceStateUpdate>>),
}

impl DeviceReaderWrapper {
    pub async fn read(&mut self, _timeout: Option<Duration>) -> Result<Vec<DeviceStateUpdate>, MirajazzError> {
        match self {
            DeviceReaderWrapper::Mirajazz(r) => r.read(_timeout).await,
            DeviceReaderWrapper::Akp05(r) => {
                // Broadcast receiver recv is cancel-safe
                match r.recv().await {
                    Ok(updates) => Ok(updates),
                    Err(_) => {
                        // Channel closed or lagged
                        Err(MirajazzError::BadData)
                    }
                }
            }
        }
    }
}

/// Initializes a device and listens for events
pub async fn device_task(candidate: CandidateDevice, token: CancellationToken) {
    log::info!("Running device task for {:?}", candidate);

    // Wrap in a closure so we can use `?` operator
    let device = async || -> Result<Device, MirajazzError> {
        let device = connect(&candidate).await?;

        device.set_brightness(50).await?;
        device.clear_all_button_images().await?;
        device.flush().await?;

        Ok(device)
    }()
    .await;

    let device: Device = match device {
        Ok(device) => device,
        Err(err) => {
            handle_error(&candidate.id, err).await;

            log::error!(
                "Had error during device init, finishing device task: {:?}",
                candidate
            );

            return;
        }
    };

    log::info!("Registering device {}", candidate.id);
    if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
        outbound
            .register_device(
                candidate.id.clone(),
                candidate.kind.human_name(),
                candidate.kind.rows() as u8,
                candidate.kind.cols() as u8,
                candidate.kind.encoders() as u8,
                0,
            )
            .await
            .unwrap();
    }

    DEVICES.write().await.insert(candidate.id.clone(), device);

    tokio::select! {
        _ = device_events_task(&candidate) => {},
        _ = token.cancelled() => {}
    };

    log::info!("Shutting down device {:?}", candidate);

    if let Some(device) = DEVICES.read().await.get(&candidate.id) {
        device.shutdown().await.ok();
    }

    log::info!("Device task finished for {:?}", candidate);
}

/// Handles errors, returning true if should continue, returning false if an error is fatal
pub async fn handle_error(id: &String, err: MirajazzError) -> bool {
    log::error!("Device {} error: {}", id, err);

    // Some errors are not critical and can be ignored without sending disconnected event
    if matches!(err, MirajazzError::ImageError(_) | MirajazzError::BadData) {
        return true;
    }

    log::info!("Deregistering device {}", id);
    if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
        outbound.deregister_device(id.clone()).await.unwrap();
    }

    log::info!("Cancelling tasks for device {}", id);
    if let Some(token) = TOKENS.read().await.get(id) {
        token.cancel();
    }

    log::info!("Removing device {} from the list", id);
    DEVICES.write().await.remove(id);

    log::info!("Finished clean-up for {}", id);

    false
}

pub async fn connect(candidate: &CandidateDevice) -> Result<Device, MirajazzError> {
    if candidate.kind == Kind::AKP05 {
        log::info!("Connecting to AKP05 using custom driver");
        let dev = Akp05Device::new(candidate.dev.vendor_id, candidate.dev.product_id)
            .map_err(|e| {
                log::error!("Failed to create AKP05 device: {}", e);
                MirajazzError::BadData
            })?;
        return Ok(Device::Akp05(dev));
    }

    let result = MirajazzDevice::connect(
        &candidate.dev,
        candidate.kind.protocol_version(),
        candidate.kind.rows() * candidate.kind.cols(),
        candidate.kind.encoders(),
    )
    .await;

    match result {
        Ok(device) => Ok(Device::Mirajazz(device)),
        Err(e) => {
            log::error!("Error while connecting to device: {e}");

            Err(e)
        }
    }
}

/// Handles events from device to OpenDeck
async fn device_events_task(candidate: &CandidateDevice) -> Result<(), MirajazzError> {
    log::info!("Connecting to {} for incoming events", candidate.id);

    let devices_lock = DEVICES.read().await;
    let mut reader = match devices_lock.get(&candidate.id) {
        Some(device) => device.get_reader(),
        None => return Ok(()),
    };
    drop(devices_lock);

    log::info!("Connected to {} for incoming events", candidate.id);

    log::info!("Reader is ready for {}", candidate.id);

    loop {
        // log::info!("Reading updates..."); 

        let updates = match reader.read(None).await {
            Ok(updates) => updates,
            Err(e) => {
                if !handle_error(&candidate.id, e).await {
                    break;
                }

                continue;
            }
        };

        for update in updates {
            log::info!("New update: {:#?}", update);

            let id = candidate.id.clone();

            if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
                match update {
                    DeviceStateUpdate::ButtonDown(key) => outbound.key_down(id, key).await.unwrap(),
                    DeviceStateUpdate::ButtonUp(key) => outbound.key_up(id, key).await.unwrap(),
                    DeviceStateUpdate::EncoderDown(encoder) => {
                        outbound.encoder_down(id, encoder).await.unwrap();
                    }
                    DeviceStateUpdate::EncoderUp(encoder) => {
                        outbound.encoder_up(id, encoder).await.unwrap();
                    }
                    DeviceStateUpdate::EncoderTwist(encoder, val) => {
                        outbound
                            .encoder_change(id, encoder, val as i16)
                            .await
                            .unwrap();
                    }
                }
            }
        }
    }

    Ok(())
}

/// Handles different combinations of "set image" event, including clearing the specific buttons and whole device
pub async fn handle_set_image(device: &Device, evt: SetImageEvent) -> Result<(), MirajazzError> {
    match (evt.position, evt.image) {
        (Some(position), Some(image)) => {
            log::info!("Setting image for button {}", position);

            // OpenDeck sends image as a data url, so parse it using a library
            let url = DataUrl::process(image.as_str()).unwrap(); // Isn't expected to fail, so unwrap it is
            let (body, _fragment) = url.decode_to_vec().unwrap(); // Same here

            // Allow only image/jpeg mime for now
            if url.mime_type().subtype != "jpeg" {
                log::error!("Incorrect mime type: {}", url.mime_type());

                return Ok(()); // Not a fatal error, enough to just log it
            }

            let image = load_from_memory_with_format(body.as_slice(), image::ImageFormat::Jpeg)?;

            let kind = Kind::from_vid_pid(device.vid(), device.pid()).unwrap(); // Safe to unwrap here, because device is already filtered

            // Use device-specific mapping for AKP05
            let device_key = if kind == Kind::AKP05 {
                akp05_opendeck_to_device(position)
            } else {
                opendeck_to_device(position)
            };

            device
                .set_button_image(
                    device_key,
                    get_image_format_for_key(&kind, position),
                    image,
                )
                .await?;
            device.flush().await?;
        }
        (Some(position), None) => {
            let kind = Kind::from_vid_pid(device.vid(), device.pid()).unwrap();
            
            // Use device-specific mapping for AKP05
            let device_key = if kind == Kind::AKP05 {
                akp05_opendeck_to_device(position)
            } else {
                opendeck_to_device(position)
            };
            
            device
                .clear_button_image(device_key)
                .await?;
            device.flush().await?;
        }
        (None, None) => {
            device.clear_all_button_images().await?;
            device.flush().await?;
        }
        _ => {}
    }

    Ok(())
}
