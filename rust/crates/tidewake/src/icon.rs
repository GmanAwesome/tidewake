//! Runtime window icon decoded from the embedded 256 px PNG.

use std::io::Cursor;

use winit::window::Icon;

/// 256×256 RGBA PNG used for the live window / taskbar button.
pub const WINDOW_ICON_PNG: &[u8] = include_bytes!("../windows/tidewake.png");

/// Decode the window icon PNG into tightly packed RGBA8.
pub fn decode_png_rgba(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().map_err(|err| err.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|err| err.to_string())?;
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(info.width as usize * info.height as usize * 4);
            for px in raw.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        other => return Err(format!("unsupported PNG color type {other:?}")),
    };
    Ok((rgba, info.width, info.height))
}

/// Build a winit icon, or `None` after logging if the PNG cannot be decoded.
pub fn load_window_icon() -> Option<Icon> {
    match decode_png_rgba(WINDOW_ICON_PNG) {
        Ok((rgba, width, height)) => match Icon::from_rgba(rgba, width, height) {
            Ok(icon) => Some(icon),
            Err(err) => {
                log::warn!("window icon rejected: {err}");
                None
            }
        },
        Err(err) => {
            log::warn!("window icon PNG failed to decode: {err}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Multi-size Windows resource icon (also embedded in Tidewake.exe).
    const WINDOWS_ICO: &[u8] = include_bytes!("../windows/tidewake.ico");

    /// Sizes listed in an .ico directory, in file order. 0 in the header means 256.
    fn ico_sizes(bytes: &[u8]) -> Result<Vec<u32>, String> {
        if bytes.len() < 6 {
            return Err("ico is truncated".into());
        }
        let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
        let kind = u16::from_le_bytes([bytes[2], bytes[3]]);
        let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
        if reserved != 0 || kind != 1 {
            return Err("not an icon resource".into());
        }
        if bytes.len() < 6 + count * 16 {
            return Err("ico directory is truncated".into());
        }
        let mut sizes = Vec::with_capacity(count);
        for i in 0..count {
            let entry = 6 + i * 16;
            let w = bytes[entry] as u32;
            let h = bytes[entry + 1] as u32;
            let width = if w == 0 { 256 } else { w };
            let height = if h == 0 { 256 } else { h };
            if width != height {
                return Err(format!("ico entry {i} is {width}x{height}"));
            }
            sizes.push(width);
        }
        Ok(sizes)
    }

    #[test]
    fn runtime_icon_png_decodes_to_256_rgba() {
        let (rgba, width, height) = decode_png_rgba(WINDOW_ICON_PNG).expect("window icon PNG");
        assert_eq!((width, height), (256, 256));
        assert_eq!(rgba.len(), 256 * 256 * 4);
        // Transparent corners, opaque centre of the prism.
        assert_eq!(rgba[3], 0);
        let mid = ((128 * 256 + 128) * 4) as usize;
        assert!(rgba[mid + 3] > 200, "icon centre should be opaque");
    }

    #[test]
    fn windows_ico_lists_the_seven_taskbar_sizes() {
        let sizes = ico_sizes(WINDOWS_ICO).expect("tidewake.ico");
        assert_eq!(sizes, vec![16, 24, 32, 48, 64, 128, 256]);
    }
}
