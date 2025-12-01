use hidapi::HidApi;
use image::{DynamicImage, ImageBuffer, Rgb};
use std::thread;
use std::time::Duration;

fn main() {
    println!("AKP05 Button 0 Test - Red Square");
    println!("Looking for AKP05 device...");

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

    let path = vendor_path.expect("AKP05 not found. Please connect the device.");
    let device = api.open_path(&path).expect("Failed to open device");
    
    if let Err(e) = device.set_blocking_mode(false) {
        eprintln!("Warning: Failed to set non-blocking: {}", e);
    }
    
    println!("Device opened successfully");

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
    println!("Sending wake command...");
    device.write(&create_packet(&[0x44, 0x49, 0x53, 0x00, 0x00])).ok();
    thread::sleep(Duration::from_millis(100));

    // Set brightness to 100%
    println!("Setting brightness to 100%...");
    device.write(&create_packet(&[0x4c, 0x49, 0x47, 0x00, 0x00, 100])).ok();
    thread::sleep(Duration::from_millis(100));

    // Create a simple test image: solid red square (100x100)
    println!("Creating test image (100x100 red square)...");
    let mut img = ImageBuffer::new(100, 100);
    for pixel in img.pixels_mut() {
        *pixel = Rgb([255u8, 0u8, 0u8]); // Red
    }
    let img = DynamicImage::ImageRgb8(img);
    
    // Rotate 180 degrees (matching device.rs implementation)
    let rotated = img.rotate180();

    // Encode to JPEG with quality 100 (matching device.rs)
    let mut jpeg_bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_bytes, 100);
    encoder.encode_image(&rotated).expect("Failed to encode image");
    
    println!("Image encoded: {} bytes", jpeg_bytes.len());

    // Send to button 0 (OpenDeck index 0 -> device key 0 -> device key ID 0x01)
    let opendeck_key = 0u8; // Button 0 (top-left)
    let device_key = opendeck_key; // AKP05 mapping: direct 0-9
    let dev_key_id = device_key + 1; // Convert to device key ID (0x01-0x0a)
    
    println!("Sending image to button 0 (OpenDeck key={}, device key={}, device key ID=0x{:02x})", 
             opendeck_key, device_key, dev_key_id);

    // CRT_BAT: [0x42, 0x41, 0x54, size(4), keyId]
    let size = jpeg_bytes.len() as u32;
    let size_bytes = size.to_be_bytes();
    
    let mut cmd = vec![0x42, 0x41, 0x54];
    cmd.extend_from_slice(&size_bytes);
    cmd.push(dev_key_id);
    
    println!("Sending CRT_BAT command (size={}, key_id=0x{:02x})...", size, dev_key_id);
    device.write(&create_packet(&cmd)).ok();
    thread::sleep(Duration::from_millis(50));

    // Send image data in chunks WITHOUT prefix (exactly as in akp05.rs)
    // Node.js implementation sends raw data without report ID or CMD_PREFIX
    println!("Sending image data in 512-byte chunks (NO report ID, NO prefix - just raw data)...");
    for (i, chunk) in jpeg_bytes.chunks(512).enumerate() {
        let mut p = chunk.to_vec();
        // Pad to exactly 512 bytes (NO report ID, NO prefix - just raw data)
        p.resize(512, 0);
        
        match device.write(&p) {
            Ok(written) => println!("  Chunk {}: {} bytes written (expected 512)", i, written),
            Err(e) => println!("  Chunk {}: ERROR: {}", i, e),
        }
        thread::sleep(Duration::from_millis(10));
    }

    // Refresh (STP command)
    println!("Sending refresh command (STP)...");
    device.write(&create_packet(&[0x53, 0x54, 0x50, 0x00, 0x00])).ok();
    thread::sleep(Duration::from_millis(100));

    println!("\n✅ Test complete!");
    println!("Check if button 0 (top-left) shows a red square.");
    println!("If you see a red square, the fix is working correctly!");
    println!("\nPress Enter to exit...");
    
    let mut input = String::new();
    std::io::stdin().read_line(&mut input).ok();
}

