use image::imageops::FilterType;
use std::ffi::c_void;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, CreateBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, GetDC, GetStockObject, LineTo, MoveToEx, ReleaseDC, RoundRect,
    SelectObject, SetBkMode, SetDIBits, SetTextColor, AC_SRC_ALPHA, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOCLIP,
    DT_SINGLELINE, DT_VCENTER, HBITMAP, HDC, NULL_BRUSH, PS_SOLID, TRANSPARENT,
};

pub const EMBEDDED_LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");
pub const EMBEDDED_XROSS_PNG: &[u8] = include_bytes!("../assets/xross_btn.png");

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: u32,
    pub header_bg: u32,
    pub panel_bg: u32,
    pub border: u32,
    pub border_soft: u32,
    pub fg: u32,
    pub fg_muted: u32,
    pub title_fg: u32,
    pub accent_left: u32,      // Verde manzana (#84CC16)
    pub accent_left_soft: u32, // Verde manzana suave para bordes/hover (#A3E635)
    pub accent_right: u32,     // Morado vibrante (#A855F7)
    pub accent_purple: u32,    // Morado profundo (#7C3AED)
    pub accent_purple_hov: u32,
    pub capsule_bg: u32,
    pub capsule_hover: u32,
    pub capsule_border: u32,
    pub capsule_border_left: u32,
    pub capsule_border_right: u32,
    pub track_bg: u32,
    pub thumb_fill: u32,
    pub thumb_border: u32,
    pub arrow: u32,
    pub wine: u32,
    pub wine_hover: u32,
    pub btn_sec_bg: u32,
    pub btn_sec_hover: u32,
}

pub const PALETTE: Palette = Palette {
    bg: rgb(0x0D, 0x06, 0x1A),                   // Negro violáceo profundo
    header_bg: rgb(0x16, 0x0A, 0x2B),            // Cabecera morado-negro más rica
    panel_bg: rgb(0x18, 0x0C, 0x2E),             // Superficie morado oscuro intenso
    border: rgb(0x8B, 0x2C, 0xF5),               // Borde morado intenso
    border_soft: rgb(0x4E, 0x22, 0x8A),          // Separadores morados vivos
    fg: rgb(0xF5, 0xF0, 0xFF),                   // Blanco lavanda
    fg_muted: rgb(0xB3, 0x99, 0xDB),             // Lavanda suave
    title_fg: rgb(0xC7, 0x7D, 0xFF),             // Morado brillante para títulos/acentos
    accent_left: rgb(0x84, 0xCC, 0x16),          // Verde manzana original
    accent_left_soft: rgb(0xA3, 0xE6, 0x35),     // Verde manzana claro
    accent_right: rgb(0x9D, 0x2A, 0xFF),         // Morado eléctrico intenso
    accent_purple: rgb(0x8B, 0x2C, 0xF5),        // Morado principal vibrante
    accent_purple_hov: rgb(0x74, 0x1D, 0xD8),    // Morado hover profundo
    capsule_bg: rgb(0x1F, 0x10, 0x3B),           // Cápsula morado oscuro intenso
    capsule_hover: rgb(0x32, 0x18, 0x61),        // Cápsula hover brillante
    capsule_border: rgb(0x93, 0x33, 0xEA),       // Borde cápsula morado intenso
    capsule_border_left: rgb(0x65, 0xA3, 0x0D),  // Borde cápsula verde manzana
    capsule_border_right: rgb(0xA8, 0x2C, 0xFF), // Borde cápsula morado eléctrico
    track_bg: rgb(0x28, 0x14, 0x4A),             // Pista deslizador morado profundo
    thumb_fill: rgb(0x15, 0x0A, 0x29),           // Perilla oscura
    thumb_border: rgb(0xE9, 0xD5, 0xFF),         // Borde perilla lavanda claro
    arrow: rgb(0xC7, 0x7D, 0xFF),                // Flecha cápsula brillante
    wine: rgb(0x6E, 0x14, 0x33),                 // Vino para cerrar/mudo
    wine_hover: rgb(0x99, 0x1B, 0x45),
    btn_sec_bg: rgb(0x2A, 0x16, 0x4C),
    btn_sec_hover: rgb(0x3C, 0x1F, 0x6B),
};

