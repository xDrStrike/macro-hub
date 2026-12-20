//! Schaltet die G-Tasten in den Software-Modus und gibt 20 s lang alle Reports aus.
use hidpp::*;
use std::{thread, time::Duration};

fn main() -> std::io::Result<()> {
    let path = find_hidpp_node(0xc33e)?;
    let mut dev = Device::open(&path, 0xff)?;
    let gkey = dev.feature_index(0x8010)?.expect("GKEY nicht unterstützt");
    let count = dev.call(gkey, 0, &[])?;
    println!("GKEY-Index {gkey}, getCount -> {:02x?}", &count[..4]);

    let onboard = dev.feature_index(0x8100)?;
    if let Some(ob) = onboard {
        let r = dev.call(ob, 1, &[2]); // Host-Modus (2), Onboard-Profil = 1
        println!("Host-Modus gesetzt: {:?}", r.map(|v| v[..2].to_vec()));
    }
    dev.send(gkey, 2, &[1])?; // Software-Modus an
    println!("Software-Modus an. Drücke jetzt G-Tasten / M-Tasten / MR (20 s)...");

    let mut rd = dev.try_clone()?;
    let gkey_idx = gkey;
    thread::spawn(move || loop {
        match rd.read_report() {
            // Tastatur-Tastendrücke sind andere Reports; hier nur HID++
            Ok(r) if r.len() >= 4 && (r[0] == 0x10 || r[0] == 0x11) && r[2] == gkey_idx => {
                println!("report {:02x?}", &r[..r.len().min(12)]);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    });
    thread::sleep(Duration::from_secs(20));
    dev.send(gkey, 2, &[0])?; // Software-Modus wieder aus
    println!("Software-Modus aus.");
    Ok(())
}
