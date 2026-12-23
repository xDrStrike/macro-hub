//! Konfiguration: Datenmodell, Änderungen, altes Format, Prüfung und Datei.
mod legacy;
mod model;
mod ops;
mod store;
mod validate;

pub use legacy::parse;
use model::{gkey_bit, unique_name};
pub use model::{Action, Backend, Config, DeviceCfg, Macro, Mode, Step, DEFAULT_HOLD_MS};
pub use ops::{is_valid_alias, parse_button_list, RenameError};
pub use store::{config_path, load, save};
use validate::validate_config;

#[cfg(test)]
mod golden;
#[cfg(test)]
mod tests;
