//! Collects hardware and system information from sysfs/procfs. Never reads
//! serial numbers, MAC addresses, hostnames or user names.

use crate::ids::IdDb;
use crate::report::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::process::Command;

const PCI_IDS: &str = "/usr/share/hwdata/pci.ids";
const USB_IDS: &str = "/usr/share/hwdata/usb.ids";

/// Packages whose versions usually matter when hardware breaks.
const TRACKED_PACKAGES: &[&str] = &[
    "linux-firmware",
    "mesa",
    "vulkan-radeon",
    "vulkan-intel",
    "nvidia-utils",
    "nvidia-open-dkms",
    "sof-firmware",
    "pipewire",
    "wireplumber",
    "bluez",
    "power-profiles-daemon",
    "scx-scheds",
    "kwin",
    "mutter",
    "chwd",
];

/// USB vendors whose vendor-specific (0xff) devices are almost always fingerprint readers.
const FINGERPRINT_VENDORS: &[u16] = &[0x27c6, 0x06cb, 0x04f3, 0x138a, 0x10a5, 0x1c7a, 0x2808];

pub fn probe() -> Report {
    let pci_db = IdDb::load(PCI_IDS);
    let usb_db = IdDb::load(USB_IDS);

    let mut found = pci_devices(&pci_db);
    found.extend(usb_devices(&usb_db));
    let (mut devices, addrs): (Vec<Device>, Vec<Vec<String>>) = found.into_iter().unzip();
    crate::journal::attach(&mut devices, &addrs, &crate::journal::kernel_warnings());

    Report {
        schema: SCHEMA_VERSION,
        client: concat!("cachy-hw/", env!("CARGO_PKG_VERSION")).to_string(),
        machine_hash: machine_hash(),
        system: system(),
        machine: machine(),
        devices,
        checks: Vec::new(),
        overall: None,
        comment: None,
    }
}

