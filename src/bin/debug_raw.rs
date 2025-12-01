use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Starting Enhanced HID Debugger for AKP05...\n");

    let api = hidapi::HidApi::new()?;
    
    let vid = 0x0300;
    let pid = 0x3004;

    // 1. List all interfaces
    println!("Scanning all interfaces for {:04x}:{:04x}...", vid, pid);
    let mut vendor_path: Option<std::ffi::CString> = None;
    
    for dev_info in api.device_list() {
        if dev_info.vendor_id() == vid && dev_info.product_id() == pid {
            println!("Interface {}: Usage Page 0x{:04x}, Usage 0x{:04x}, Path: {:?}", 
                dev_info.interface_number(), dev_info.usage_page(), dev_info.usage(), dev_info.path());
            
            if dev_info.usage_page() == 0xffa0 {
                vendor_path = Some(dev_info.path().to_owned());
            }
        }
    }

    if vendor_path.is_none() {
        println!("✗ Could not find Vendor Interface (0xffa0). Aborting.");
        return Ok(());
    }

    let path = vendor_path.unwrap();
    println!("\n--- Opening Vendor Interface (Control) ---");
    let device = api.open_path(&path)?;
    
    // Clone device for the heartbeat thread
    // hidapi::HidDevice is not Send/Sync by default in some versions, but usually it is. 
    // If not, we'll have to reopen or manage it differently. 
    // Actually, hidapi devices are not thread-safe for sharing. 
    // We will use a simple loop with timeout instead of threads to avoid complexity, 
    // but we will increase the timeout and frequency.

    device.set_blocking_mode(false)?;

    // Helper to create packet with Report ID 0
    let create_packet = |cmd: &[u8]| -> Vec<u8> {
        let mut p = Vec::with_capacity(518);
        p.push(0x00); // Report ID 0
        p.extend_from_slice(&[0x43, 0x52, 0x54, 0x00, 0x00]); // Prefix
        p.extend_from_slice(cmd);
        p.extend(std::iter::repeat(0).take(512 - cmd.len()));
        p
    };

    // Wake up
    println!("Sending Wake (CRT_DIS)...");
    let wake_cmd = [0x44, 0x49, 0x53, 0x00, 0x00];
    device.write(&create_packet(&wake_cmd)).ok();

    println!("Sending Brightness ON...");
    let bri_on_cmd = [0x4c, 0x49, 0x47, 0x00, 0x00, 100];
    device.write(&create_packet(&bri_on_cmd)).ok();

    println!("\n--- Monitoring Vendor Interface (Press Ctrl+C to stop) ---");
    println!("Please press buttons and turn knobs...");

    let mut buf = [0u8; 1024]; // Larger buffer
    let mut last_heartbeat = std::time::Instant::now();
    let start_time = std::time::Instant::now();

    loop {
        // Heartbeat every 500ms (more frequent)
        if last_heartbeat.elapsed() > Duration::from_millis(500) {
            let stp_cmd = [0x53, 0x54, 0x50, 0x00, 0x00];
            if let Err(e) = device.write(&create_packet(&stp_cmd)) {
                println!("Error sending heartbeat: {}", e);
            }
            last_heartbeat = std::time::Instant::now();
        }

        // Read with 100ms timeout
        match device.read_timeout(&mut buf, 100) {
            Ok(size) if size > 0 => {
                println!("✓ Received {} bytes:", size);
                print!("  ");
                for i in 0..size.min(32) {
                    print!("{:02x} ", buf[i]);
                }
                println!();
                
                // Check for key press signature
                // Node.js says: byte 9 is keyId, byte 10 is state
                if size >= 11 {
                     println!("  => Possible Key: 0x{:02x}, State: 0x{:02x}", buf[9], buf[10]);
                }
            }
            Ok(_) => { /* Timeout, just loop */ }
            Err(e) => {
                println!("Read error: {}", e);
            }
        }
        
        if start_time.elapsed() > Duration::from_secs(60) {
            println!("Timeout (60s).");
            break;
        }
    }

    Ok(())
}

