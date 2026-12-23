//! Auf welchem Weg der Ton die App verlässt: Standard-Ausgabegerät des Systems,
//! Art der Verbindung und Abtastrate. Nur zur Anzeige.

use cpal::InterfaceType;
use cpal::traits::{DeviceTrait, HostTrait};

use crate::i18n::t;

/// Verbindungsart des Ausgabegeräts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    BuiltIn,
    Usb,
    Bluetooth,
    AirPlay,
    Network,
    Hdmi,
    DisplayPort,
    Thunderbolt,
    FireWire,
    Pci,
    Spdif,
    Line,
    Virtual,
    Aggregate,
}

impl Link {
    pub fn label(self) -> &'static str {
        match self {
            Link::BuiltIn => t("Eingebaut", "Built-in"),
            Link::Usb => "USB",
            Link::Bluetooth => "Bluetooth",
            Link::AirPlay => "AirPlay",
            Link::Network => t("Netzwerk", "Network"),
            Link::Hdmi => "HDMI",
            Link::DisplayPort => "DisplayPort",
            Link::Thunderbolt => "Thunderbolt",
            Link::FireWire => "FireWire",
            Link::Pci => "PCI",
            Link::Spdif => "S/PDIF",
            Link::Line => "Line",
            Link::Virtual => t("Virtuell", "Virtual"),
            Link::Aggregate => t("Kombigerät", "Aggregate"),
        }
    }

    fn from_interface(kind: InterfaceType) -> Option<Self> {
        Some(match kind {
            InterfaceType::BuiltIn => Link::BuiltIn,
            InterfaceType::Usb => Link::Usb,
            InterfaceType::Bluetooth => Link::Bluetooth,
            InterfaceType::Network => Link::Network,
            InterfaceType::Hdmi => Link::Hdmi,
            InterfaceType::DisplayPort => Link::DisplayPort,
            InterfaceType::Thunderbolt => Link::Thunderbolt,
            InterfaceType::FireWire => Link::FireWire,
            InterfaceType::Pci => Link::Pci,
            InterfaceType::Spdif => Link::Spdif,
            InterfaceType::Line => Link::Line,
            InterfaceType::Virtual => Link::Virtual,
            InterfaceType::Aggregate => Link::Aggregate,
            _ => return None,
        })
    }
}

/// Stand des Standard-Ausgabegeräts.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub name: String,
    /// `None`, wenn das System die Verbindungsart nicht nennt (meist unter Linux).
    pub link: Option<Link>,
    /// Abtastrate des Geräts in Hz.
    pub rate: Option<u32>,
}

impl Output {
    /// „Name · Verbindung · 44,1 kHz“, ohne das, was nicht bekannt ist.
    pub fn summary(&self) -> String {
        let mut parts = vec![self.name.clone()];
        if let Some(link) = self.link {
            parts.push(link.label().to_string());
        }
        if let Some(rate) = self.rate {
            parts.push(khz(rate));
        }
        parts.join(" · ")
    }
}

/// Abtastrate in kHz in der Schreibweise der gewählten Sprache.
pub fn khz(rate: u32) -> String {
    let value = format!("{}", f64::from(rate) / 1000.0);
    let value = if crate::i18n::is_en() { value } else { value.replace('.', ",") };
    format!("{value} kHz")
}

/// Gerät zur gespeicherten Kennung, ohne Kennung das Standardgerät.
pub fn device(id: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    match id {
        Some(id) => host.device_by_id(&id.parse().ok()?),
        None => host.default_output_device(),
    }
}

/// Alle Ausgabegeräte als (Kennung, Name).
pub fn list() -> Vec<(String, String)> {
    let Ok(devices) = cpal::default_host().output_devices() else { return Vec::new() };
    devices
        .filter_map(|d| Some((d.id().ok()?.to_string(), d.description().ok()?.name().to_string())))
        .collect()
}

/// Fragt das Gerät `id` (ohne Kennung: das Standardgerät) ab; `None`, wenn es das nicht gibt.
pub fn current(id: Option<&str>) -> Option<Output> {
    let device = device(id)?;
    let description = device.description().ok()?;
    let uid = id.and(device.id().ok()).map(|d| d.id().to_string());
    let link = transport_link(uid.as_deref()).or_else(|| Link::from_interface(description.interface_type()));
    let rate = device.default_output_config().ok().map(|c| c.sample_rate());
    Some(Output { name: description.name().to_string(), link, rate })
}

