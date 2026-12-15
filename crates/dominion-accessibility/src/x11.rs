//! Linux X11 transport: screen capture and *real* input injection.
//!
//! Input goes through the XTest extension (`xtest_fake_input`) only —
//! never `XSendEvent`/synthetic client messages, which applications are
//! free to ignore and which do not move the server pointer. XTest events
//! enter the server exactly like physical device input, so a click here
//! is indistinguishable from a hand on the mouse. Capture is core
//! protocol `GetImage` (ZPixmap) on the root window.
//!
//! This module is the shared Linux X11 layer: the window-tree
//! accessibility fallback ([`crate::linux_x11`]) and the desktop
//! coordinate backend in the main crate both drive the same connection
//! type, so there is exactly one XTest implementation to verify.
//!
//! Typing: characters are resolved through the server keyboard mapping
//! (keysym → keycode + shift level). A character with no keycode
//! (Korean syllables on a US layout, most symbols) is bound to a spare
//! unused keycode with `ChangeKeyboardMapping`, typed, and unbound
//! again — the xdotool technique — so arbitrary Unicode text reaches
//! the focused application as genuine key events.

#[path = "x11_keys.rs"]
mod keys;
use keys::{KEYSYM_SHIFT_L, KEYSYM_SHIFT_R};
pub use keys::{keysym_for_char, keysym_for_key_name, keysym_for_modifier};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, ConnectionExt as _, GetPropertyReply, ImageFormat, InputFocus,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

// XTest fake_input event types (core protocol event codes).
const EVENT_KEY_PRESS: u8 = 2;
const EVENT_KEY_RELEASE: u8 = 3;
const EVENT_BUTTON_PRESS: u8 = 4;
const EVENT_BUTTON_RELEASE: u8 = 5;
const EVENT_MOTION_NOTIFY: u8 = 6;

const KEYSYM_ALT_GR: u32 = 0xfe03; // ISO_Level3_Shift

/// How long a temporary keycode binding stays in place after typing so
/// the receiving application can process the key events (and its
/// MappingNotify) before the binding disappears. Without the settle,
/// an app that looks the keysym up when it dequeues the event can
/// find the keycode already unbound.
const REMAP_SETTLE_MS: u64 = 40;

pub struct X11 {
    conn: RustConnection,
    screen: usize,
    root: u32,
    width: u32,
    height: u32,
    min_keycode: u8,
    max_keycode: u8,
    keysyms_per_keycode: usize,
    /// Flat server keyboard mapping, `keysyms_per_keycode` per keycode
    /// starting at `min_keycode`. Loaded lazily, kept in step with any
    /// temporary remapping this connection performs.
    keyboard: Vec<u32>,
    /// Keycodes temporarily bound to a keysym by this connection,
    /// restored by [`X11::restore_remapped`].
    remapped: Vec<u8>,
}

impl X11 {
    /// Connect to the display named by `DISPLAY`. A missing or empty
    /// `DISPLAY` is an honest error, never a guessed `:0`.
    pub fn connect_from_env() -> Result<Self, String> {
        let display = std::env::var("DISPLAY").unwrap_or_default();
        if display.trim().is_empty() {
            return Err(
                "DISPLAY 환경변수가 없어 X11 화면에 연결할 수 없습니다. \
                 그래픽 세션(X11 또는 XWayland)에서 실행해야 합니다."
                    .to_string(),
            );
        }
        Self::connect(&display)
    }

    pub fn connect(display: &str) -> Result<Self, String> {
        let (conn, screen) = RustConnection::connect(Some(display))
            .map_err(|e| format!("X11 디스플레이 '{display}'에 연결할 수 없습니다: {e}"))?;
        let setup = conn.setup();
        let root_screen = setup
            .roots
            .get(screen)
            .ok_or_else(|| format!("X11 디스플레이 '{display}'에 화면이 없습니다."))?;
        let (root, width, height) = (
            root_screen.root,
            u32::from(root_screen.width_in_pixels),
            u32::from(root_screen.height_in_pixels),
        );
        let (min_keycode, max_keycode) = (setup.min_keycode, setup.max_keycode);
        let x11 = X11 {
            conn,
            screen,
            root,
            width,
            height,
            min_keycode,
            max_keycode,
            keysyms_per_keycode: 0,
            keyboard: Vec::new(),
            remapped: Vec::new(),
        };
        // Probe XTest now so a server without it fails at assembly,
        // not on the first click.
        x11.conn
            .xtest_get_version(2, 2)
            .map_err(|e| format!("XTest 확장을 쓸 수 없습니다: {e}"))?
            .reply()
            .map_err(|e| format!("XTest 확장이 응답하지 않습니다: {e}"))?;
        Ok(x11)
    }

