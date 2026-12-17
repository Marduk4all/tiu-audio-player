//! Der Zugriff auf das CD-Laufwerk, je Betriebssystem. Nur das Lesen der Inhaltsangabe (TOC) und roher Audiosektoren:
//! Titelnamen, Kennung und Schreiben der Datei stehen in `cd.rs`.
//!
//! - macOS: das System hängt eine Audio-CD als Volume ein. Die TOC steht in `.TOC.plist`, die Sektoren liest
//!   `ioctl(DKIOCCDREAD)` auf `/dev/rdiskN` (wie VLC); die AIFF-Dateien des Volumes liefern nur die Reihenfolge und die Namen.
//! - Linux: `ioctl` auf `/dev/sr*` (CDROMREADTOCENTRY, CDROMREADAUDIO).
//! - Windows: `DeviceIoControl` auf `\\.\X:` (IOCTL_CDROM_READ_TOC, IOCTL_CDROM_RAW_READ).

use std::path::PathBuf;

/// Bytes eines Audiosektors (588 Stereo-Abtastwerte zu 16 Bit).
pub const SECTOR: usize = 2352;

/// Inhaltsangabe einer CD: Beginn jedes Audiotitels und das Ende, jeweils als Sektornummer (LBA, ab 0).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Toc {
    /// Nummer des ersten Titels auf der CD (fast immer 1).
    pub first: u32,
    pub starts: Vec<u32>,
    pub leadout: u32,
}