/// cpal nennt unter macOS keine Verbindungsart, deshalb direkt bei CoreAudio nachfragen.
#[cfg(target_os = "macos")]
fn transport_link(uid: Option<&str>) -> Option<Link> {
    use objc2_core_audio as ca;
    use std::ptr::{NonNull, null};

    fn read(object: ca::AudioObjectID, selector: ca::AudioObjectPropertySelector) -> Option<u32> {
        let address = ca::AudioObjectPropertyAddress {
            mSelector: selector,
            mScope: ca::kAudioObjectPropertyScopeGlobal,
            mElement: ca::kAudioObjectPropertyElementMain,
        };
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: Beide gelesenen Eigenschaften sind 32 Bit groß, `size` nennt die Größe von `value`.
        let status = unsafe {
            ca::AudioObjectGetPropertyData(object, NonNull::from(&address), 0, null(), NonNull::from(&mut size), NonNull::from(&mut value).cast())
        };
        (status == 0).then_some(value)
    }

    let system = ca::kAudioObjectSystemObject as ca::AudioObjectID;
    let device = match uid {
        None => read(system, ca::kAudioHardwarePropertyDefaultOutputDevice)?,
        Some(uid) => {
            let address = ca::AudioObjectPropertyAddress {
                mSelector: ca::kAudioHardwarePropertyTranslateUIDToDevice,
                mScope: ca::kAudioObjectPropertyScopeGlobal,
                mElement: ca::kAudioObjectPropertyElementMain,
            };
            let uid = objc2_core_foundation::CFString::from_str(uid);
            let qualifier: *const objc2_core_foundation::CFString = &*uid;
            let mut device: ca::AudioObjectID = 0;
            let mut size = size_of::<ca::AudioObjectID>() as u32;
            // SAFETY: Der Zusatzwert ist ein Zeiger auf einen CFString, das Ergebnis eine Geräte-ID.
            let status = unsafe {
                ca::AudioObjectGetPropertyData(
                    system,
                    NonNull::from(&address),
                    size_of_val(&qualifier) as u32,
                    NonNull::from(&qualifier).cast().as_ptr(),
                    NonNull::from(&mut size),
                    NonNull::from(&mut device).cast(),
                )
            };
            (status == 0 && device != 0).then_some(device)?
        }
    };
    Some(match read(device, ca::kAudioDevicePropertyTransportType)? {
        ca::kAudioDeviceTransportTypeBuiltIn => Link::BuiltIn,
        ca::kAudioDeviceTransportTypeUSB => Link::Usb,
        ca::kAudioDeviceTransportTypeBluetooth | ca::kAudioDeviceTransportTypeBluetoothLE => Link::Bluetooth,
        ca::kAudioDeviceTransportTypeAirPlay => Link::AirPlay,
        ca::kAudioDeviceTransportTypeAVB => Link::Network,
        ca::kAudioDeviceTransportTypeHDMI => Link::Hdmi,
        ca::kAudioDeviceTransportTypeDisplayPort => Link::DisplayPort,
        ca::kAudioDeviceTransportTypeThunderbolt => Link::Thunderbolt,
        ca::kAudioDeviceTransportTypeFireWire => Link::FireWire,
        ca::kAudioDeviceTransportTypePCI => Link::Pci,
        ca::kAudioDeviceTransportTypeVirtual => Link::Virtual,
        ca::kAudioDeviceTransportTypeAggregate => Link::Aggregate,
        _ => return None,
    })
}

#[cfg(not(target_os = "macos"))]
fn transport_link(_uid: Option<&str>) -> Option<Link> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_leaves_out_what_is_unknown() {
        let mut out = Output { name: "Wohnzimmer".into(), link: Some(Link::AirPlay), rate: Some(48_000) };
        assert_eq!(out.summary(), "Wohnzimmer · AirPlay · 48 kHz");
        out.link = None;
        out.rate = None;
        assert_eq!(out.summary(), "Wohnzimmer");
    }
}