fn read(path: impl AsRef<Path>) -> Option<String> {
    let s = fs::read_to_string(path).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn read_hex(path: impl AsRef<Path>) -> Option<u32> {
    let s = read(path)?;
    u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

fn driver(dev: &Path) -> Option<String> {
    let link = fs::read_link(dev.join("driver")).ok()?;
    Some(link.file_name()?.to_string_lossy().into_owned())
}

fn machine_hash() -> String {
    let id = read("/etc/machine-id").unwrap_or_default();
    let digest = Sha256::digest(format!("cachy-hw:v1:{id}"));
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn system() -> System {
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let os_field = |key: &str| {
        os.lines()
            .find_map(|l| l.strip_prefix(&format!("{key}=")))
            .map(|v| v.trim_matches('"').to_string())
    };

    let kernel = read("/proc/sys/kernel/osrelease").unwrap_or_default();
    let kernel_package = command_stdout(
        "pacman",
        &["-Qqo", &format!("/usr/lib/modules/{kernel}/vmlinuz")],
    );

    let cpuinfo = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let cpu_field = |key: &str| {
        cpuinfo
            .lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_once(':'))
            .map(|(_, v)| v.trim().to_string())
    };
    let flags = cpu_field("flags").unwrap_or_default();

    System {
        os_id: os_field("ID").unwrap_or_else(|| "unknown".into()),
        os_build: os_field("BUILD_ID").or_else(|| os_field("VERSION_ID")),
        kernel,
        kernel_package,
        cpu_vendor: cpu_field("vendor_id"),
        cpu_model: cpu_field("model name"),
        x86_level: x86_level(&flags),
        desktop: std::env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .filter(|s| !s.is_empty()),
        session_type: std::env::var("XDG_SESSION_TYPE")
            .ok()
            .filter(|s| !s.is_empty()),
        packages: packages(),
    }
}

fn command_stdout(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

fn packages() -> Vec<Package> {
    // pacman -Q exits non-zero when some names are missing but still prints the rest.
    let Ok(out) = Command::new("pacman")
        .arg("-Q")
        .args(TRACKED_PACKAGES)
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(n, v)| Package {
            name: n.into(),
            version: v.into(),
        })
        .collect()
}

fn x86_level(flags: &str) -> Option<String> {
    let has = |list: &[&str]| {
        list.iter()
            .all(|f| flags.split_whitespace().any(|x| x == *f))
    };
    if flags.is_empty() {
        return None;
    }
    let v2 = ["cx16", "lahf_lm", "popcnt", "sse4_1", "sse4_2", "ssse3"];
    let v3 = [
        "avx", "avx2", "bmi1", "bmi2", "f16c", "fma", "abm", "movbe", "xsave",
    ];
    let v4 = ["avx512f", "avx512bw", "avx512cd", "avx512dq", "avx512vl"];
    let level = if !has(&v2) {
        "x86-64"
    } else if !has(&v3) {
        "x86-64-v2"
    } else if !has(&v4) {
        "x86-64-v3"
    } else {
        "x86-64-v4"
    };
    Some(level.into())
}

fn machine() -> Machine {
    let dmi = |f: &str| read(format!("/sys/class/dmi/id/{f}")).filter(|s| !is_placeholder(s));
    Machine {
        vendor: dmi("sys_vendor"),
        // Lenovo keeps the marketing name in product_version and a type code in product_name.
        product: dmi("product_name"),
        version: dmi("product_version"),
        board_vendor: dmi("board_vendor"),
        board_name: dmi("board_name"),
        bios_version: dmi("bios_version"),
        chassis: dmi("chassis_type")
            .and_then(|t| chassis(&t))
            .map(String::from),
    }
}

fn is_placeholder(s: &str) -> bool {
    const JUNK: &[&str] = &[
        "to be filled by o.e.m.",
        "default string",
        "system product name",
        "system manufacturer",
        "system version",
        "not applicable",
        "none",
        "o.e.m.",
        "0123456789",
    ];
    JUNK.contains(&s.to_ascii_lowercase().as_str())
}

fn chassis(t: &str) -> Option<&'static str> {
    Some(match t.parse::<u32>().ok()? {
        3 | 4 | 5 | 6 | 7 | 15 | 16 | 24 | 35 | 36 => "desktop",
        8 | 9 | 10 | 14 => "laptop",
        13 => "all-in-one",
        30 => "tablet",
        31 => "convertible",
        32 => "detachable",
        17 | 23 | 28 => "server",
        11 => "handheld",
        _ => return None,
    })
}

fn pci_devices(db: &IdDb) -> Vec<(Device, Vec<String>)> {
    let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let (Some(class), Some(vendor), Some(device)) = (
            read_hex(p.join("class")),
            read_hex(p.join("vendor")),
            read_hex(p.join("device")),
        ) else {
            continue;
        };
        let base = (class >> 16) as u8;
        let sub = (class >> 8) as u8;
        // Bridges and generic system peripherals are noise, except SD host controllers.
        if base == 0x06 || (base == 0x08 && sub != 0x05) {
            continue;
        }
        let drv = driver(&p);
        let category = pci_category(base, sub, drv.as_deref());
        let (vendor, device) = (vendor as u16, device as u16);
        out.push((
            Device {
                bus: Bus::Pci,
                vendor_id: format!("{vendor:04x}"),
                device_id: format!("{device:04x}"),
                subvendor_id: read_hex(p.join("subsystem_vendor")).map(|v| format!("{v:04x}")),
                subdevice_id: read_hex(p.join("subsystem_device")).map(|v| format!("{v:04x}")),
                class: format!("{class:06x}"),
                category,
                vendor_name: db.vendor(vendor).map(String::from),
                device_name: db.device(vendor, device).map(String::from),
                driver: drv,
                status: None,
                note: None,
                log: Vec::new(),
            },
            entry.file_name().to_string_lossy().into_owned(),
        ));
    }
    out.sort_by(|(a, _), (b, _)| a.class.cmp(&b.class).then(a.key().cmp(&b.key())));
    merge_duplicates(out)
}

/// Identical devices at several addresses (e.g. two xHCI controllers) are one entry for rating
/// purposes; their addresses are kept together so kernel log lines from any of them match.
fn merge_duplicates(sorted: Vec<(Device, String)>) -> Vec<(Device, Vec<String>)> {
    let mut out: Vec<(Device, Vec<String>)> = Vec::new();
    for (dev, addr) in sorted {
        match out.last_mut() {
            Some((last, addrs)) if last.key() == dev.key() => addrs.push(addr),
            _ => out.push((dev, vec![addr])),
        }
    }
    out
}

fn pci_category(base: u8, sub: u8, driver: Option<&str>) -> Category {
    let drv = driver.unwrap_or("");
    match (base, sub) {
        (0x03, _) => Category::Gpu,
        (0x02, 0x80) => Category::Wifi,
        (0x02, _) => Category::Ethernet,
        (0x04, 0x01 | 0x03) => Category::Audio,
        (0x04, _) if drv.starts_with("snd") => Category::Audio,
        (0x01, _) => Category::Storage,
        (0x08, 0x05) => Category::CardReader,
        (0x0d, 0x11) => Category::Bluetooth,
        _ if drv.starts_with("rtsx") => Category::CardReader,
        _ => Category::Other,
    }
}

