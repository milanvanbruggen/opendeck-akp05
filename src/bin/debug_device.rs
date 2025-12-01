use futures_lite::StreamExt;
use mirajazz::{
    device::{Device, list_devices},
    state::DeviceStateUpdate,
};
use tokio::signal;

// Import necessary items from the main crate
#[path = "../mappings.rs"]
mod mappings;
use mappings::{Kind, QUERIES, AKP05_PID, AJAZZ_VID};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Starting AKP05 Debug Tool...");

    // Filter queries to only look for AKP05
    let queries = QUERIES; 

    println!("Scanning for devices...");
    let devices = list_devices(&queries).await?;

    let mut target_device = None;

    for dev in devices {
        println!("Found device: VID={:04x} PID={:04x}", dev.vendor_id, dev.product_id);
        if dev.vendor_id == AJAZZ_VID && dev.product_id == AKP05_PID {
            println!("-> Match! Found AKP05");
            target_device = Some(dev);
            break;
        }
    }

    let dev_info = match target_device {
        Some(d) => d,
        None => {
            println!("Error: AKP05 not found. Please ensure it is connected.");
            return Ok(());
        }
    };

    let kind = Kind::from_vid_pid(dev_info.vendor_id, dev_info.product_id).unwrap();
    println!("Device Kind: {:?}", kind);

    for version in 1..=3 {
        println!("\n--- Trying Protocol Version {} ---", version);
        
        println!("Connecting to device...");
        let device_result = Device::connect(
            &dev_info,
            version,
            kind.rows() * kind.cols(),
            kind.encoders(),
        ).await;

        let device = match device_result {
            Ok(d) => d,
            Err(e) => {
                println!("Failed to connect with version {}: {}", version, e);
                continue;
            }
        };

        println!("Connected with version {}! Listening for events...", version);
        
        let mut reader = device.get_reader(|input, state| {
            println!("Raw Input: input={}, state={}", input, state);
            Ok(mirajazz::types::DeviceInput::ButtonStateChange(vec![]))
        });

        // Read for a bit or until error
        let start = std::time::Instant::now();
        loop {
            tokio::select! {
                _ = signal::ctrl_c() => {
                    println!("Exiting...");
                    return Ok(());
                }
                res = reader.read(None) => {
                    match res {
                        Ok(updates) => {
                            for update in updates {
                                println!("Event (v{}): {:?}", version, update);
                            }
                        }
                        Err(e) => {
                            println!("Error reading from device (v{}): {}", version, e);
                            break; // Try next version
                        }
                    }
                }
            }
            // If we successfully read for 5 seconds without error, maybe this is the one?
            // But we want to capture user input, so we shouldn't auto-break unless error.
            // But if it works, we are stuck in this loop. 
            // So let's just loop until error or user interrupt.
        }
        
        println!("Retrying with next version...");
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }

    Ok(())
}