pub struct LoadedBitmap {
    pub hbm: HBITMAP,
    pub width: i32,
    pub height: i32,
}

impl Drop for LoadedBitmap {
    fn drop(&mut self) {
        if !self.hbm.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.hbm);
            }
        }
    }
}

fn remove_dark_bg(img: image::DynamicImage, threshold: u8) -> image::RgbaImage {
    let mut rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return rgba;
    }

    let total_alpha: u64 = rgba.pixels().map(|p| p.0[3] as u64).sum();
    let mean_alpha = total_alpha / ((w as u64) * (h as u64));

    if mean_alpha >= 240 {
        let len = (w * h) as usize;
        let mut mask = vec![false; len];
        for y in 0..h {
            for x in 0..w {
                let p = rgba.get_pixel(x, y).0;
                if p[0] < threshold && p[1] < threshold && p[2] < threshold {
                    mask[(y * w + x) as usize] = true;
                }
            }
        }

        let mut visited = vec![false; len];
        let mut stack: Vec<(u32, u32)> = Vec::new();
        for x in 0..w {
            if mask[x as usize] {
                stack.push((x, 0));
            }
            if mask[((h - 1) * w + x) as usize] {
                stack.push((x, h - 1));
            }
        }
        for y in 0..h {
            if mask[(y * w) as usize] {
                stack.push((0, y));
            }
            if mask[(y * w + (w - 1)) as usize] {
                stack.push((w - 1, y));
            }
        }

        while let Some((x, y)) = stack.pop() {
            let idx = (y * w + x) as usize;
            if visited[idx] || !mask[idx] {
                continue;
            }
            visited[idx] = true;
            if x > 0 {
                stack.push((x - 1, y));
            }
            if x + 1 < w {
                stack.push((x + 1, y));
            }
            if y > 0 {
                stack.push((x, y - 1));
            }
            if y + 1 < h {
                stack.push((x, y + 1));
            }
        }

        for y in 0..h {
            for x in 0..w {
                if visited[(y * w + x) as usize] {
                    rgba.get_pixel_mut(x, y).0[3] = 0;
                }
            }
        }
    }

    // Crop to non-transparent bounding box
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    for y in 0..h {
        for x in 0..w {
            if rgba.get_pixel(x, y).0[3] > 0 {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if !found {
        return rgba;
    }

    image::imageops::crop_imm(&rgba, min_x, min_y, max_x - min_x + 1, max_y - min_y + 1).to_image()
}

pub fn load_embedded_bitmap_height(
    bytes: &[u8],
    target_h: u32,
    dark_threshold: u8,
) -> Option<LoadedBitmap> {
    let img = image::load_from_memory(bytes).ok()?;
    let cleaned = remove_dark_bg(img, dark_threshold);
    let (cw, ch) = cleaned.dimensions();
    if cw == 0 || ch == 0 {
        return None;
    }
    let ratio = target_h as f32 / ch as f32;
    let target_w = ((cw as f32 * ratio).round() as u32).max(1);
    let resized = image::DynamicImage::ImageRgba8(cleaned)
        .resize_exact(target_w, target_h, FilterType::Lanczos3)
        .to_rgba8();

    rgba_to_premul_hbitmap(&resized)
}

fn rgba_to_premul_hbitmap(rgba: &image::RgbaImage) -> Option<LoadedBitmap> {
    let (rw, rh) = rgba.dimensions();
    let mut bgra = Vec::with_capacity((rw * rh * 4) as usize);
    for px in rgba.pixels() {
        let [r, g, b, a] = px.0;
        let af = a as f32 / 255.0;
        bgra.push(((b as f32) * af).round().min(255.0) as u8);
        bgra.push(((g as f32) * af).round().min(255.0) as u8);
        bgra.push(((r as f32) * af).round().min(255.0) as u8);
        bgra.push(a);
    }

    unsafe {
        let hbm = CreateBitmap(rw as i32, rh as i32, 1, 32, None);
        if hbm.is_invalid() {
            return None;
        }
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: rw as i32,
            biHeight: -(rh as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let hdc = GetDC(None);
        SetDIBits(
            hdc,
            hbm,
            0,
            rh,
            bgra.as_ptr() as *const c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = ReleaseDC(None, hdc);
        Some(LoadedBitmap {
            hbm,
            width: rw as i32,
            height: rh as i32,
        })
    }
}

pub unsafe fn draw_bitmap_alpha(hdc: HDC, bmp: &LoadedBitmap, x: i32, y: i32) {
    let mem_dc = CreateCompatibleDC(hdc);
    if mem_dc.is_invalid() {
        return;
    }
    let old_bm = SelectObject(mem_dc, bmp.hbm);
    let bf = BLENDFUNCTION {
        BlendOp: 0,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let _ = AlphaBlend(
        hdc,
        x,
        y,
        bmp.width,
        bmp.height,
        mem_dc,
        0,
        0,
        bmp.width,
        bmp.height,
        bf,
    );
    let _ = SelectObject(mem_dc, old_bm);
    let _ = DeleteDC(mem_dc);
}

pub unsafe fn draw_rounded_box(
    hdc: HDC,
    r: RECT,
    radius: i32,
    fill: Option<u32>,
    border: u32,
    border_width: i32,
) {
    let pen = CreatePen(PS_SOLID, border_width, COLORREF(border));
    let old_pen = SelectObject(hdc, pen);

    let (brush, owns_brush) = match fill {
        Some(col) => (CreateSolidBrush(COLORREF(col)), true),
        None => (
            windows::Win32::Graphics::Gdi::HBRUSH(GetStockObject(NULL_BRUSH).0),
            false,
        ),
    };
    let old_brush = SelectObject(hdc, brush);

    let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);

    let _ = SelectObject(hdc, old_brush);
    if owns_brush {
        let _ = DeleteObject(brush);
    }
    let _ = SelectObject(hdc, old_pen);
    let _ = DeleteObject(pen);
}

pub unsafe fn draw_selector_capsule(
    hdc: HDC,
    r: RECT,
    value_text: &str,
    hovered: bool,
    border_col: u32,
    arrow_col: u32,
) {
    let h = r.bottom - r.top;
    let fill = if hovered {
        PALETTE.capsule_hover
    } else {
        PALETTE.capsule_bg
    };
    // Full pill radius for delicate capsule look
    let radius = h.max(12);
    draw_rounded_box(hdc, r, radius, Some(fill), border_col, 1);

    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(PALETTE.fg));
    let mut tr = RECT {
        left: r.left + 12,
        top: r.top,
        right: r.right - 22,
        bottom: r.bottom,
    };
    let mut w_val: Vec<u16> = value_text.encode_utf16().collect();
    let _ = DrawTextW(
        hdc,
        &mut w_val,
        &mut tr,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let ax = r.right - 12;
    let ay = r.top + (h / 2) - 1;
    let pen = CreatePen(PS_SOLID, 2, COLORREF(arrow_col));
    let old_p = SelectObject(hdc, pen);
    let _ = MoveToEx(hdc, ax - 3, ay - 1, None);
    let _ = LineTo(hdc, ax, ay + 2);
    let _ = LineTo(hdc, ax + 3, ay - 1);
    let _ = SelectObject(hdc, old_p);
    let _ = DeleteObject(pen);
}

pub unsafe fn draw_pill_button(
    hdc: HDC,
    r: RECT,
    text: &str,
    fill_col: u32,
    border_col: u32,
    text_col: u32,
) {
    let radius = (r.bottom - r.top).max(12);
    draw_rounded_box(hdc, r, radius, Some(fill_col), border_col, 1);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(text_col));
    let mut tr = r;
    let mut w_txt: Vec<u16> = text.encode_utf16().collect();
    let _ = DrawTextW(
        hdc,
        &mut w_txt,
        &mut tr,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
    );
}
