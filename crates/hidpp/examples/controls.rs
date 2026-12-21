//! Nur lesend: listet die umleitbaren Bedienelemente (Feature 0x1b04) eines Geräts.
use hidpp::*;
fn main() -> std::io::Result<()> {
    let needle = std::env::args().nth(1).unwrap_or_else(|| "G502".into());
    let mut dev = find_device_by_name(&needle)?;
    let name = dev.device_name()?;
    eprintln!("{name} · {} · Index {}", dev.path.display(), dev.index);
    let Some(fi) = dev.feature_index(0x1b04)? else {
        eprintln!("Feature 0x1b04 nicht vorhanden");
        return Ok(());
    };
    let count = dev.call(fi, 0, &[])?[0];
    eprintln!("0x1b04 bei Index {fi}, {count} Bedienelemente");
    for i in 0..count {
        let r = dev.call(fi, 1, &[i])?;
        let cid = u16::from_be_bytes([r[0], r[1]]);
        let tid = u16::from_be_bytes([r[2], r[3]]);
        let (f1, pos, group, gmask, f2) = (r[4], r[5], r[6], r[7], r[8]);
        eprintln!(
            "  #{i:02} CID 0x{cid:04x} TID 0x{tid:04x} flags 0x{f1:02x}{} pos {pos} group {group} gmask 0x{gmask:02x} flags2 0x{f2:02x}",
            if f1 & 0x20 != 0 { " [divertbar]" } else { "" }
        );
    }
    Ok(())
}
