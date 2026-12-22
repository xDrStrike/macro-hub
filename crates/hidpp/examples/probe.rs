use hidpp::*;

fn main() -> std::io::Result<()> {
    let mut dev = find_device_by_name("G915")?;
    let name = dev.device_name()?;
    println!("Node {} Index 0x{:02x}: {name}", dev.path.display(), dev.index);
    let (major, minor) = dev.protocol_version()?;
    println!("Protokoll {major}.{minor}");
    for (name, id) in [
        ("GKEY", FEATURE_GKEY),
        ("MKEYS", 0x8020),
        ("MR", 0x8030),
        ("ONBOARD", 0x8100),
        ("REMAP", 0x1b04),
    ] {
        println!("  {name:8} 0x{id:04x} -> {:?}", dev.feature_index(id)?);
    }
    Ok(())
}