/// Eine eingelegte Audio-CD, wie das Betriebssystem sie liefert.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RawDisc {
    /// Name zur Anzeige (Volumename oder Laufwerk).
    pub label: String,
    /// Laufwerk: Gerätepfad (Linux), Laufwerksbuchstabe (Windows) oder Volumepfad (macOS).
    pub device: String,
    pub toc: Option<Toc>,
    /// Nur macOS: die AIFF-Dateien der Titel in Reihenfolge.
    pub files: Vec<PathBuf>,
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::CString;

    /// Ist der Pfad ein von macOS eingehängtes Audio-CD-Volume (Dateisystem „cddafs“)? Dann das Rohgerät dazu
    /// (`/dev/rdiskN`), von dem sich die Sektoren lesen lassen.
    fn raw_device(path: &std::path::Path) -> Option<String> {
        let c = CString::new(path.to_string_lossy().as_bytes()).ok()?;
        // SAFETY: `c` ist ein gültiger C-String, `stat` ein ausreichend großer, nullierter Puffer.
        let (kind, from) = unsafe {
            let mut stat: libc::statfs = std::mem::zeroed();
            if libc::statfs(c.as_ptr(), &mut stat) != 0 {
                return None;
            }
            (
                std::ffi::CStr::from_ptr(stat.f_fstypename.as_ptr()).to_string_lossy().into_owned(),
                std::ffi::CStr::from_ptr(stat.f_mntfromname.as_ptr()).to_string_lossy().into_owned(),
            )
        };
        (kind == "cddafs").then(|| from.replacen("/dev/disk", "/dev/rdisk", 1))
    }

    /// Rohgerät und Inhaltsangabe, wenn `dir` die Wurzel einer eingehängten Audio-CD ist.
    pub fn volume_info(dir: &std::path::Path) -> Option<(String, Toc)> {
        let device = raw_device(dir)?;
        let toc = parse_toc_plist(&std::fs::read(dir.join(".TOC.plist")).ok()?)?;
        Some((device, toc))
    }

    /// Zahl am Anfang eines Dateinamens („3 Audio Track.aiff“ → 3).
    fn leading_number(name: &str) -> u32 {
        name.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(u32::MAX)
    }

    pub fn discs() -> Vec<RawDisc> {
        let Ok(read) = std::fs::read_dir("/Volumes") else { return Vec::new() };
        let mut out = Vec::new();
        for entry in read.flatten() {
            let path = entry.path();
            let Some(device) = raw_device(&path) else { continue };
            let mut files: Vec<PathBuf> = std::fs::read_dir(&path)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("aiff") || e.eq_ignore_ascii_case("aif")))
                .collect();
            files.sort_by_key(|p| leading_number(&p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
            let toc = std::fs::read(path.join(".TOC.plist")).ok().and_then(|bytes| parse_toc_plist(&bytes));
            out.push(RawDisc { label: entry.file_name().to_string_lossy().into_owned(), device, toc, files });
        }
        out
    }

    /// Liest Titelanfänge und Ende aus `.TOC.plist`. Die Datei ist XML; wir suchen nur die Zahlen hinter „Start Block“
    /// und „Leadout Block“ und brauchen deshalb keine Plist-Bibliothek.
    pub fn parse_toc_plist(bytes: &[u8]) -> Option<Toc> {
        let text = String::from_utf8_lossy(bytes);
        let numbers = |key: &str| -> Vec<u32> {
            let mut out = Vec::new();
            let mut rest = &text[..];
            let marker = format!("<key>{key}</key>");
            while let Some(at) = rest.find(&marker) {
                rest = &rest[at + marker.len()..];
                if let Some(v) = rest.split("<integer>").nth(1).and_then(|s| s.split("</integer>").next()).and_then(|s| s.trim().parse().ok()) {
                    out.push(v);
                }
            }
            out
        };
        // Die Blöcke der Plist zählen vom Anfang der Zeitangabe (wie Minute:Sekunde:Bild, 2 s = 150 Bilder Vorlauf), das
        // Lesen vom Gerät zählt ab dem ersten Sektor. Ohne den Abzug beginnt jeder Titel 2 Sekunden zu spät und endet
        // in den ersten Sekunden des nächsten.
        const LEAD_IN: u32 = 150;
        let starts: Vec<u32> = numbers("Start Block").into_iter().map(|b| b.saturating_sub(LEAD_IN)).collect();
        let leadout = numbers("Leadout Block").first().copied()?.saturating_sub(LEAD_IN);
        (!starts.is_empty()).then_some(Toc { first: 1, starts, leadout })
    }

    /// `dk_cd_read_t` aus `IOKit/storage/IOCDMediaBSDClient.h` (64 Bit).
    #[repr(C)]
    struct CdRead {
        offset: u64,
        sector_area: u8,
        sector_type: u8,
        reserved: [u8; 10],
        buffer_length: u32,
        buffer: *mut u8,
    }

    /// `_IOWR('d', 96, dk_cd_read_t)`: Lesen eines Bereichs der CD.
    pub const DKIOCCDREAD: libc::c_ulong = 0xC000_0000 | (std::mem::size_of::<CdRead>() as libc::c_ulong) << 16 | (b'd' as libc::c_ulong) << 8 | 96;
    const SECTOR_AREA_USER: u8 = 0x10;
    const SECTOR_TYPE_CDDA: u8 = 0x01;

    pub fn read_audio(device: &str, lba: u32, count: u32, buf: &mut [u8]) -> Result<(), String> {
        use std::os::fd::AsRawFd;
        let length = count as usize * SECTOR;
        if buf.len() < length {
            return Err("Puffer zu klein".into());
        }
        let file = std::fs::File::open(device).map_err(|e| format!("{device}: {e}"))?;
        let mut request = CdRead {
            offset: u64::from(lba) * SECTOR as u64,
            sector_area: SECTOR_AREA_USER,
            sector_type: SECTOR_TYPE_CDDA,
            reserved: [0; 10],
            buffer_length: length as u32,
            buffer: buf.as_mut_ptr(),
        };
        // SAFETY: `request` hat das Layout von `dk_cd_read_t`, `buf` fasst `length` Bytes.
        if unsafe { libc::ioctl(file.as_raw_fd(), DKIOCCDREAD, &mut request) } != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::os::fd::AsRawFd;

    const CDROMREADTOCHDR: libc::c_ulong = 0x5305;
    const CDROMREADTOCENTRY: libc::c_ulong = 0x5306;
    const CDROMREADAUDIO: libc::c_ulong = 0x530e;
    const CDROM_LBA: u8 = 0x01;
    const CDROM_LEADOUT: u8 = 0xAA;

    #[repr(C)]
    #[derive(Default)]
    struct TocHeader {
        start: u8,
        end: u8,
    }

    #[repr(C)]
    #[derive(Default)]
    struct TocEntry {
        track: u8,
        adr_ctrl: u8,
        format: u8,
        addr: i32,
        datamode: u8,
    }

    #[repr(C)]
    struct ReadAudio {
        addr: i32,
        addr_format: u8,
        nframes: i32,
        buf: *mut u8,
    }

    fn open(device: &str) -> Result<std::fs::File, String> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(device).map_err(|e| format!("{device}: {e}"))
    }

    fn toc(file: &std::fs::File) -> Option<Toc> {
        let fd = file.as_raw_fd();
        let mut header = TocHeader::default();
        // SAFETY: `header` hat das Layout von `struct cdrom_tochdr`.
        if unsafe { libc::ioctl(fd, CDROMREADTOCHDR, &mut header) } != 0 {
            return None;
        }
        let entry = |track: u8| -> Option<TocEntry> {
            let mut e = TocEntry { track, format: CDROM_LBA, ..Default::default() };
            // SAFETY: `e` hat das Layout von `struct cdrom_tocentry` (12 Bytes).
            (unsafe { libc::ioctl(fd, CDROMREADTOCENTRY, &mut e) } == 0).then_some(e)
        };
        let mut starts = Vec::new();
        for track in header.start..=header.end {
            let e = entry(track)?;
            // Bit 2 der Steuerbits: Datentitel, kein Audio
            if e.adr_ctrl >> 4 & 0x4 == 0 {
                starts.push(e.addr.max(0) as u32);
            }
        }
        let leadout = entry(CDROM_LEADOUT)?.addr.max(0) as u32;
        (!starts.is_empty()).then_some(Toc { first: u32::from(header.start), starts, leadout })
    }

    pub fn discs() -> Vec<RawDisc> {
        (0..4)
            .map(|n| format!("/dev/sr{n}"))
            .filter_map(|device| {
                let file = open(&device).ok()?;
                let toc = toc(&file)?;
                Some(RawDisc { label: device.clone(), device, toc: Some(toc), files: Vec::new() })
            })
            .collect()
    }

    pub fn read_audio(device: &str, lba: u32, count: u32, buf: &mut [u8]) -> Result<(), String> {
        let file = open(device)?;
        if buf.len() < count as usize * SECTOR {
            return Err("Puffer zu klein".into());
        }
        let mut request = ReadAudio { addr: lba as i32, addr_format: CDROM_LBA, nframes: count as i32, buf: buf.as_mut_ptr() };
        // SAFETY: `request` hat das Layout von `struct cdrom_read_audio`, `buf` fasst `count` Sektoren.
        if unsafe { libc::ioctl(file.as_raw_fd(), CDROMREADAUDIO, &mut request) } != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, GetDriveTypeW, GetLogicalDrives, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const IOCTL_CDROM_READ_TOC: u32 = 0x0002_4000;
    const IOCTL_CDROM_RAW_READ: u32 = 0x0002_403E;
    const DRIVE_CDROM: u32 = 5;
    /// TrackMode „CDDA“ in `RAW_READ_INFO`.
    const CDDA: u32 = 2;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct TrackData {
        reserved: u8,
        control_adr: u8,
        track_number: u8,
        reserved1: u8,
        address: [u8; 4],
    }

    #[repr(C)]
    struct TocData {
        length: [u8; 2],
        first: u8,
        last: u8,
        tracks: [TrackData; 100],
    }

    #[repr(C)]
    struct RawReadInfo {
        disk_offset: i64,
        sector_count: u32,
        track_mode: u32,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open(letter: &str) -> Result<HANDLE, String> {
        let path = wide(&format!("\\\\.\\{letter}:"));
        // SAFETY: gültiger, nullterminierter Pfad; die übrigen Argumente sind Standardwerte.
        let handle = unsafe { CreateFileW(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
        if handle == INVALID_HANDLE_VALUE { Err(std::io::Error::last_os_error().to_string()) } else { Ok(handle) }
    }

    fn lba(address: [u8; 4]) -> u32 {
        // [0, Minute, Sekunde, Bild]; 75 Bilder je Sekunde, die ersten 150 sind die Vorlücke
        ((u32::from(address[1]) * 60 + u32::from(address[2])) * 75 + u32::from(address[3])).saturating_sub(150)
    }

    fn toc(handle: HANDLE) -> Option<Toc> {
        // SAFETY: `TocData` ist ein reiner Zahlenpuffer; wir nullen ihn vor dem Aufruf.
        let mut data: TocData = unsafe { std::mem::zeroed() };
        let mut returned = 0u32;
        let ok = unsafe { DeviceIoControl(handle, IOCTL_CDROM_READ_TOC, std::ptr::null(), 0, &mut data as *mut _ as *mut _, std::mem::size_of::<TocData>() as u32, &mut returned, std::ptr::null_mut()) };
        if ok == 0 {
            return None;
        }
        let count = usize::from(data.last).saturating_sub(usize::from(data.first)) + 1;
        let mut starts = Vec::new();
        for t in data.tracks.iter().take(count) {
            if t.control_adr & 0x4 == 0 {
                starts.push(lba(t.address));
            }
        }
        // Der Eintrag nach dem letzten Titel ist das Ende (Nummer 0xAA)
        let leadout = lba(data.tracks.get(count)?.address);
        (!starts.is_empty()).then_some(Toc { first: u32::from(data.first), starts, leadout })
    }

    pub fn discs() -> Vec<RawDisc> {
        // SAFETY: reine Abfragen ohne Zeiger.
        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for i in 0..26u32 {
            if mask >> i & 1 == 0 {
                continue;
            }
            let letter = char::from(b'A' + i as u8).to_string();
            let root = wide(&format!("{letter}:\\"));
            if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_CDROM {
                continue;
            }
            let Ok(handle) = open(&letter) else { continue };
            let toc = toc(handle);
            unsafe { CloseHandle(handle) };
            if let Some(toc) = toc {
                out.push(RawDisc { label: format!("{letter}:"), device: letter, toc: Some(toc), files: Vec::new() });
            }
        }
        out
    }

    pub fn read_audio(device: &str, lba: u32, count: u32, buf: &mut [u8]) -> Result<(), String> {
        if buf.len() < count as usize * SECTOR {
            return Err("Puffer zu klein".into());
        }
        let handle = open(device)?;
        // Die Sektornummer zählt hier in Datensektoren zu 2048 Bytes, auch bei Audio
        let info = RawReadInfo { disk_offset: i64::from(lba) * 2048, sector_count: count, track_mode: CDDA };
        let mut returned = 0u32;
        let ok = unsafe { DeviceIoControl(handle, IOCTL_CDROM_RAW_READ, &info as *const _ as *const _, std::mem::size_of::<RawReadInfo>() as u32, buf.as_mut_ptr() as *mut _, (count as usize * SECTOR) as u32, &mut returned, std::ptr::null_mut()) };
        let result = if ok == 0 { Err(std::io::Error::last_os_error().to_string()) } else { Ok(()) };
        unsafe { CloseHandle(handle) };
        result
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod imp {
    use super::*;
    pub fn discs() -> Vec<RawDisc> {
        Vec::new()
    }
    pub fn read_audio(_device: &str, _lba: u32, _count: u32, _buf: &mut [u8]) -> Result<(), String> {
        Err("Auf diesem System nicht unterstützt".into())
    }
}

/// Alle eingelegten Audio-CDs.
pub fn discs() -> Vec<RawDisc> {
    imp::discs()
}

/// Wirft die CD im Laufwerk `device` aus (Rohgerät, wie in `RawDisc::device`).
pub fn eject(device: &str) -> Result<(), String> {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = Command::new("diskutil");
        c.args(["eject", &device.replacen("/rdisk", "/disk", 1)]);
        c
    };
    #[cfg(target_os = "linux")]
    let mut command = {
        let mut c = Command::new("eject");
        c.arg(device);
        c
    };
    #[cfg(windows)]
    let mut command = {
        let letter: String = device.chars().filter(char::is_ascii_alphabetic).take(1).collect();
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-Command", &format!("(New-Object -comObject Shell.Application).Namespace(17).ParseName('{letter}:').InvokeVerb('Eject')")]);
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    let mut command = {
        let _ = device;
        return Err("Auf diesem System nicht unterstützt".into());
    };
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    {
        let out = command.output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

/// Ob die Datei oder der Ordner auf einer Audio-CD liegt (nur macOS kann das am Pfad erkennen).
pub fn on_cd(path: &std::path::Path) -> bool {
    path.ancestors().take(4).any(|p| volume_of_file(&p.join("x")).is_some())
}

/// Liegt die Datei auf einer eingehängten Audio-CD (macOS), dann deren Rohgerät und Inhaltsangabe.
pub fn volume_of_file(file: &std::path::Path) -> Option<(String, Toc)> {
    #[cfg(target_os = "macos")]
    {
        imp::volume_info(file.parent()?)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = file;
        None
    }
}

/// Liest `count` Audiosektoren ab `lba` in `buf` (mindestens `count * SECTOR` Bytes). Nicht unter macOS.
pub fn read_audio(device: &str, lba: u32, count: u32, buf: &mut [u8]) -> Result<(), String> {
    imp::read_audio(device, lba, count, buf)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn the_read_request_matches_the_kernel_header() {
        // 32 Bytes, _IOWR('d', 96, ...) – so steht es in IOKit/storage/IOCDMediaBSDClient.h
        assert_eq!(super::imp::DKIOCCDREAD, 0xC020_6460);
    }

    #[test]
    fn the_toc_comes_out_of_the_macos_plist() {
        let xml = r#"<plist><dict><key>Sessions</key><array><dict><key>Leadout Block</key><integer>26000</integer><key>Track Array</key><array><dict><key>Start Block</key><integer>0</integer></dict><dict><key>Start Block</key><integer>12000</integer></dict></array></dict></array></dict></plist>"#;
        let toc = super::imp::parse_toc_plist(xml.as_bytes()).unwrap();
        assert_eq!((toc.starts, toc.leadout), (vec![0, 11850], 25850));
    }
}
