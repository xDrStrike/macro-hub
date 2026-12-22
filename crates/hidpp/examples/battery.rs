//! Nur lesend: Akkustand der Tastatur.
use hidpp::*;
fn main() -> std::io::Result<()> {
    let mut dev = find_device_by_name("G915")?;
    for (name, id, func) in [
        ("UNIFIED_BATTERY", 0x1004u16, 1u8),
        ("BATTERY_STATUS", 0x1000, 0),
        ("BATTERY_VOLTAGE", FEATURE_BATTERY_VOLTAGE, 0),
    ] {
        if let Some(i) = dev.feature_index(id)? {
            let r = dev.call(i, func, &[])?;
            println!("{name} (0x{id:04x}): {:02x?}", &r[..6]);
        } else {
            println!("{name}: nicht vorhanden");
        }
    }
    Ok(())
}
