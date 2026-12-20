use gpui::{Hsla, Rgba, rgb, rgba};

pub fn bg_app() -> Rgba {
    rgb(0x18191e)
}

pub fn bg_panel() -> Rgba {
    rgb(0x20222a)
}

pub fn bg_elevated() -> Rgba {
    rgb(0x292c36)
}

pub fn bg_hover() -> Rgba {
    rgb(0x323644)
}

pub fn border_subtle() -> Rgba {
    rgb(0x333746)
}

pub fn text_primary() -> Rgba {
    rgb(0xebedf5)
}

pub fn text_muted() -> Rgba {
    rgb(0x949ab0)
}

pub fn accent() -> Rgba {
    rgb(0xd97757) // Warm terracotta craft accent
}

pub fn accent_soft() -> Rgba {
    rgba(0xd9775733)
}

pub fn status_owned() -> Rgba {
    rgb(0x4caf7d)
}

pub fn status_low() -> Rgba {
    rgb(0xe5a84b)
}

pub fn status_missing() -> Rgba {
    rgb(0xe05d67)
}

pub fn rgb_bytes_to_hsla(c: [u8; 3]) -> Hsla {
    let hex = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32);
    rgb(hex).into()
}

pub fn rgb_bytes_alpha_to_hsla(c: [u8; 3], a: f32) -> Hsla {
    let mut h: Hsla = rgb_bytes_to_hsla(c);
    h.a = a;
    h
}

/// Returns dark or light contrasting color for symbols drawn on top of `c`.
pub fn contrasting_symbol_color(c: [u8; 3]) -> Hsla {
    let lum = 0.299 * (c[0] as f32) + 0.587 * (c[1] as f32) + 0.114 * (c[2] as f32);
    if lum > 140.0 {
        rgb(0x141418).into()
    } else {
        rgb(0xf8f8fc).into()
    }
}
