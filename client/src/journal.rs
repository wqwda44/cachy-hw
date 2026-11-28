//! Attaches kernel warnings/errors from the current boot to the devices they are about.
//!
//! Only lines that start with "<driver> <address>:" of a reported device (or "Bluetooth:" for the
//! Bluetooth adapter) are kept, so unrelated messages such as firewall logs never leave the machine.
//! Kept lines are scrubbed of MAC/IP addresses, UUIDs and serial numbers.

use crate::report::{Category, Device};
use regex::Regex;
use std::process::Command;
use std::sync::OnceLock;

pub const MAX_LINES_PER_DEVICE: usize = 8;
pub const MAX_LINE_LEN: usize = 300;

/// Kernel messages of priority warning or worse from the current boot.
pub fn kernel_warnings() -> Vec<String> {
    let Ok(out) = Command::new("journalctl")
        .args(["-k", "-b", "-p", "warning", "-o", "cat", "--no-pager", "-q"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

/// `addrs[i]` are the sysfs addresses of `devices[i]` (PCI "0000:04:00.0", USB "3-4").
pub fn attach(devices: &mut [Device], addrs: &[Vec<String>], lines: &[String]) {
    let bluetooth: Vec<usize> = devices
        .iter()
        .enumerate()
        .filter(|(_, d)| d.category == Category::Bluetooth)
        .map(|(i, _)| i)
        .collect();

    for line in lines {
        let target = devices
            .iter()
            .zip(addrs)
            .position(|(d, a)| a.iter().any(|addr| matches_device(line, d, addr)))
            .or_else(|| {
                // "Bluetooth: hci0: ..." names no bus address; attribute it when there is one adapter.
                (line.starts_with("Bluetooth: ") && bluetooth.len() == 1).then(|| bluetooth[0])
            });
        let Some(i) = target else { continue };
        let log = &mut devices[i].log;
        let clean = scrub(line);
        if log.len() < MAX_LINES_PER_DEVICE && !log.contains(&clean) {
            log.push(clean);
        }
    }
}

fn matches_device(line: &str, dev: &Device, addr: &str) -> bool {
    let Some(rest) = dev.driver.as_deref().and_then(|drv| line.strip_prefix(drv)) else {
        // USB interface messages are often prefixed by the driver of an interface we did not keep.
        return line.starts_with(&format!("usb {addr}:"));
    };
    let Some(rest) = rest.strip_prefix(' ') else {
        return false;
    };
    // PCI: "0000:04:00.0: ..."; USB: "3-4: ..." or "3-4:1.0: ..."
    rest.strip_prefix(addr).is_some_and(|r| r.starts_with(':'))
}

pub fn scrub(line: &str) -> String {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let rules = RULES.get_or_init(|| {
        [
            (r"\b[0-9a-fA-F]{2}(?::[0-9a-fA-F]{2}){5,}\b", "<mac>"),
            (
                r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b",
                "<uuid>",
            ),
            (r"\b(?:\d{1,3}\.){3}\d{1,3}\b", "<ip>"),
            (r"\b(?:[0-9a-fA-F]{1,4}:){3,7}[0-9a-fA-F]{1,4}\b", "<ip6>"),
            (r"(?:[Ss]erial(?:[Nn]umber)?|SERIAL)\s*[:=]\s*\S+", "serial: <serial>"),
        ]
        .into_iter()
        .map(|(re, rep)| (Regex::new(re).expect("valid regex"), rep))
        .collect()
    });
    let mut s = line.to_string();
    for (re, rep) in rules {
        s = re.replace_all(&s, *rep).into_owned();
    }
    if s.len() > MAX_LINE_LEN {
        let mut cut = MAX_LINE_LEN;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Bus;

    fn dev(bus: Bus, category: Category, driver: &str) -> Device {
        Device {
            bus,
            vendor_id: "1002".into(),
            device_id: "164c".into(),
            subvendor_id: None,
            subdevice_id: None,
            class: String::new(),
            category,
            vendor_name: None,
            device_name: None,
            driver: Some(driver.into()),
            status: None,
            note: None,
            log: Vec::new(),
        }
    }

    #[test]
    fn attaches_only_device_lines() {
        let mut devs = vec![
            dev(Bus::Pci, Category::Gpu, "amdgpu"),
            dev(Bus::Pci, Category::Ethernet, "r8169"),
            dev(Bus::Usb, Category::Bluetooth, "btusb"),
        ];
        let addrs: Vec<Vec<String>> = vec![
            vec!["0000:04:00.0".into()],
            vec!["0000:01:00.0".into()],
            vec!["3-4".into()],
        ];
        let lines: Vec<String> = [
            "amdgpu 0000:04:00.0: psp gfx command LOAD_TA(0x1) failed",
            "amdgpu 0000:04:00.0: psp gfx command LOAD_TA(0x1) failed",
            "amdgpu 0000:05:00.0: other gpu",
            "r8169 0000:01:00.0: can't disable ASPM",
            "Bluetooth: hci0: command not supported",
            "[UFW BLOCK] IN=wlan0 MAC=14:5a:fc:58:e6:13 SRC=192.168.0.10",
            "TSC synchronization [CPU#0 -> CPU#2]:",
        ]
        .map(String::from)
        .to_vec();
        attach(&mut devs, &addrs, &lines);
        assert_eq!(
            devs[0].log,
            vec!["amdgpu 0000:04:00.0: psp gfx command LOAD_TA(0x1) failed"]
        );
        assert_eq!(devs[1].log.len(), 1);
        assert_eq!(devs[2].log, vec!["Bluetooth: hci0: command not supported"]);
    }

    #[test]
    fn usb_interface_suffix_matches() {
        let d = dev(Bus::Usb, Category::Webcam, "uvcvideo");
        assert!(matches_device(
            "uvcvideo 3-4:1.0: Failed to query",
            &d,
            "3-4"
        ));
        assert!(!matches_device("uvcvideo 3-41:1.0: other", &d, "3-4"));
    }

    #[test]
    fn scrubs_identifiers() {
        let s = scrub("wlan0: authenticate with 98:03:8e:be:aa:67 from 192.168.0.1 SerialNumber: ABC123 uuid 123e4567-e89b-12d3-a456-426614174000 fe80::1:2:3:4");
        assert!(!s.contains("98:03"), "{s}");
        assert!(!s.contains("192.168"), "{s}");
        assert!(!s.contains("ABC123"), "{s}");
        assert!(!s.contains("123e4567"), "{s}");
        // PCI addresses must survive.
        assert_eq!(scrub("amdgpu 0000:04:00.0: x"), "amdgpu 0000:04:00.0: x");
    }
}
