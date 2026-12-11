//! Screen capture through Win32 GDI — the screenshot half of the Windows
//! desktop backend. BitBlt from the desktop DC is the classic, dependency-free
//! path; the raw RGBA buffer is encoded to PNG so the model receives the same
//! `data:image/png;base64,…` shape the attachment pipeline already uses.

use std::mem::size_of;

const SRCCOPY: u32 = 0x00CC0020;
const BI_RGB: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy)]
struct BitmapInfo {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_ppels_per_meter: u32,
    bi_y_ppels_per_meter: u32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[link(name = "user32")]
extern "system" {
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetDC(hwnd: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn ReleaseDC(hwnd: *mut std::ffi::c_void, hdc: *mut std::ffi::c_void) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn DeleteDC(hdc: *mut std::ffi::c_void) -> i32;
    fn CreateCompatibleBitmap(
        hdc: *mut std::ffi::c_void,
        width: i32,
        height: i32,
    ) -> *mut std::ffi::c_void;
    fn DeleteObject(ho: *mut std::ffi::c_void) -> i32;
    fn SelectObject(hdc: *mut std::ffi::c_void, ho: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn BitBlt(
        hdc_dest: *mut std::ffi::c_void,
        x_dest: i32,
        y_dest: i32,
        width: i32,
        height: i32,
        hdc_src: *mut std::ffi::c_void,
        x_src: i32,
        y_src: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        hdc: *mut std::ffi::c_void,
        bitmap: *mut std::ffi::c_void,
        start_scan: u32,
        num_scan_lines: u32,
        bits: *mut std::ffi::c_void,
        bitmap_info: *mut BitmapInfo,
        color_space: u32,
    ) -> i32;
}

// System metrics indices for the virtual desktop bounds.
const SM_XVIRTUALSCREEN: i32 = 76;
const SM_YVIRTUALSCREEN: i32 = 77;
const SM_CXVIRTUALSCREEN: i32 = 78;
const SM_CYVIRTUALSCREEN: i32 = 79;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;

/// Virtual desktop bounds in physical pixels. Multi-monitor setups report the
/// union, so the agent sees (and may act within) the whole desktop area.
pub fn virtual_desktop() -> (u32, u32, i32, i32) {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if w > 0 && h > 0 {
            (w as u32, h as u32, x, y)
        } else {
            // Single-monitor fallback.
            let w = GetSystemMetrics(SM_CXSCREEN);
            let h = GetSystemMetrics(SM_CYSCREEN);
            (w.max(1) as u32, h.max(1) as u32, 0, 0)
        }
    }
}

/// Collects encoded bytes in memory so the PNG writer never needs an
/// `into_inner` accessor (png 0.18 owns its writer without exposing it).
struct VecWriter(Vec<u8>);

impl std::io::Write for VecWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Capture the virtual desktop and return a PNG data URL.
pub fn capture_png_data_url() -> Result<(u32, u32, String), String> {
    let (width, height, offset_x, offset_y) = virtual_desktop();
    unsafe {
        let desktop = GetDC(std::ptr::null_mut());
        if desktop.is_null() {
            return Err("화면 DC를 가져오지 못했습니다.".into());
        }
        let memory = CreateCompatibleDC(desktop);
        let bitmap = if memory.is_null() {
            ReleaseDC(std::ptr::null_mut(), desktop);
            return Err("메모리 DC를 만들 수 없습니다.".into());
        } else {
            CreateCompatibleBitmap(desktop, width as i32, height as i32)
        };
        if bitmap.is_null() {
            DeleteDC(memory);
            ReleaseDC(std::ptr::null_mut(), desktop);
            return Err("호환 비트맵을 만들 수 없습니다.".into());
        }
        let original = SelectObject(memory, bitmap);
        let blit_ok = BitBlt(
            memory,
            0,
            0,
            width as i32,
            height as i32,
            desktop,
            offset_x.max(0),
            offset_y.max(0),
            SRCCOPY,
        ) != 0;
        if !blit_ok {
            SelectObject(memory, original);
            DeleteObject(bitmap);
            DeleteDC(memory);
            ReleaseDC(std::ptr::null_mut(), desktop);
            return Err("화면 복사(BitBlt) 실패.".into());
        }
        let mut info = BitmapInfo {
            bi_size: size_of::<BitmapInfo>() as u32,
            bi_width: width as i32,
            bi_height: -(height as i32),
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: BI_RGB,
            bi_size_image: 0,
            bi_x_ppels_per_meter: 0,
            bi_y_ppels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let bytes = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            memory,
            bitmap,
            0,
            height,
            bytes.as_ptr() as *mut std::ffi::c_void,
            &mut info,
            0,
        );
        // Cleanup happens before any encoding so a slow encoder can never
        // hold GDI handles open.
        SelectObject(memory, original);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), desktop);
        if lines == 0 {
            return Err("비트맵 픽셀을 읽지 못했습니다.".into());
        }
        let mut collector = VecWriter(Vec::new());
        let mut encoder = png::Encoder::new(&mut collector, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|error| {
            format!("PNG 인코더를 만들 수 없습니다: {error}")
        })?;
        writer
            .write_image_data(&bytes)
            .map_err(|error| format!("PNG 인코딩 실패: {error}"))?;
        writer.finish().map_err(|_| "PNG 기록 마무리 실패".to_string())?;
        let png = collector.0;
        use base64::Engine;
        let data_url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        Ok((width, height, data_url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_desktop_reports_positive_bounds() {
        let (width, height, _, _) = virtual_desktop();
        assert!(width >= 640, "화면 너비가 너무 작음: {width}");
        assert!(height >= 480, "화면 높이가 너무 작음: {height}");
    }

    #[test]
    fn capture_produces_a_valid_png_data_url() {
        let (width, height, data_url) = capture_png_data_url().expect("스크린샷 실패");
        assert!(width >= 640 && height >= 480);
        assert!(data_url.starts_with("data:image/png;base64,"));
        let encoded = &data_url["data:image/png;base64,".len()..];
        let bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            encoded,
        )
        .expect("base64 디코딩 실패");
        // PNG magic number.
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }
}
