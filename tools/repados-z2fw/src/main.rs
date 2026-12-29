use orchard_formats::z2fw::{self, Profile};
use std::{env, fs, error::Error};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();

    if args.len() != 3 {
        return Err(
            "Usage: repados-z2fw INPUT.mtprops OUTPUT.z2fw".into()
        );
    }

    println!("RePadOS Z2 Firmware Converter v0.1.0");
    println!("Device: iPad Air 2 J81");
    println!("Profile: C1F15,2");

    let original = fs::read(&args[1])?;

    println!("Input bytes: {}", original.len());

    let profile = Profile::from_mtprops(
        &original,
        "C1F15,2",
    )?;

    println!("Touch profile loaded successfully");

    let firmware = z2fw::from_z2_packet(
        &profile,
        0x10009000,
        1024,
    )?;

    if firmware.len() != 59376 {
        return Err(format!(
            "Unexpected firmware size: {}",
            firmware.len()
        ).into());
    }

    if !firmware.starts_with(b"Z2FW") {
        return Err("Invalid Z2FW magic".into());
    }

    fs::write(&args[2], &firmware)?;

    println!("Calibration address: 0x10009000");
    println!("Calibration size: 1024");
    println!("Output bytes: {}", firmware.len());
    println!("Firmware generated successfully");

    Ok(())
}
