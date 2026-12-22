//! Schaltet die G-Tasten in den Software-Modus und gibt 20 s lang alle Reports aus.
use hidpp::*;
use std::{thread, time::Duration};

fn main() -> std::io::Result<()> {
    let mut dev = find_device_by_name("G915")?;
    let gkey = dev.feature_index(FEATURE_GKEY)?.expect("GKEY nicht unterstützt");
    let count = dev.call(gkey, 0, &[])?;
    println!("GKEY-Index {gkey}, getCount -> {:02x?}", &count[..4]);

    dev.set_gkey_software_mode(gkey, true)?; // Software-Modus an
    println!("Software-Modus an. Drücke jetzt G-Tasten / M-Tasten / MR (20 s)...");

    let mut rd = dev.try_clone()?;
    let (gkey_idx, dev_idx) = (gkey, dev.index);
    thread::spawn(move || loop {
        match rd.read_report() {
            // Tastatur-Tastendrücke sind andere Reports; hier nur HID++
            Ok(r) if r.len() >= 4 && r[0] == 0x11 && r[1] == dev_idx && r[2] == gkey_idx => {
                println!("report {:02x?}", &r[..r.len().min(12)]);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    });
    thread::sleep(Duration::from_secs(20));
    dev.set_gkey_software_mode(gkey, false)?; // Software-Modus wieder aus
    println!("Software-Modus aus.");
    Ok(())
}
