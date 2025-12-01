use hidapi::HidApi;
use image::{DynamicImage, ImageBuffer, Rgb};

fn main() {
    println!("AKP05 Image Test Tool - RAW USB VERSION");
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
        // NO 0x00 prefix! Just CMD_PREFIX + data
        p.extend_from_slice(&[0x43, 0x52, 0x54, 0x00, 0x00]);
        p.extend_from_slice(cmd);
        p.resize(517, 0); // 5 + 512 = 517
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

    // Create a simple test image: solid red square
    println!("Creating test image (100x100 red square)...");
    let mut img = ImageBuffer::new(100, 100);
    for pixel in img.pixels_mut() {
        *pixel = Rgb([255u8, 0u8, 0u8]); // Red
    }
    let img = DynamicImage::ImageRgb8(img);
    
    // Rotate 180 degrees as per Node.js driver
    let img = img.rotate180();

    // Encode to JPEG
    let mut jpeg_bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_bytes, 100);
    encoder.encode_image(&img).expect("Failed to encode image");
    
    println!("Image encoded: {} bytes", jpeg_bytes.len());

    // Send to key 0 (device key 0x01)
    let key_id = 0x01; // First button
    let size = jpeg_bytes.len() as u32;
    let size_bytes = size.to_be_bytes();

    println!("Sending CRT_BAT command (size={}, key={})...", size, key_id);
    let mut cmd = vec![0x42, 0x41, 0x54];
    cmd.extend_from_slice(&size_bytes);
    cmd.push(key_id);
    device.write(&create_packet(&cmd)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Send image data - NO REPORT ID, NO PREFIX, just raw 512-byte chunks
    println!("Sending image data in raw 512-byte chunks (no prefix, no report ID)...");
    for (i, chunk) in jpeg_bytes.chunks(512).enumerate() {
        let mut p = chunk.to_vec();
        p.resize(512, 0); // Pad to exactly 512 bytes
        
        match device.write(&p) {
            Ok(written) => println!("  Chunk {}: {} bytes written", i, written),
            Err(e) => println!("  Chunk {}: ERROR: {}", i, e),
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    // Refresh
    println!("Sending refresh command...");
    device.write(&create_packet(&[0x53, 0x54, 0x50, 0x00, 0x00])).unwrap();

    println!("\nTest complete! Check if button 0 (top-left) shows a red square.");
    println!("Press Ctrl+C to exit.");
    
    std::thread::sleep(std::time::Duration::from_secs(10));
}
