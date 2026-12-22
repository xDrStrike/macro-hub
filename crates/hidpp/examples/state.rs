use hidpp::*;
fn main() -> std::io::Result<()> {
    let mut dev = find_device_by_name("G915")?;
    if let Some(ob) = dev.feature_index(0x8100)? {
        println!(
            "onboard mode (1=onboard, 2=host): {:?}",
            dev.call(ob, 2, &[]).map(|r| r[0])
        );
    }
    Ok(())
}
