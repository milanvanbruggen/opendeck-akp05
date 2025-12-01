use hidapi::HidApi;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use mirajazz::state::DeviceStateUpdate;

#[derive(Debug)]
pub enum Akp05Command {
    SetBrightness(u8),
    SetImage(u8, Vec<u8>), // key, jpeg_bytes
    ClearImage(u8),
    ClearAll,
    Shutdown,
}

pub struct Akp05Device {
    command_tx: mpsc::Sender<Akp05Command>,
    update_tx: broadcast::Sender<Vec<DeviceStateUpdate>>,
}

impl Akp05Device {
    pub fn new(vid: u16, pid: u16) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let (command_tx, command_rx) = mpsc::channel();
        let (update_tx, _) = broadcast::channel(16);
        let update_tx_clone = update_tx.clone();

        thread::spawn(move || {
            let api = match HidApi::new() {
                Ok(api) => api,
                Err(e) => {
                    log::error!("Failed to init HidApi: {}", e);
                    return;
                }
            };

            // Find Vendor Interface (0xffa0)
            let mut vendor_path = None;
            for dev in api.device_list() {
                if dev.vendor_id() == vid && dev.product_id() == pid && dev.usage_page() == 0xffa0 {
                    vendor_path = Some(dev.path().to_owned());
                    break;
                }
            }

            if vendor_path.is_none() {
                log::error!("AKP05 Vendor Interface not found");
                return;
            }

            let device = match api.open_path(&vendor_path.unwrap()) {
                Ok(d) => d,
                Err(e) => {
                    log::error!("Failed to open AKP05: {}", e);
                    return;
                }
            };

            if let Err(e) = device.set_blocking_mode(false) {
                log::error!("Failed to set non-blocking: {}", e);
            }

            // Helper to create packet - NO REPORT ID (matching test tools and Node.js implementation)
            let create_packet = |cmd: &[u8]| -> Vec<u8> {
                let mut p = Vec::with_capacity(517);
                // NO 0x00 prefix! Just CMD_PREFIX + data (matching test_rgb.rs and test_image.rs)
                p.extend_from_slice(&[0x43, 0x52, 0x54, 0x00, 0x00]);
                p.extend_from_slice(cmd);
                p.resize(517, 0); // 5 + 512 = 517
                p
            };

            // Wake
            device.write(&create_packet(&[0x44, 0x49, 0x53, 0x00, 0x00])).ok();
            // Brightness 100%
            device.write(&create_packet(&[0x4c, 0x49, 0x47, 0x00, 0x00, 100])).ok();

            let mut buf = [0u8; 1024];
            let mut last_heartbeat = Instant::now();

            loop {
                // 1. Check commands
                while let Ok(cmd) = command_rx.try_recv() {
                    match cmd {
                        Akp05Command::Shutdown => return,
                        Akp05Command::SetBrightness(val) => {
                            device.write(&create_packet(&[0x4c, 0x49, 0x47, 0x00, 0x00, val])).ok();
                        }
                        Akp05Command::SetImage(key, data) => {
                            log::info!("AKP05: Setting image for key {} ({} bytes)", key, data.len());
                            
                            // CRT_BAT: [0x42, 0x41, 0x54, size(4), keyId]
                            let size = data.len() as u32;
                            let size_bytes = size.to_be_bytes();
                            
                            // Map 0-indexed key to device key ID
                            // 0-4 -> 0x01-0x05
                            // 5-9 -> 0x06-0x0a
                            let dev_key = key + 1;

                            let mut cmd = vec![0x42, 0x41, 0x54];
                            cmd.extend_from_slice(&size_bytes);
                            cmd.push(dev_key);
                            
                            log::debug!("AKP05: Sending CRT_BAT command for key {}", dev_key);
                            device.write(&create_packet(&cmd)).ok();

                            // Send image data in chunks WITHOUT prefix (sendBytes uses prefix = [])
                            // Node.js implementation sends raw data without report ID or CMD_PREFIX
                            log::debug!("AKP05: Sending {} bytes in {}-byte chunks", data.len(), 512);
                            for (i, chunk) in data.chunks(512).enumerate() {
                                let mut p = chunk.to_vec();
                                // Pad to exactly 512 bytes (NO report ID, NO prefix - just raw data)
                                p.resize(512, 0);
                                if let Err(e) = device.write(&p) {
                                    log::error!("AKP05: Failed to write chunk {}: {}", i, e);
                                }
                            }
                            
                            // Refresh
                            log::debug!("AKP05: Sending refresh");
                            device.write(&create_packet(&[0x53, 0x54, 0x50, 0x00, 0x00])).ok();
                            log::info!("AKP05: Image set complete for key {}", key);
                        }
                        Akp05Command::ClearImage(key) => {
                            let dev_key = key + 1;
                            // CRT_CLE: [0x43, 0x4c, 0x45, 0x00, 0x00, 0x00, target]
                            device.write(&create_packet(&[0x43, 0x4c, 0x45, 0x00, 0x00, 0x00, dev_key])).ok();
                        }
                        Akp05Command::ClearAll => {
                             device.write(&create_packet(&[0x43, 0x4c, 0x45, 0x00, 0x00, 0x00, 0xff])).ok();
                        }
                    }
                }

                // 2. Heartbeat
                if last_heartbeat.elapsed() > Duration::from_millis(500) {
                    device.write(&create_packet(&[0x53, 0x54, 0x50, 0x00, 0x00])).ok();
                    last_heartbeat = Instant::now();
                }

                // 3. Read
                match device.read_timeout(&mut buf, 20) {
                    Ok(size) if size >= 11 => {
                        let key_id = buf[9];
                        let state = buf[10];
                        
                        let mapped_key = match key_id {
                            0x01..=0x0a => Some(key_id - 1),
                            _ => None
                        };

                        if let Some(k) = mapped_key {
                            let update = if state == 1 {
                                DeviceStateUpdate::ButtonDown(k)
                            } else {
                                DeviceStateUpdate::ButtonUp(k)
                            };
                            update_tx_clone.send(vec![update]).ok();
                        }
                    }
                    _ => {}
                }
            }
        });

        Ok(Self {
            command_tx,
            update_tx,
        })
    }

    pub async fn set_brightness(&self, value: u8) -> Result<(), ()> {
        self.command_tx.send(Akp05Command::SetBrightness(value)).map_err(|_| ())
    }

    pub async fn set_button_image(&self, key: u8, image: Vec<u8>) -> Result<(), ()> {
        self.command_tx.send(Akp05Command::SetImage(key, image)).map_err(|_| ())
    }

    pub async fn clear_button_image(&self, key: u8) -> Result<(), ()> {
        self.command_tx.send(Akp05Command::ClearImage(key)).map_err(|_| ())
    }

    pub async fn clear_all_button_images(&self) -> Result<(), ()> {
        self.command_tx.send(Akp05Command::ClearAll).map_err(|_| ())
    }

    pub async fn flush(&self) -> Result<(), ()> {
        // No-op for now, as commands are sent immediately
        Ok(())
    }

    pub async fn shutdown(&self) -> Result<(), ()> {
        self.command_tx.send(Akp05Command::Shutdown).map_err(|_| ())
    }
    
    pub fn subscribe(&self) -> broadcast::Receiver<Vec<DeviceStateUpdate>> {
        self.update_tx.subscribe()
    }
}