    pub fn root(&self) -> u32 {
        self.root
    }

    pub fn screen_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Raw connection for the window-tree backend (properties, tree
    /// queries) — input still goes through this type's XTest methods.
    pub fn conn(&self) -> &RustConnection {
        &self.conn
    }

    pub fn flush(&self) -> Result<(), String> {
        self.conn
            .flush()
            .map_err(|e| format!("X11 요청 전송 실패: {e}"))
    }

    /// Round-trip so queued requests have reached the server (and any
    /// error they raised is surfaced by the reply wait).
    pub fn sync(&self) -> Result<(), String> {
        self.conn
            .get_input_focus()
            .map_err(|e| format!("X11 동기화 실패: {e}"))?
            .reply()
            .map_err(|e| format!("X11 동기화 실패: {e}"))?;
        Ok(())
    }

    pub fn atom(&self, name: &str) -> Result<Atom, String> {
        Ok(self
            .conn
            .intern_atom(false, name.as_bytes())
            .map_err(|e| format!("X11 atom '{name}' 조회 실패: {e}"))?
            .reply()
            .map_err(|e| format!("X11 atom '{name}' 조회 실패: {e}"))?
            .atom)
    }

    pub fn property(
        &self,
        window: u32,
        property: Atom,
        type_: Atom,
        long_length: u32,
    ) -> Result<GetPropertyReply, String> {
        self.conn
            .get_property(false, window, property, type_, 0, long_length)
            .map_err(|e| format!("X11 속성 조회 실패: {e}"))?
            .reply()
            .map_err(|e| format!("X11 속성 조회 실패: {e}"))
    }

    // ------------------------------------------------------------ input

    fn fake_input(&self, type_: u8, detail: u8, x: i16, y: i16) -> Result<(), String> {
        self.conn
            .xtest_fake_input(type_, detail, 0, self.root, x, y, 0)
            .map_err(|e| format!("XTest 입력 전송 실패: {e}"))?
            .check()
            .map_err(|e| format!("XTest 입력이 거부됐습니다: {e}"))
    }

    fn check_coords(&self, x: u32, y: u32) -> Result<(i16, i16), String> {
        if x >= self.width || y >= self.height {
            return Err(format!(
                "좌표 ({x}, {y})가 화면 범위({}x{}) 밖입니다.",
                self.width, self.height
            ));
        }
        Ok((x as i16, y as i16))
    }

    /// Absolute pointer motion through XTest (detail 0 = absolute).
    pub fn move_mouse(&self, x: u32, y: u32) -> Result<(), String> {
        let (x, y) = self.check_coords(x, y)?;
        self.fake_input(EVENT_MOTION_NOTIFY, 0, x, y)
    }

    /// Current pointer position on the root window.
    pub fn pointer_position(&self) -> Result<(i32, i32), String> {
        let reply = self
            .conn
            .query_pointer(self.root)
            .map_err(|e| format!("포인터 위치 조회 실패: {e}"))?
            .reply()
            .map_err(|e| format!("포인터 위치 조회 실패: {e}"))?;
        Ok((i32::from(reply.root_x), i32::from(reply.root_y)))
    }

    /// `button` is the X button number: 1 left, 2 middle, 3 right.
    pub fn click(&self, x: u32, y: u32, button: u8) -> Result<(), String> {
        let (x, y) = self.check_coords(x, y)?;
        self.fake_input(EVENT_MOTION_NOTIFY, 0, x, y)?;
        self.fake_input(EVENT_BUTTON_PRESS, button, x, y)?;
        self.fake_input(EVENT_BUTTON_RELEASE, button, x, y)
    }

    pub fn double_click(&self, x: u32, y: u32, button: u8) -> Result<(), String> {
        self.click(x, y, button)?;
        // Below every stock double-click threshold, above coalescing.
        std::thread::sleep(std::time::Duration::from_millis(60));
        self.click(x, y, button)
    }

    /// Vertical scroll in notch units; negative scrolls up. X11 wheel
    /// motion is buttons 4 (up) and 5 (down), one press/release pair
    /// per notch at the current pointer position.
    pub fn scroll(&self, delta: i32) -> Result<(), String> {
        if delta == 0 {
            return Ok(());
        }
        if delta.unsigned_abs() > 200 {
            return Err(format!("스크롤 양이 너무 큽니다: {delta} (최대 200)"));
        }
        let (px, py) = self.pointer_position()?;
        let (x, y) = (px as i16, py as i16);
        let button = if delta > 0 { 5 } else { 4 };
        for _ in 0..delta.unsigned_abs() {
            self.fake_input(EVENT_BUTTON_PRESS, button, x, y)?;
            self.fake_input(EVENT_BUTTON_RELEASE, button, x, y)?;
        }
        Ok(())
    }

    // --------------------------------------------------------- keyboard

    fn load_keyboard(&mut self) -> Result<(), String> {
        if !self.keyboard.is_empty() {
            return Ok(());
        }
        let count = self.max_keycode - self.min_keycode + 1;
        let reply = self
            .conn
            .get_keyboard_mapping(self.min_keycode, count)
            .map_err(|e| format!("키보드 매핑 조회 실패: {e}"))?
            .reply()
            .map_err(|e| format!("키보드 매핑 조회 실패: {e}"))?;
        self.keysyms_per_keycode = usize::from(reply.keysyms_per_keycode);
        self.keyboard = reply.keysyms;
        Ok(())
    }

    fn keysyms_of(&self, keycode: u8) -> &[u32] {
        let start = usize::from(keycode - self.min_keycode) * self.keysyms_per_keycode;
        let end = (start + self.keysyms_per_keycode).min(self.keyboard.len());
        self.keyboard.get(start..end).unwrap_or(&[])
    }

    /// Lowest shift level at which `keysym` is reachable, and its
    /// keycode. Levels above 3 need modifier combinations XTest
    /// typing does not model; those go through remapping instead.
    fn find_keysym(&self, keysym: u32) -> Option<(u8, usize)> {
        let mut best: Option<(u8, usize)> = None;
        for keycode in self.min_keycode..=self.max_keycode {
            for (level, &candidate) in self.keysyms_of(keycode).iter().enumerate() {
                if candidate == keysym && level <= 3 {
                    if best.is_none_or(|(_, best_level)| level < best_level) {
                        best = Some((keycode, level));
                    }
                    if level == 0 {
                        return best;
                    }
                }
            }
        }
        best
    }

    fn modifier_keycode(&self, keysym: u32) -> Option<u8> {
        self.find_keysym(keysym).map(|(keycode, _)| keycode)
    }

    fn key_event(&self, press: bool, keycode: u8) -> Result<(), String> {
        let (px, py) = self.pointer_position().unwrap_or((0, 0));
        self.fake_input(
            if press {
                EVENT_KEY_PRESS
            } else {
                EVENT_KEY_RELEASE
            },
            keycode,
            px as i16,
            py as i16,
        )
    }

    /// Press and release one keycode with the shift-level modifiers
    /// held around it. Modifiers are always released, even on error.
    fn tap_keycode(&mut self, keycode: u8, level: usize) -> Result<(), String> {
        self.load_keyboard()?;
        let mut held: Vec<u8> = Vec::new();
        let press_modifier = |x11: &Self, keysym: u32, held: &mut Vec<u8>| {
            if let Some(code) = x11.modifier_keycode(keysym) {
                x11.key_event(true, code)?;
                held.push(code);
            }
            Ok::<(), String>(())
        };
        let result = (|| {
            if level == 1 || level == 3 {
                let shift = if self.modifier_keycode(KEYSYM_SHIFT_L).is_some() {
                    KEYSYM_SHIFT_L
                } else {
                    KEYSYM_SHIFT_R
                };
                press_modifier(self, shift, &mut held)?;
            }
            if level == 2 || level == 3 {
                press_modifier(self, KEYSYM_ALT_GR, &mut held)?;
            }
            self.key_event(true, keycode)?;
            self.key_event(false, keycode)
        })();
        for code in held.iter().rev() {
            let _ = self.key_event(false, *code);
        }
        result
    }

    /// Bind `keysym` to a spare unused keycode and tap it. The
    /// binding stays until [`X11::restore_remapped`] so a run of
    /// unmapped characters does not churn the mapping per character.
    fn tap_remapped(&mut self, keysym: u32) -> Result<(), String> {
        self.load_keyboard()?;
        // Reuse an existing temporary binding for the same keysym.
        for &keycode in &self.remapped {
            if self.keysyms_of(keycode).first() == Some(&keysym) {
                return self.tap_keycode(keycode, 0);
            }
        }
        let spare = (self.min_keycode..=self.max_keycode)
            .rev()
            .find(|&keycode| {
                !self.remapped.contains(&keycode)
                    && self.keysyms_of(keycode).iter().all(|&k| k == 0)
            });
        let Some(spare) = spare else {
            // Every spare is bound: settle, unbind all, retry once.
            self.restore_remapped()?;
            return self.tap_remapped(keysym);
        };
        self.conn
            .change_keyboard_mapping(1, spare, 1, &[keysym])
            .map_err(|e| format!("임시 키 매핑 실패: {e}"))?
            .check()
            .map_err(|e| format!("임시 키 매핑이 거부됐습니다: {e}"))?;
        // Keep the cached mapping in step.
        let start = usize::from(spare - self.min_keycode) * self.keysyms_per_keycode;
        if let Some(slot) = self.keyboard.get_mut(start) {
            *slot = keysym;
        }
        self.remapped.push(spare);
        self.tap_keycode(spare, 0)
    }

    fn restore_remapped(&mut self) -> Result<(), String> {
        if self.remapped.is_empty() {
            return Ok(());
        }
        // Let the receiver dequeue the key events while the binding
        // still exists (see REMAP_SETTLE_MS).
        std::thread::sleep(std::time::Duration::from_millis(REMAP_SETTLE_MS));
        let bound = std::mem::take(&mut self.remapped);
        let mut result = Ok(());
        for keycode in bound {
            if let Err(error) = self
                .conn
                .change_keyboard_mapping(1, keycode, 1, &[0])
                .map_err(|e| format!("임시 키 매핑 해제 실패: {e}"))
                .and_then(|cookie| {
                    cookie
                        .check()
                        .map_err(|e| format!("임시 키 매핑 해제가 거부됐습니다: {e}"))
                })
            {
                result = Err(error);
            }
            let start = usize::from(keycode - self.min_keycode) * self.keysyms_per_keycode;
            if let Some(slot) = self.keyboard.get_mut(start) {
                *slot = 0;
            }
        }
        result
    }

    fn tap_keysym(&mut self, keysym: u32) -> Result<(), String> {
        self.load_keyboard()?;
        match self.find_keysym(keysym) {
            Some((keycode, level)) => self.tap_keycode(keycode, level),
            None => self.tap_remapped(keysym),
        }
    }

    /// Type text into the focused window as genuine key events.
    /// Control characters other than newline/tab are refused rather
    /// than silently dropped.
    pub fn type_text(&mut self, text: &str) -> Result<(), String> {
        let mut result = Ok(());
        for ch in text.chars() {
            if ch.is_control() && !matches!(ch, '\n' | '\r' | '\t') {
                result = Err(format!("타이핑할 수 없는 제어 문자입니다: U+{:04X}", ch as u32));
                break;
            }
            if let Err(error) = self.tap_keysym(keysym_for_char(ch)) {
                result = Err(error);
                break;
            }
        }
        let restored = self.restore_remapped();
        result.and(restored)
    }

    /// One named key (`Return`, `F5`, `a`, …) with modifiers held.
    /// Every name is resolved before any key goes down, so an unknown
    /// name never leaves a modifier stuck.
    pub fn press_key(&mut self, key: &str, modifiers: &[String]) -> Result<(), String> {
        let keysym = keysym_for_key_name(key)?;
        let modifier_keysyms: Vec<u32> = modifiers
            .iter()
            .map(|name| keysym_for_modifier(name))
            .collect::<Result<_, _>>()?;
        self.load_keyboard()?;
        let mut held: Vec<u8> = Vec::new();
        let result = (|| {
            for &modifier in &modifier_keysyms {
                let (keycode, _) = self.find_keysym(modifier).ok_or_else(|| {
                    format!("이 키보드 매핑에 수식자 키가 없습니다: {modifier:#x}")
                })?;
                self.key_event(true, keycode)?;
                held.push(keycode);
            }
            self.tap_keysym(keysym)
        })();
        for code in held.iter().rev() {
            let _ = self.key_event(false, *code);
        }
        let restored = self.restore_remapped();
        result.and(restored)
    }

    // ------------------------------------------------------------ focus

    /// Give `window` the input focus and raise it above siblings.
    pub fn focus_window(&self, window: u32) -> Result<(), String> {
        self.conn
            .set_input_focus(InputFocus::PARENT, window, 0u32)
            .map_err(|e| format!("입력 포커스 설정 실패: {e}"))?
            .check()
            .map_err(|e| format!("입력 포커스 설정이 거부됐습니다: {e}"))?;
        // Raise is best-effort: a window manager may restack anyway,
        // and focus (the part typing depends on) already succeeded.
        let _ = self.conn.configure_window(
            window,
            &x11rb::protocol::xproto::ConfigureWindowAux::new()
                .stack_mode(x11rb::protocol::xproto::StackMode::ABOVE),
        );
        self.flush()
    }

    pub fn focused_window(&self) -> Result<u32, String> {
        Ok(self
            .conn
            .get_input_focus()
            .map_err(|e| format!("포커스 조회 실패: {e}"))?
            .reply()
            .map_err(|e| format!("포커스 조회 실패: {e}"))?
            .focus)
    }

    // ---------------------------------------------------------- capture

    /// Whole root window as RGBA8, top row first.
    pub fn capture_rgba(&self) -> Result<(u32, u32, Vec<u8>), String> {
        let reply = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.root,
                0,
                0,
                self.width as u16,
                self.height as u16,
                !0u32,
            )
            .map_err(|e| format!("화면 캡처 요청 실패: {e}"))?
            .reply()
            .map_err(|e| format!("화면 캡처 실패: {e}"))?;
        let setup = self.conn.setup();
        let screen = &setup.roots[self.screen];
        let visual = screen
            .allowed_depths
            .iter()
            .flat_map(|depth| depth.visuals.iter())
            .find(|visual| visual.visual_id == screen.root_visual)
            .ok_or("루트 비주얼 정보를 찾지 못했습니다.")?;
        let format = setup
            .pixmap_formats
            .iter()
            .find(|format| format.depth == reply.depth)
            .ok_or("픽셀 형식을 찾지 못했습니다.")?;
        let bits_per_pixel = usize::from(format.bits_per_pixel);
        if bits_per_pixel == 0 || bits_per_pixel % 8 != 0 {
            return Err(format!(
                "지원하지 않는 픽셀 깊이입니다: {}bpp",
                format.bits_per_pixel
            ));
        }
        let bytes_per_pixel = bits_per_pixel / 8;
        let pad_bits = usize::from(format.scanline_pad).max(8);
        let stride = ((self.width as usize * bits_per_pixel).div_ceil(pad_bits) * pad_bits) / 8;
        if reply.data.len() < stride * self.height as usize {
            return Err(format!(
                "캡처 데이터가 짧습니다: {}바이트 (기대 {}바이트)",
                reply.data.len(),
                stride * self.height as usize
            ));
        }
        let lsb_first = setup.image_byte_order == x11rb::protocol::xproto::ImageOrder::LSB_FIRST;
        let channel = |pixel: u32, mask: u32| -> u8 {
            if mask == 0 {
                return 0;
            }
            let shift = mask.trailing_zeros();
            let max = mask >> shift;
            let value = (pixel & mask) >> shift;
            (value * 255 / max) as u8
        };
        let mut rgba = Vec::with_capacity((self.width * self.height * 4) as usize);
        for y in 0..self.height as usize {
            let row = &reply.data[y * stride..y * stride + self.width as usize * bytes_per_pixel];
            for x in 0..self.width as usize {
                let bytes = &row[x * bytes_per_pixel..(x + 1) * bytes_per_pixel];
                let mut pixel = 0u32;
                if lsb_first {
                    for (i, &byte) in bytes.iter().enumerate() {
                        pixel |= u32::from(byte) << (8 * i);
                    }
                } else {
                    for &byte in bytes {
                        pixel = (pixel << 8) | u32::from(byte);
                    }
                }
                rgba.push(channel(pixel, visual.red_mask));
                rgba.push(channel(pixel, visual.green_mask));
                rgba.push(channel(pixel, visual.blue_mask));
                rgba.push(255);
            }
        }
        Ok((self.width, self.height, rgba))
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        // Never leave temporary bindings behind on the server.
        let _ = self.restore_remapped();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_display_is_an_honest_error() {
        // connect("") must fail rather than fall back to some default.
        assert!(X11::connect("").is_err());
    }
}
