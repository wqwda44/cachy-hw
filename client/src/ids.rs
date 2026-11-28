//! Minimal parser for hwdata's pci.ids / usb.ids, used to turn numeric IDs into names.

use std::collections::HashMap;
use std::fs;

#[derive(Default)]
pub struct IdDb {
    vendors: HashMap<u16, String>,
    devices: HashMap<(u16, u16), String>,
    /// PCI only: (class, subclass) -> name, and class -> name under key subclass 0xFFFF.
    classes: HashMap<(u8, u16), String>,
}

impl IdDb {
    pub fn load(path: &str) -> Self {
        let mut db = IdDb::default();
        let Ok(bytes) = fs::read(path) else { return db };
        let text = String::from_utf8_lossy(&bytes);

        let mut vendor: Option<u16> = None;
        let mut class: Option<u8> = None;
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("C ") {
                // "C 02  Network controller"
                vendor = None;
                if let Some((id, name)) = split_id(rest) {
                    if let Ok(c) = u8::from_str_radix(id, 16) {
                        class = Some(c);
                        db.classes.insert((c, 0xFFFF), name.to_string());
                    }
                }
                continue;
            }
            let tabs = line.bytes().take_while(|&b| b == b'\t').count();
            let body = &line[tabs..];
            let Some((id, name)) = split_id(body) else {
                // Other top-level sections (e.g. "AT", "HID" in usb.ids) end the vendor list.
                if tabs == 0 {
                    vendor = None;
                    class = None;
                }
                continue;
            };
            match tabs {
                0 => {
                    class = None;
                    vendor = u16::from_str_radix(id, 16).ok();
                    if let Some(v) = vendor {
                        db.vendors.insert(v, name.to_string());
                    }
                }
                1 => {
                    if let Ok(n) = u16::from_str_radix(id, 16) {
                        if let Some(v) = vendor {
                            db.devices.insert((v, n), name.to_string());
                        } else if let Some(c) = class {
                            db.classes.insert((c, n), name.to_string());
                        }
                    }
                }
                _ => {} // subsystems / prog-if: not needed
            }
        }
        db
    }

    pub fn vendor(&self, v: u16) -> Option<&str> {
        self.vendors.get(&v).map(String::as_str)
    }

    pub fn device(&self, v: u16, d: u16) -> Option<&str> {
        self.devices.get(&(v, d)).map(String::as_str)
    }

    #[allow(dead_code)]
    pub fn class(&self, class: u8, subclass: u8) -> Option<&str> {
        self.classes
            .get(&(class, subclass as u16))
            .or_else(|| self.classes.get(&(class, 0xFFFF)))
            .map(String::as_str)
    }
}

fn split_id(s: &str) -> Option<(&str, &str)> {
    let (id, name) = s.split_once("  ")?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((id, name.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vendors_devices_and_classes() {
        let dir = std::env::temp_dir().join(format!("cachy-hw-ids-{}", std::process::id()));
        fs::write(&dir, "# comment\n1002  AMD\n\t164c  Lucienne\n\t\t17aa 3f2a  subsys\nC 03  Display controller\n\t00  VGA compatible controller\n").unwrap();
        let db = IdDb::load(dir.to_str().unwrap());
        fs::remove_file(&dir).ok();
        assert_eq!(db.vendor(0x1002), Some("AMD"));
        assert_eq!(db.device(0x1002, 0x164c), Some("Lucienne"));
        assert_eq!(db.class(0x03, 0x00), Some("VGA compatible controller"));
        assert_eq!(db.class(0x03, 0x80), Some("Display controller"));
    }

    #[test]
    fn real_hwdata_loads() {
        let db = IdDb::load("/usr/share/hwdata/pci.ids");
        if db.vendors.is_empty() {
            return; // hwdata not installed (e.g. CI container)
        }
        assert!(db.vendor(0x8086).is_some_and(|v| v.contains("Intel")));
    }
}
