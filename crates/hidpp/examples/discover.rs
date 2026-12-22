//! Nur lesend: zeigt alle HID++-Nodes und die Geräte, die dort antworten.
use hidpp::*;
fn main() -> std::io::Result<()> {
    for node in hidpp_nodes()? {
        let idxs: Vec<u8> = if node.pid == 0xc33e {
            vec![0xff]
        } else {
            (1..=6).collect()
        };
        for idx in idxs {
            let Ok(mut dev) = Device::open(&node.path, idx) else {
                continue;
            };
            match dev.device_name() {
                Ok(n) => println!("{} (pid {:04x}) index {idx}: {n}", node.path.display(), node.pid),
                Err(e) => println!("{} (pid {:04x}) index {idx}: -- ({e})", node.path.display(), node.pid),
            }
        }
    }
    Ok(())
}
