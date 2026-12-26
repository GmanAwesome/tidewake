//! Timestamped PNG snapshots of the live framebuffer, matching `tidewake/screenshot.py`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Folder that holds F2 shots. Sibling of `skies/`, same place as `settings.json`.
/// When `TIDEWAKE_DATA` is set, shots live in `TIDEWAKE_DATA/snapshots`.
pub fn snapshots_dir() -> PathBuf {
    snapshots_dir_for(std::env::var_os("TIDEWAKE_DATA"))
}

fn snapshots_dir_for(data: Option<std::ffi::OsString>) -> PathBuf {
    match data {
        Some(root) => PathBuf::from(root).join("snapshots"),
        None => PathBuf::from("snapshots"),
    }
}

/// `tidewake-YYYYMMDD-HHMMSS.png` in local time, as Python `strftime` writes it.
pub fn shot_name() -> String {
    let (y, mo, d, h, mi, s) = local_civil();
    format!("tidewake-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}.png")
}

/// Write tightly packed RGBA8 (row 0 at the top) as a PNG.
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    let expect = (width as usize).saturating_mul(height as usize).saturating_mul(4);
    if rgba.len() < expect {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "framebuffer is short"));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let png = png_rgba(width, height, &rgba[..expect]);
    let mut f = fs::File::create(path)?;
    f.write_all(&png)?;
    Ok(())
}

fn png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(((width * 4 + 1) * height) as usize);
    let stride = (width * 4) as usize;
    for y in 0..height as usize {
        raw.push(0); // filter None
        let row = y * stride;
        raw.extend_from_slice(&rgba[row..row + stride]);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib_store(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc_src = Vec::with_capacity(4 + data.len());
    crc_src.extend_from_slice(tag);
    crc_src.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_src).to_be_bytes());
}

/// zlib wrapper around uncompressed deflate stored blocks. Valid PNG, no extra crate.
fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16 + data.len() / 65535 * 5);
    out.extend_from_slice(&[0x78, 0x01]);
    let mut rest = data;
    if rest.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xff, 0xff]);
    }
    while !rest.is_empty() {
        let n = rest.len().min(65535);
        let last = n == rest.len();
        out.push(if last { 0x01 } else { 0x00 });
        out.extend_from_slice(&(n as u16).to_le_bytes());
        out.extend_from_slice(&(!(n as u16)).to_le_bytes());
        out.extend_from_slice(&rest[..n]);
        rest = &rest[n..];
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn local_civil() -> (i32, u32, u32, u32, u32, u32) {
    #[cfg(unix)]
    {
        unix_local()
    }
    #[cfg(windows)]
    {
        windows_local()
    }
    #[cfg(not(any(unix, windows)))]
    {
        utc_civil()
    }
}

#[cfg(unix)]
fn unix_local() -> (i32, u32, u32, u32, u32, u32) {
    #[repr(C)]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: i64,
        tm_zone: *const i8,
    }
    extern "C" {
        fn localtime_r(time: *const i64, result: *mut Tm) -> *mut Tm;
    }
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let mut tm = Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 1,
        tm_mon: 0,
        tm_year: 70,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    let ok = unsafe { localtime_r(&secs, &mut tm) };
    if ok.is_null() {
        return utc_civil();
    }
    (
        tm.tm_year + 1900,
        (tm.tm_mon + 1) as u32,
        tm.tm_mday as u32,
        tm.tm_hour as u32,
        tm.tm_min as u32,
        tm.tm_sec as u32,
    )
}

#[cfg(windows)]
fn windows_local() -> (i32, u32, u32, u32, u32, u32) {
    #[repr(C)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    extern "system" {
        fn GetLocalTime(lp: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin {
        year: 1970,
        month: 1,
        day_of_week: 0,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
        millis: 0,
    };
    unsafe { GetLocalTime(&mut st) };
    (st.year as i32, st.month as u32, st.day as u32, st.hour as u32, st.minute as u32, st.second as u32)
}

fn utc_civil() -> (i32, u32, u32, u32, u32, u32) {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = (secs / 86400) as i64;
    let tod = (secs % 86400) as u32;
    let (y, m, d) = civil_from_days(days);
    (y, m, d, tod / 3600, (tod % 3600) / 60, tod % 60)
}

/// Howard Hinnant's civil-from-days, Unix epoch.
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_starts_with_the_signature_and_ihdr() {
        let px = [255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        let png = png_rgba(2, 2, &px);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..20], &2u32.to_be_bytes());
        assert_eq!(&png[20..24], &2u32.to_be_bytes());
        assert!(png.windows(4).any(|w| w == b"IDAT"));
        assert!(png.windows(4).any(|w| w == b"IEND"));
    }

    #[test]
    fn shot_name_matches_the_python_pattern() {
        let name = shot_name();
        assert!(name.starts_with("tidewake-"));
        assert!(name.ends_with(".png"));
        assert_eq!(name.len(), "tidewake-YYYYMMDD-HHMMSS.png".len());
    }

    #[test]
    fn snapshots_follow_tidewake_data_without_climbing_out() {
        let nested = snapshots_dir_for(Some(std::ffi::OsString::from("/tmp/tidewake-data")));
        assert_eq!(nested, PathBuf::from("/tmp/tidewake-data/snapshots"));
        assert_eq!(snapshots_dir_for(None), PathBuf::from("snapshots"));
    }
}
