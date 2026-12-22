//! Konfiguration: Datenmodell, altes Format, Prüfung und Datei.
mod legacy;
mod model;
mod store;
mod validate;

pub use legacy::parse;
pub use model::{gkey_bit, unique_name, Backend, Config, DeviceCfg, Macro, Mode, Step};
pub use store::{config_path, load, load_from, save, save_to, EXAMPLE};
pub use validate::validate_config;

#[cfg(test)]
mod golden;
#[cfg(test)]
mod tests;
