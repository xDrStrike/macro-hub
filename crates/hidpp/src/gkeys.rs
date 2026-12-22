//! G-Tasten (Feature 0x8010) im Software-Modus.
use crate::Device;
use std::io;

pub const FEATURE_GKEY: u16 = 0x8010;

impl Device {
    /// Anzahl der G-Tasten.
    pub fn gkey_count(&mut self, index: u8) -> io::Result<u8> {
        Ok(self.call(index, 0, &[])?.first().copied().unwrap_or(0))
    }

    /// Software-Modus an/aus. Bewusst `send`: `call` würde auf geklontem fd Reports wegfressen.
    pub fn set_gkey_software_mode(&mut self, index: u8, on: bool) -> io::Result<()> {
        self.send(index, 2, &[u8::from(on)])
    }
}

/// Tastenmaske aus einem G-Tasten-Report (Bit 0 = G1), `None` für alle anderen Reports.
/// Events tragen Funktion und Software-ID 0; Antworten auf Abfragen (auch anderer Programme) nicht.
pub fn decode_gkey_report(report: &[u8], device_index: u8, feature_index: u8) -> Option<u32> {
    let r = report;
    if r.len() < 8 || r[0] != 0x11 || r[1] != device_index || r[2] != feature_index || r[3] != 0 {
        return None;
    }
    Some(u32::from_le_bytes([r[4], r[5], r[6], r[7]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: [u8; 8] = [0x11, 0xff, 0x0a, 0x00, 0x05, 0x00, 0x00, 0x80];

    #[test]
    fn decodes_little_endian_mask() {
        assert_eq!(decode_gkey_report(&REPORT, 0xff, 0x0a), Some(0x8000_0005));
        assert_eq!(
            decode_gkey_report(&[0x11, 0xff, 0x0a, 0, 0, 0, 0, 0], 0xff, 0x0a),
            Some(0)
        );
    }

    #[test]
    fn rejects_other_reports() {
        assert_eq!(decode_gkey_report(&REPORT[..7], 0xff, 0x0a), None);
        assert_eq!(decode_gkey_report(&REPORT, 0x01, 0x0a), None);
        assert_eq!(decode_gkey_report(&REPORT, 0xff, 0x0b), None);
        for (i, v) in [(0, 0x10), (3, 0x10), (3, 0x07)] {
            let mut r = REPORT;
            r[i] = v;
            assert_eq!(decode_gkey_report(&r, 0xff, 0x0a), None);
        }
    }

    /// Die Status-Seite fragt getCount ab; die Antwort darf nicht als G1+G3 gelten.
    #[test]
    fn get_count_reply_is_not_a_key_press() {
        let reply = [0x11, 0xff, 0x0a, 0x07, 0x05, 0x00, 0x00, 0x00];
        assert_eq!(decode_gkey_report(&reply, 0xff, 0x0a), None);
    }
}
