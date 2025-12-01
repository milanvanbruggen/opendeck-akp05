use hidapi::HidApi;

fn main() {
    println!("AKP05 RAW RGB Test Tool");
    println!("Looking for device...");

    let api = HidApi::new().expect("Failed to init HidApi");
    
    // Find Vendor Interface (0xffa0)
    let mut vendor_path = None;
    for dev in api.device_list() {
        if dev.vendor_id() == 0x0300 && dev.product_id() == 0x3004 && dev.usage_page() == 0xffa0 {
            println!("Found AKP05: {:?}", dev.path());
            vendor_path = Some(dev.path().to_owned());
            break;
        }
    }

    let path = vendor_path.expect("AKP05 not found");
    let device = api.open_path(&path).expect("Failed to open device");
    
    println!("Device opened successfully");

    // Helper to create packet - NO REPORT ID!
    let create_packet = |cmd: &[u8]| -> Vec<u8> {
        let mut p = Vec::with_capacity(517);
        p.extend_from_slice(&[0x43, 0x52, 0x54, 0x00, 0x00]);
        p.extend_from_slice(cmd);
        p.resize(517, 0);
        p
    };

    // Wake
    println!("Sending wake command...");
    device.write(&create_packet(&[0x44, 0x49, 0x53, 0x00, 0x00])).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));

    // Set brightness to 100%
    println!("Setting brightness to 100%...");
    device.write(&create_packet(&[0x4c, 0x49, 0x47, 0x00, 0x00, 100])).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));

    // Create RAW RGB data: 100x100 red pixels
    // RGB format: R, G, B bytes for each pixel
    println!("Creating RAW RGB data (100x100 red square)...");
    let mut rgb_data = Vec::with_capacity(100 * 100 * 3);
    for _ in 0..(100 * 100) {
        rgb_data.push(255); // R
        rgb_data.push(0);   // G
        rgb_data.push(0);   // B
    }
    
    println!("RGB data created: {} bytes", rgb_data.len());

    // Try sending with CRT_BAT
    let key_id = 0x01;
    let size = rgb_data.len() as u32;
    let size_bytes = size.to_be_bytes();

    println!("Sending CRT_BAT command (size={}, key={})...", size, key_id);
    let mut cmd = vec![0x42, 0x41, 0x54];
    cmd.extend_from_slice(&size_bytes);
    cmd.push(key_id);
    device.write(&create_packet(&cmd)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Send RGB data in 512-byte chunks
    println!("Sending RGB data in 512-byte chunks...");
    for (i, chunk) in rgb_data.chunks(512).enumerate() {
        let mut p = chunk.to_vec();
        p.resize(512, 0);
        
        match device.write(&p) {
            Ok(written) => {
                if i % 10 == 0 {
                    println!("  Chunk {}: {} bytes written", i, written);
                }
            }
            Err(e) => println!("  Chunk {}: ERROR: {}", i, e),
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    // Refresh
    println!("Sending refresh command...");
    device.write(&create_packet(&[0x53, 0x54, 0x50, 0x00, 0x00])).unwrap();

    println!("\nTest complete! Check if button 0 (top-left) shows a red square.");
    println!("Press Ctrl+C to exit.");
    
    std::thread::sleep(std::time::Duration::from_secs(10));
}
