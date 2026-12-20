use hidpp::*;

fn main() -> std::io::Result<()> {
    let path = find_hidpp_node(0xc33e)?;
    println!("HID++-Node: {}", path.display());
    for idx in [0xff, 0x01] {
        let mut dev = Device::open(&path, idx)?;
        match dev.call(0x00, 1, &[]) {
            Ok(r) => println!("Device-Index 0x{idx:02x}: Protokoll {}.{}", r[0], r[1]),
            Err(e) => { println!("Device-Index 0x{idx:02x}: {e}"); continue; }
        }
        for (name, id) in [("GKEY", 0x8010u16), ("MKEYS", 0x8020), ("MR", 0x8030), ("FEATURE_SET", 0x0001), ("DEVICE_NAME", 0x0005), ("ONBOARD", 0x8100), ("REMAP", 0x1b04)] {
            println!("  {name:12} 0x{id:04x} -> {:?}", dev.feature_index(id)?);
        }
        break;
    }
    Ok(())
}
