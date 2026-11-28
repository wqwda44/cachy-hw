//! Report format sent to the server. Bump SCHEMA_VERSION on breaking changes.

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Report {
    pub schema: u32,
    pub client: String,
    /// sha256 of a salted /etc/machine-id: lets the server replace a machine's
    /// older report for the same kernel without learning the machine-id itself.
    pub machine_hash: String,
    pub system: System,
    pub machine: Machine,
    pub devices: Vec<Device>,
    pub checks: Vec<Check>,
    pub overall: Option<Status>,
    pub comment: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct System {
    pub os_id: String,
    pub os_build: Option<String>,
    pub kernel: String,
    pub kernel_package: Option<String>,
    pub cpu_vendor: Option<String>,
    pub cpu_model: Option<String>,
    pub x86_level: Option<String>,
    pub desktop: Option<String>,
    pub session_type: Option<String>,
    pub packages: Vec<Package>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Package {
    pub name: String,
    pub version: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct Machine {
    pub vendor: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
    pub board_vendor: Option<String>,
    pub board_name: Option<String>,
    pub bios_version: Option<String>,
    pub chassis: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Bus {
    Pci,
    Usb,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Gpu,
    Wifi,
    Ethernet,
    Bluetooth,
    Audio,
    Webcam,
    Storage,
    CardReader,
    Fingerprint,
    Input,
    Other,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Gpu => "Видеокарта",
            Category::Wifi => "Wi-Fi",
            Category::Ethernet => "Ethernet",
            Category::Bluetooth => "Bluetooth",
            Category::Audio => "Звук",
            Category::Webcam => "Веб-камера",
            Category::Storage => "Накопитель",
            Category::CardReader => "Картридер",
            Category::Fingerprint => "Сканер отпечатков",
            Category::Input => "Ввод",
            Category::Other => "Другое",
        }
    }

    /// Categories worth asking the user about.
    pub fn rateable(self) -> bool {
        !matches!(self, Category::Other | Category::Storage | Category::Input)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Device {
    pub bus: Bus,
    /// Lowercase hex, 4 digits.
    pub vendor_id: String,
    pub device_id: String,
    pub subvendor_id: Option<String>,
    pub subdevice_id: Option<String>,
    /// PCI: 6 hex digits (class, subclass, prog-if). USB: interface classes, comma separated.
    pub class: String,
    pub category: Category,
    pub vendor_name: Option<String>,
    pub device_name: Option<String>,
    pub driver: Option<String>,
    pub status: Option<Status>,
    pub note: Option<String>,
    /// Kernel warnings/errors from the current boot that name this device (scrubbed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<String>,
}

impl Device {
    pub fn key(&self) -> String {
        format!(
            "{}:{}:{}",
            match self.bus {
                Bus::Pci => "pci",
                Bus::Usb => "usb",
            },
            self.vendor_id,
            self.device_id
        )
    }

    pub fn display_name(&self) -> String {
        match (&self.vendor_name, &self.device_name) {
            (Some(v), Some(d)) => format!("{v} {d}"),
            (Some(v), None) => format!("{v} [{}]", self.device_id),
            _ => self.key(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Works,
    Issues,
    Broken,
}

impl Status {
    pub const ALL: [Status; 3] = [Status::Works, Status::Issues, Status::Broken];

    pub fn label(self) -> &'static str {
        match self {
            Status::Works => "работает",
            Status::Issues => "работает с проблемами",
            Status::Broken => "не работает",
        }
    }
}

/// System-level behaviour that isn't tied to one device.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Check {
    pub id: String,
    pub status: Status,
    pub note: Option<String>,
}

pub const CHECKS: &[(&str, &str)] = &[
    ("suspend", "Сон и пробуждение (suspend/resume)"),
    ("brightness", "Регулировка яркости экрана"),
    ("touchpad", "Тачпад и жесты"),
    ("external-display", "Внешний монитор"),
];
