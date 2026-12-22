//! Geräte-Backends (HID++ und evdev).
use crate::shared::Shared;
use crate::triggers::Triggers;
use macro_hub_core::config::DeviceCfg;
use std::{io, sync::Arc};

pub mod evdev;
pub mod hidpp;

pub type Session = fn(&str, &DeviceCfg, &Arc<Shared>, &mut Triggers) -> io::Result<()>;
