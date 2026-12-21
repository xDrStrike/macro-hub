//! Nur lesend: listet alle HID++-2.0-Features eines Geräts (IFeatureSet 0x0001).
use hidpp::*;
fn main() -> std::io::Result<()> {
    let needle = std::env::args().nth(1).unwrap_or_else(|| "G502".into());
    let mut dev = find_device_by_name(&needle)?;
    let name = dev.device_name()?;
    eprintln!("{name} · {} · Index {}", dev.path.display(), dev.index);
    let fs = dev.feature_index(0x0001)?.expect("kein FeatureSet");
    let count = dev.call(fs, 0, &[])?[0];
    eprintln!("{count} Features (zzgl. Root)");
    for i in 1..=count {
        let r = dev.call(fs, 1, &[i])?;
        let id = u16::from_be_bytes([r[0], r[1]]);
        eprintln!("  Index {i:02}: 0x{id:04x}  typ 0x{:02x}", r[2]);
    }
    Ok(())
}