fn usb_devices(db: &IdDb) -> Vec<(Device, Vec<String>)> {
    let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Interfaces contain ':', root hubs start with "usb".
        if name.contains(':') || name.starts_with("usb") {
            continue;
        }
        let p = entry.path();
        let (Some(vendor), Some(product)) =
            (read_hex(p.join("idVendor")), read_hex(p.join("idProduct")))
        else {
            continue;
        };
        if read_hex(p.join("bDeviceClass")) == Some(0x09) {
            continue; // hub
        }
        let (vendor, product) = (vendor as u16, product as u16);

        // Gather interface classes and the first bound driver.
        let mut classes: Vec<u8> = Vec::new();
        let mut drivers: Vec<String> = Vec::new();
        if let Ok(ifaces) = fs::read_dir(&p) {
            for i in ifaces.flatten() {
                if !i
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&format!("{name}:"))
                {
                    continue;
                }
                if let Some(c) = read_hex(i.path().join("bInterfaceClass")) {
                    if !classes.contains(&(c as u8)) {
                        classes.push(c as u8);
                    }
                }
                if let Some(d) = driver(&i.path()) {
                    if !drivers.contains(&d) {
                        drivers.push(d);
                    }
                }
            }
        }
        classes.sort_unstable();
        let category = usb_category(vendor, &classes, &drivers);
        out.push((
            Device {
                bus: Bus::Usb,
                vendor_id: format!("{vendor:04x}"),
                device_id: format!("{product:04x}"),
                subvendor_id: None,
                subdevice_id: None,
                class: classes
                    .iter()
                    .map(|c| format!("{c:02x}"))
                    .collect::<Vec<_>>()
                    .join(","),
                category,
                vendor_name: db.vendor(vendor).map(String::from),
                // Prefer the id database; fall back to the string the firmware reports
                // (e.g. "Integrated Camera") when hwdata doesn't know the device yet.
                device_name: db
                    .device(vendor, product)
                    .map(String::from)
                    .or_else(|| read(p.join("product"))),
                driver: drivers.into_iter().find(|d| d != "usbhid" && d != "usbfs"),
                status: None,
                note: None,
                log: Vec::new(),
            },
            entry.file_name().to_string_lossy().into_owned(),
        ));
    }
    out.sort_by_key(|(d, _)| d.key());
    merge_duplicates(out)
}

fn usb_category(vendor: u16, classes: &[u8], drivers: &[String]) -> Category {
    const WIFI_DRIVERS: &[&str] = &[
        "rtw", "rtl8", "r8188", "mt7", "mt76", "ath9k", "ath10k", "carl9170", "rt2800", "brcmfmac",
        "88",
    ];
    if classes.contains(&0x0e) {
        return Category::Webcam;
    }
    if classes.contains(&0xe0) {
        return Category::Bluetooth;
    }
    if drivers
        .iter()
        .any(|d| WIFI_DRIVERS.iter().any(|w| d.starts_with(w)))
    {
        return Category::Wifi;
    }
    if drivers
        .iter()
        .any(|d| d == "r8152" || d == "ax88179_178a" || d == "cdc_ncm" || d == "cdc_ether")
    {
        return Category::Ethernet;
    }
    if classes.contains(&0x01) {
        return Category::Audio;
    }
    if classes == [0xff] && FINGERPRINT_VENDORS.contains(&vendor) {
        return Category::Fingerprint;
    }
    if classes.contains(&0x08) {
        return Category::Storage;
    }
    if classes.contains(&0x03) {
        return Category::Input;
    }
    Category::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x86_levels() {
        assert_eq!(x86_level(""), None);
        assert_eq!(x86_level("fpu sse sse2").as_deref(), Some("x86-64"));
        let v3 =
            "cx16 lahf_lm popcnt sse4_1 sse4_2 ssse3 avx avx2 bmi1 bmi2 f16c fma abm movbe xsave";
        assert_eq!(x86_level(v3).as_deref(), Some("x86-64-v3"));
        let v4 = format!("{v3} avx512f avx512bw avx512cd avx512dq avx512vl");
        assert_eq!(x86_level(&v4).as_deref(), Some("x86-64-v4"));
    }

    #[test]
    fn usb_categories() {
        let none: Vec<String> = Vec::new();
        assert_eq!(usb_category(0x04f2, &[0x0e], &none), Category::Webcam);
        assert_eq!(usb_category(0x0cf3, &[0xe0], &none), Category::Bluetooth);
        assert_eq!(
            usb_category(0x0bda, &[0xff], &["rtw88_8822bu".into()]),
            Category::Wifi
        );
        assert_eq!(usb_category(0x27c6, &[0xff], &none), Category::Fingerprint);
        assert_eq!(usb_category(0x046d, &[0x03], &none), Category::Input);
    }

    #[test]
    fn pci_categories() {
        assert_eq!(pci_category(0x03, 0x00, Some("amdgpu")), Category::Gpu);
        assert_eq!(pci_category(0x02, 0x80, None), Category::Wifi);
        assert_eq!(
            pci_category(0x04, 0x80, Some("snd_pci_acp6x")),
            Category::Audio
        );
        assert_eq!(
            pci_category(0xff, 0x00, Some("rtsx_pci")),
            Category::CardReader
        );
    }

    #[test]
    fn placeholders_dropped() {
        assert!(is_placeholder("To be filled by O.E.M."));
        assert!(!is_placeholder("ThinkPad T14"));
    }
}
