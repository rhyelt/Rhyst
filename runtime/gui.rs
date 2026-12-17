// gui.rhl: a window with a software-rendered canvas, drawing, input, layout and widgets.
// Everything is drawn here into a buffer of 0xRRGGBB pixels. The backends at the bottom only
// open a window, report input and put the buffer on screen.
use super::*;
use alloc::collections::BTreeMap;
#[path = "font.rs"]
mod font;
#[path = "png.rs"]
mod png;

/// How things are drawn. Changed with theme:
struct Look {
    fonts: Vec<(String, font::Font)>,
    font: Option<usize>, // None is the built-in pixel font
    text_size: i64,
    text_color: u32,
    background: u32,
    hover: u32,
    pressed: u32,
    field: u32,
    border: u32,
    border_width: i64,
    radius: i64,
    accent: u32,
    track: u32,
    opacity: i64,
    shadow: i64,
    padding: i64,
    gap: i64,
}
impl Look {
    fn reset(&mut self) {
        (self.font, self.text_size, self.text_color) = (None, 16, 0x212121);
        (self.background, self.hover, self.pressed, self.field) = (0xe8e8e8, 0xd6d6d6, 0xbdbdbd, 0xffffff);
        (self.border, self.border_width, self.radius) = (0x757575, 1, 0);
        (self.accent, self.track, self.opacity, self.shadow) = (0x1e88e5, 0xd6d6d6, 100, 0);
        (self.padding, self.gap) = (16, 10);
    }
    fn width(&mut self, t: &str, size: i64) -> i64 {
        let Some(f) = self.font else { return text_width(t, size) };
        let f = &mut self.fonts[f].1;
        let size = size.clamp(4, 512);
        t.split('\n').map(|l| (l.chars().map(|ch| f.glyph(ch, size).advance).sum::<i64>() + 63) / 64).max().unwrap_or(0)
    }
    fn height(&self, size: i64) -> i64 {
        match self.font { None => 7 * scale(size), Some(f) => self.fonts[f].1.height(size.clamp(4, 512)) }
    }
    fn line_height(&self, size: i64) -> i64 {
        match self.font { None => 10 * scale(size), Some(_) => self.height(size) }
    }
    fn block_height(&self, t: &str, size: i64) -> i64 {
        self.height(size) + t.matches('\n').count() as i64 * self.line_height(size)
    }
    /// Breaks text into lines that fit in `room` pixels, between words where possible.
    fn wrap(&mut self, t: &str, room: i64) -> String {
        let size = self.text_size;
        let mut out = String::new();
        for (n, para) in t.split('\n').enumerate() {
            if n > 0 { out.push('\n') }
            let mut used = 0;
            for word in para.split_inclusive(' ') {
                let wide = self.width(word.trim_end(), size);
                if used > 0 && used + wide > room { out.push('\n'); used = 0 }
                if wide <= room { out.push_str(word); used += self.width(word, size); continue }
                for ch in word.chars() {
                    let cw = self.width(ch.encode_utf8(&mut [0; 4]), size);
                    if used > 0 && used + cw > room { out.push('\n'); used = 0 }
                    out.push(ch);
                    used += cw;
                }
            }
        }
        out
    }
}
static mut LOOK: Option<Look> = None;
unsafe fn look() -> &'static mut Look {
    LOOK.get_or_insert_with(|| {
        let mut l = Look { fonts: Vec::new(), font: None, text_size: 0, text_color: 0, background: 0, hover: 0, pressed: 0, field: 0, border: 0, border_width: 0, radius: 0, accent: 0, track: 0, opacity: 0, shadow: 0, padding: 0, gap: 0 };
        l.reset();
        l
    })
}
unsafe fn theme(c: &Ctx, a: &[V]) {
    let l = look();
    let Some(&v) = a.first() else { return l.reset() };
    if kind(v) == STR {
        l.reset();
        match st(c, v) {
            "light" => {}
            "dark" => {
                (l.text_color, l.background, l.hover, l.pressed, l.field) = (0xeeeeee, 0x3a3a3a, 0x4a4a4a, 0x2a2a2a, 0x2b2b2b);
                (l.border, l.radius, l.accent, l.track) = (0x5a5a5a, 6, 0x64b5f6, 0x555555);
            }
            t => c.err(&format!("there is no theme called '{}'. The themes are light and dark", t)),
        }
        return
    }
    if kind(v) != MAP { wrong(c, v, format!("theme: takes a map like {{radius: 8}} or a name like \"dark\", got {}", type_name(v))) }
    for (k, x) in items(w(v, 0)).iter().zip(items(w(v, 1))) {
        let x = *x;
        match text(*k).as_str() {
            "font" => {
                let name = text(x);
                l.font = if name == "default" { None } else if let Some(i) = l.fonts.iter().position(|f| f.0 == name) { Some(i) } else {
                    match font::load(&name) {
                        Ok(f) => { l.fonts.push((name, f)); Some(l.fonts.len() - 1) }
                        Err(e) => c.err(&e),
                    }
                };
            }
            "text_size" => l.text_size = num(c, x).clamp(4, 512),
            "text_color" => l.text_color = color(c, x),
            "background" => l.background = color(c, x),
            "hover" => l.hover = color(c, x),
            "pressed" => l.pressed = color(c, x),
            "field" => l.field = color(c, x),
            "border" => l.border = color(c, x),
            "border_width" => l.border_width = num(c, x).clamp(0, 256),
            "radius" => l.radius = num(c, x).clamp(0, 16384),
            "accent" => l.accent = color(c, x),
            "track" => l.track = color(c, x),
            "opacity" => l.opacity = num(c, x).clamp(0, 100),
            "shadow" => l.shadow = num(c, x).clamp(0, 128),
            "padding" => l.padding = num(c, x).clamp(0, 1024),
            "gap" => l.gap = num(c, x).clamp(0, 1024),
            key => c.err(&format!("theme: has no setting called '{}'. The settings are font, text_size, text_color, background, hover, pressed, field, border, border_width, radius, accent, track, opacity, shadow, padding, gap", key)),
        }
    }
}
/// Whether a point, in eighths of a pixel, is inside a rectangle with rounded corners.
fn in_rounded(px: i64, py: i64, x: i64, y: i64, w: i64, h: i64, r: i64) -> bool {
    if w <= 0 || h <= 0 || px < x * 8 || py < y * 8 || px >= (x + w) * 8 || py >= (y + h) * 8 { return false }
    let r = r.min(w / 2).min(h / 2);
    let (dx, dy) = (px - px.clamp((x + r) * 8, (x + w - r) * 8), py - py.clamp((y + r) * 8, (y + h - r) * 8));
    dx * dx + dy * dy <= r * r * 64
}

/// What the keyboard did, in order. Keys carry their modifiers, like "ctrl+shift+left".
enum Event { Char(char), Key(String) }
#[derive(Default)]
struct Input {
    events: Vec<Event>,
    mouse: (i64, i64),
    down: [bool; 3],
    clicked: [bool; 3],
    scroll: i64,
    held: Vec<String>,
    pressed: Vec<String>,
    typed: String,
    closed: bool,
    resized: Option<(i64, i64)>,
}
/// An open row: or column:
struct Layout { row: bool, x: i64, y: i64, w: i64, along: i64, across: i64 }
/// An open scroll_area:
struct Area { id: (i64, i64), x: i64, y: i64, w: i64, h: i64, clip: [i64; 4], off: (i64, i64), bottom: i64 }
/// An open dropdown list.
struct Popup { id: (i64, i64), x: i64, y: i64, w: i64, row: i64, options: Vec<String>, chosen: Option<String> }
/// The caret and selection of the text box that has the keyboard, counted in characters.
#[derive(Default)]
struct Edit { caret: usize, anchor: usize, scroll: i64, selecting: bool, follow: bool }
struct Animation { from: i64, to: i64, start: i64 }

struct Gui {
    w: i64,
    h: i64,
    px: Vec<u32>,
    /// The color of the last fill:, which new space gets when the window grows.
    paper: u32,
    opacity: i64,
    /// Added to every coordinate drawn, and the screen rectangle that drawing is limited to.
    off: (i64, i64),
    clip: [i64; 4],
    /// The lowest point drawn to, which is how a scroll area knows how tall its content is.
    bottom: i64,
    input: Input,
    back: Option<backend::Window>, // None when running headless
    next_frame: i64,
    opened: i64,
    last_frame: i64,
    delta: i64,
    /// The text box that has the keyboard, and the slider being dragged, by position.
    focus: Option<(i64, i64)>,
    edit: Edit,
    /// What was copied, for a program running without a real window.
    copied: String,
    /// Where the next menu: goes in the menu bar.
    menu_x: i64,
    drag: Option<(i64, i64)>,
    layouts: Vec<Layout>,
    areas: Vec<Area>,
    scrolls: BTreeMap<(i64, i64), i64>,
    popup: Option<Popup>,
    tip: Option<String>,
    last: [i64; 4],
    animations: BTreeMap<String, Animation>,
    timers: BTreeMap<i64, i64>,
    pictures: BTreeMap<String, png::Picture>,
}
static mut GUIS: Vec<Option<Gui>> = Vec::new();
/// The window that drawing and input go to.
static mut CURRENT: usize = 0;

unsafe fn gui(c: &Ctx) -> &'static mut Gui {
    match GUIS.get_mut(CURRENT).and_then(|g| g.as_mut()) {
        Some(g) => { g.opacity = look().opacity; g }
        None => c.err("there is no window yet. Open one first, like  window: \"My app\", 640, 480"),
    }
}
unsafe fn which(c: &Ctx, a: &[V]) -> usize {
    let Some(v) = a.first() else { return CURRENT };
    let n = num(c, *v);
    if n < 1 || n as usize > GUIS.len() { c.err(&format!("there is no window number {}. window: gives back the number of the window it opens", n)) }
    n as usize - 1
}
unsafe fn num(c: &Ctx, v: V) -> i64 {
    let Some((m, sc)) = as_num(v) else { wrong(c, v, format!("expected a number, got {}", type_name(v))) };
    let p = 10i128.pow(sc.min(36));
    let n = (m + if m < 0 { -p / 2 } else { p / 2 }) / p;
    n.clamp(-1_000_000, 1_000_000) as i64
}
unsafe fn truth(v: V) -> bool { !matches!(v, FALSE | NONE | 1) }
unsafe fn color(c: &Ctx, v: V) -> u32 {
    let t = st(c, v);
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 {
            if let Ok(n) = u32::from_str_radix(hex, 16) { return n }
        }
    }
    match t {
        "black" => 0x000000, "white" => 0xffffff, "red" => 0xe53935, "green" => 0x43a047, "blue" => 0x1e88e5,
        "yellow" => 0xfdd835, "orange" => 0xfb8c00, "purple" => 0x8e24aa, "pink" => 0xec407a, "brown" => 0x795548,
        "cyan" => 0x00bcd4, "magenta" => 0xd500f9, "gray" | "grey" => 0x9e9e9e,
        "light_gray" | "light_grey" => 0xe0e0e0, "dark_gray" | "dark_grey" => 0x424242,
        _ => c.err(&format!("'{}' is not a color. Use a hex color like \"#ff8800\", or black, white, red, green, blue, yellow, orange, purple, pink, brown, cyan, magenta, gray, light_gray, dark_gray", t)),
    }
}

impl Gui {
    /// `cover` goes from 0 (nothing) to 256 (solid).
    fn blend(&mut self, x: i64, y: i64, color: u32, cover: u32) {
        let cover = cover * self.opacity as u32 / 100;
        let (x, y) = (x + self.off.0, y + self.off.1);
        if x < self.clip[0] || y < self.clip[1] || x >= self.clip[2] || y >= self.clip[3] || cover == 0 { return }
        let p = &mut self.px[(y * self.w + x) as usize];
        if cover >= 256 { *p = color; return }
        let mix = |s: u32| (((color >> s & 255) * cover + (*p >> s & 255) * (256 - cover)) / 256) << s;
        *p = mix(16) | mix(8) | mix(0);
    }
    fn rect(&mut self, x: i64, y: i64, w: i64, h: i64, color: u32) {
        if h > 0 { self.bottom = self.bottom.max(y + h) }
        let (ox, oy) = self.off;
        for row in (y + oy).max(self.clip[1])..(y + oy + h).min(self.clip[3]) {
            let (a, b) = ((x + ox).max(self.clip[0]), (x + ox + w).min(self.clip[2]));
            if a >= b { continue }
            if self.opacity == 100 { self.px[(row * self.w + a) as usize..(row * self.w + b) as usize].fill(color) }
            else { for col in a..b { self.blend(col - ox, row - oy, color, 256) } }
        }
    }
    fn rounded(&mut self, x: i64, y: i64, w: i64, h: i64, r: i64, color: u32) {
        let r = r.min(w / 2).min(h / 2);
        if r <= 0 { return self.rect(x, y, w, h, color) }
        self.rect(x, y + r, w, h - 2 * r, color);
        for top in [y, y + h - r] {
            self.rect(x + r, top, w - 2 * r, r, color);
            for left in [x, x + w - r] {
                self.shape(left, top, left + r - 1, top + r - 1, color, |px, py| in_rounded(px, py, x, y, w, h, r));
            }
        }
    }
    fn border(&mut self, x: i64, y: i64, w: i64, h: i64, r: i64, t: i64, color: u32) {
        if t <= 0 || w <= 0 || h <= 0 { return }
        let inside = |px: i64, py: i64| in_rounded(px, py, x, y, w, h, r) && !in_rounded(px, py, x + t, y + t, w - 2 * t, h - 2 * t, (r - t).max(0));
        let band = r.max(t).min((h + 1) / 2);
        let side = t.min((w + 1) / 2);
        self.shape(x, y, x + w - 1, y + band - 1, color, inside);
        self.shape(x, (y + h - band).max(y + band), x + w - 1, y + h - 1, color, inside);
        self.shape(x, y + band, x + side - 1, y + h - band - 1, color, inside);
        self.shape((x + w - side).max(x + side), y + band, x + w - 1, y + h - band - 1, color, inside);
    }
    fn shadow(&mut self, x: i64, y: i64, w: i64, h: i64, r: i64, size: i64) {
        let before = self.opacity;
        for i in (1..=size).rev() {
            self.opacity = (before * 14 * (size - i + 1) / size).max(100) / 100;
            self.rounded(x - i / 2, y - i / 2 + (size + 2) / 3, w + i, h + i, r + i / 2, 0x000000);
        }
        self.opacity = before;
    }
    /// The body of a widget: shadow, fill, then border.
    fn panel(&mut self, l: &Look, x: i64, y: i64, w: i64, h: i64, r: i64, fill: u32, border: u32) {
        if l.shadow > 0 { self.shadow(x, y, w, h, r, l.shadow) }
        let t = l.border_width;
        self.rounded(x + t, y + t, w - 2 * t, h - 2 * t, (r - t).max(0), fill);
        self.border(x, y, w, h, r, t, border);
    }
    /// Fills the pixels in a box for which `inside` holds, smoothing edges with 4x4 samples.
    /// `inside` takes coordinates in eighths of a pixel.
    fn shape(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: u32, inside: impl Fn(i64, i64) -> bool) {
        if y1 >= y0 { self.bottom = self.bottom.max(y1 + 1) }
        let (ox, oy) = self.off;
        for y in y0.max(self.clip[1] - oy)..=y1.min(self.clip[3] - oy - 1) {
            for x in x0.max(self.clip[0] - ox)..=x1.min(self.clip[2] - ox - 1) {
                let mut n = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        n += inside(x * 8 + sx * 2 + 1, y * 8 + sy * 2 + 1) as u32;
                    }
                }
                self.blend(x, y, color, n * 16);
            }
        }
    }
    fn circle(&mut self, cx: i64, cy: i64, r: i64, color: u32) {
        let (ox, oy, rr) = (cx * 8 + 4, cy * 8 + 4, (r * 8) * (r * 8));
        self.shape(cx - r, cy - r, cx + r, cy + r, color, |x, y| (x - ox) * (x - ox) + (y - oy) * (y - oy) <= rr);
    }
    fn line(&mut self, a: (i64, i64), b: (i64, i64), thick: i64, color: u32) {
        let (ax, ay, bx, by) = (a.0 * 8 + 4, a.1 * 8 + 4, b.0 * 8 + 4, b.1 * 8 + 4);
        let (dx, dy) = ((bx - ax) as i128, (by - ay) as i128);
        let len = dx * dx + dy * dy;
        let r = (thick.max(1) * 4) as i128;
        let pad = thick / 2 + 1;
        self.shape(a.0.min(b.0) - pad, a.1.min(b.1) - pad, a.0.max(b.0) + pad, a.1.max(b.1) + pad, color, |x, y| {
            let (px, py) = ((x - ax) as i128, (y - ay) as i128);
            let t = (px * dx + py * dy).clamp(0, len);
            if len == 0 { return px * px + py * py <= r * r }
            let (ex, ey) = (px * len - dx * t, py * len - dy * t);
            ex * ex + ey * ey <= r * r * len * len
        });
    }
    fn triangle(&mut self, p: [(i64, i64); 3], color: u32) {
        let q = p.map(|(x, y)| (x * 8 + 4, y * 8 + 4));
        let side = |a: (i64, i64), b: (i64, i64), x: i64, y: i64| (b.0 - a.0) as i128 * (y - a.1) as i128 - (b.1 - a.1) as i128 * (x - a.0) as i128;
        let xs = p.map(|v| v.0);
        let ys = p.map(|v| v.1);
        self.shape(*xs.iter().min().unwrap(), *ys.iter().min().unwrap(), *xs.iter().max().unwrap(), *ys.iter().max().unwrap(), color, |x, y| {
            let (u, v, w) = (side(q[0], q[1], x, y), side(q[1], q[2], x, y), side(q[2], q[0], x, y));
            (u >= 0 && v >= 0 && w >= 0) || (u <= 0 && v <= 0 && w <= 0)
        });
    }
    fn text(&mut self, l: &mut Look, x: i64, y: i64, t: &str, color: u32, size: i64) {
        self.bottom = self.bottom.max(y + l.block_height(t, size));
        if let Some(f) = l.font {
            let f = &mut l.fonts[f].1;
            let size = size.clamp(4, 512);
            let (mut pen, mut top) = (x * 64, y);
            for ch in t.chars() {
                if ch == '\n' { pen = x * 64; top += f.height(size); continue }
                let g = f.glyph(ch, size);
                for row in 0..g.h {
                    for col in 0..g.w {
                        let a = g.cover[(row * g.w + col) as usize] as u32;
                        if a > 0 { self.blend(pen / 64 + g.left + col, top + g.top + row, color, a + a / 255) }
                    }
                }
                pen += g.advance;
            }
            return
        }
        let s = scale(size);
        let (mut cx, mut cy) = (x, y);
        for ch in t.chars() {
            if ch == '\n' { cx = x; cy += 10 * s; continue }
            let glyph = match ch as u32 {
                n @ 32..=126 => FONT[n as usize - 32],
                _ => [0x7f, 0x41, 0x41, 0x41, 0x7f],
            };
            for (col, bits) in glyph.iter().enumerate() {
                for row in 0..8 {
                    if bits >> row & 1 == 1 { self.rect(cx + col as i64 * s, cy + row * s, s, s, color) }
                }
            }
            cx += 6 * s;
        }
    }
    fn over(&self, x: i64, y: i64, w: i64, h: i64) -> bool {
        let (mx, my) = self.input.mouse;
        if mx < self.clip[0] || my < self.clip[1] || mx >= self.clip[2] || my >= self.clip[3] { return false }
        let (mx, my) = (mx - self.off.0, my - self.off.1);
        mx >= x && my >= y && mx < x + w && my < y + h
    }
    fn take_click(&mut self, x: i64, y: i64, w: i64, h: i64) -> bool {
        let hit = self.input.clicked[0] && self.over(x, y, w, h);
        if hit { self.input.clicked[0] = false }
        hit
    }
    /// Where the next widget goes in the open row: or column:, given the size it would like.
    /// In a column, a widget that `stretches` is as wide as the column.
    fn slot(&mut self, c: &Ctx, l: &Look, w: i64, h: i64, stretches: bool) -> [i64; 4] {
        let Some(lay) = self.layouts.last_mut() else { unsafe { c.err("to leave out the position of something, start a column: or a row: first") } };
        let step = if lay.along > 0 { l.gap } else { 0 };
        let r = if lay.row {
            let r = [lay.x + lay.along + step, lay.y, w, h];
            lay.along += step + w;
            lay.across = lay.across.max(h);
            r
        } else {
            let w = if stretches { lay.w } else { w };
            let r = [lay.x, lay.y + lay.along + step, w, h];
            lay.along += step + h;
            lay.across = lay.across.max(w);
            r
        };
        self.last = r;
        r
    }
    /// What goes on top of everything else: an open dropdown list and a tooltip.
    fn overlays(&mut self, l: &mut Look) {
        let saved = (self.off, self.clip, self.opacity);
        (self.off, self.clip, self.opacity) = ((0, 0), [0, 0, self.w, self.h], 100);
        if let Some(p) = self.popup.take() {
            if p.chosen.is_none() {
                let h = p.row * p.options.len() as i64;
                self.rounded(p.x, p.y, p.w, h, l.radius.min(8), l.field);
                for (i, o) in p.options.iter().enumerate() {
                    let y = p.y + i as i64 * p.row;
                    if o == "-" { self.rect(p.x + 8, y + p.row / 2, p.w - 16, 1, l.track); continue }
                    if self.over(p.x, y, p.w, p.row) { self.rounded(p.x, y, p.w, p.row, l.radius.min(8), l.hover) }
                    let th = l.height(l.text_size);
                    self.text(l, p.x + 10, y + (p.row - th) / 2, o, l.text_color, l.text_size);
                }
                self.border(p.x, p.y, p.w, h, l.radius.min(8), 1, l.border);
            }
            self.popup = Some(p);
        }
        if let Some(t) = self.tip.take() {
            let (tw, th) = (l.width(&t, l.text_size) + 16, l.block_height(&t, l.text_size) + 12);
            let x = (self.input.mouse.0 + 14).min(self.w - tw).max(0);
            let y = (self.input.mouse.1 + 20).min(self.h - th).max(0);
            self.rounded(x, y, tw, th, l.radius.min(6), 0x2b2b2b);
            self.text(l, x + 8, y + 6, &t, 0xffffff, l.text_size);
        }
        (self.off, self.clip, self.opacity) = saved;
    }
    fn show(&mut self, l: &mut Look) {
        let clean = if self.popup.is_some() || self.tip.is_some() { Some(self.px.clone()) } else { None };
        let bottom = self.bottom;
        self.overlays(l);
        self.bottom = bottom;
        if let Some(back) = self.back.as_mut() { unsafe { back.present(&self.px, self.w, self.h) } }
        if let Some(px) = clean { self.px = px }
    }
    fn resize(&mut self, w: i64, h: i64) {
        let (w, h) = (w.clamp(1, 16384), h.clamp(1, 16384));
        if (w, h) == (self.w, self.h) { return }
        let mut px = alloc::vec![self.paper; (w * h) as usize];
        for y in 0..h.min(self.h) {
            let n = w.min(self.w) as usize;
            px[(y * w) as usize..][..n].copy_from_slice(&self.px[(y * self.w) as usize..][..n]);
        }
        (self.w, self.h, self.px, self.clip) = (w, h, px, [0, 0, w, h]);
    }
    unsafe fn frame(&mut self, l: &mut Look, pace: bool) {
        self.menu_x = 0;
        let showing = self.back.is_some() && !self.input.closed;
        if showing { self.show(l) }
        self.tip = None;
        (self.off, self.clip) = ((0, 0), [0, 0, self.w, self.h]);
        self.layouts.clear();
        self.areas.clear();
        let i = &mut self.input;
        i.clicked = [false; 3];
        i.scroll = 0;
        i.pressed.clear();
        i.typed.clear();
        i.events.clear();
        if !i.down[0] { self.drag = None; self.edit.selecting = false }
        if showing {
            if let Some(back) = self.back.as_mut() { back.poll(&mut self.input) }
            if let Some((w, h)) = self.input.resized.take() { self.resize(w, h) }
            // About 60 frames a second.
            let now = now_ns();
            if pace && self.next_frame > now {
                let wait = [0i64, (self.next_frame - now).min(50_000_000)];
                sys(35, wait.as_ptr() as usize, 0, 0, 0, 0, 0);
            }
            self.next_frame = now_ns().max(self.next_frame) + 16_600_000;
        }
        let now = now_ns();
        self.delta = (now - self.last_frame) / 1_000_000;
        self.last_frame = now;
        // While a dropdown list is open, a click belongs to it and to nothing underneath.
        if self.input.clicked[0] {
            if let Some(p) = self.popup.as_mut() {
                let (mx, my) = self.input.mouse;
                if mx >= p.x && mx < p.x + p.w && my >= p.y && my < p.y + p.row * p.options.len() as i64 {
                    let picked = &p.options[((my - p.y) / p.row) as usize];
                    if picked != "-" { p.chosen = Some(picked.clone()) }
                } else {
                    self.popup = None;
                }
                self.input.clicked[0] = false;
            }
        }
    }
    unsafe fn copy(&mut self, t: &str) {
        match self.back.as_mut() { Some(b) => b.copy(t), None => self.copied = String::from(t) }
    }
    unsafe fn paste(&mut self) -> String {
        match self.back.as_mut() { Some(b) => b.paste(), None => self.copied.clone() }
    }
    /// A text box, or with `area` a text area. Draws it and returns the text after this frame's editing.
    unsafe fn editor(&mut self, l: &mut Look, r: [i64; 4], value: String, area: bool) -> String {
        let [x, y, w, h] = r;
        let size = l.text_size;
        let (th, lh) = (l.height(size), l.line_height(size));
        let pad = 6 + (l.radius.min(h / 2) / 3);
        let room = (w - 2 * pad - 4).max(1);
        let (tx, ty) = (x + pad, if area { y + 7 } else { y + (h - th) / 2 });
        let fit = ((h - 12) / lh.max(1)).max(1);
        let id = (x, y);
        let mut t: Vec<char> = value.chars().collect();
        let width = |l: &mut Look, t: &[char]| l.width(&t.iter().collect::<String>(), size);
        // The start and end of each line as shown.
        let lines = |l: &mut Look, t: &[char]| -> Vec<(usize, usize)> {
            if !area { return alloc::vec![(0, t.len())] }
            let mut out = Vec::new();
            let (mut start, mut used, mut space, mut i) = (0, 0, None, 0);
            while i < t.len() {
                if t[i] == '\n' { out.push((start, i)); i += 1; (start, used, space) = (i, 0, None); continue }
                let cw = width(l, &t[i..i + 1]);
                if used + cw > room && i > start && t[i] != ' ' {
                    let cut = space.unwrap_or(i);
                    out.push((start, cut));
                    (start, used, space) = (cut, width(l, &t[cut..i]), None);
                    continue
                }
                used += cw;
                if t[i] == ' ' { space = Some(i + 1) }
                i += 1;
            }
            out.push((start, t.len()));
            out
        };
        let line_of = |rows: &[(usize, usize)], at: usize| rows.iter().rposition(|row| row.0 <= at).unwrap_or(0);
        let nearest = |l: &mut Look, t: &[char], row: (usize, usize), px: i64| -> usize {
            let mut before = 0;
            for i in row.0..row.1 {
                let after = width(l, &t[row.0..i + 1]);
                if px < (before + after) / 2 { return i }
                before = after;
            }
            row.1
        };
        let at_mouse = |g: &Gui, l: &mut Look, t: &[char], rows: &[(usize, usize)], scroll: i64| {
            let (mx, my) = (g.input.mouse.0 - g.off.0 - tx, g.input.mouse.1 - g.off.1 - ty);
            let row = if area { (scroll + my.div_euclid(lh.max(1))).clamp(0, rows.len() as i64 - 1) as usize } else { 0 };
            nearest(l, t, rows[row], if area { mx } else { mx + scroll })
        };
        if self.input.clicked[0] {
            if self.over(x, y, w, h) {
                if self.focus != Some(id) { self.focus = Some(id); self.edit = Edit::default() }
                let rows = lines(l, &t);
                let at = at_mouse(self, l, &t, &rows, self.edit.scroll);
                self.edit.caret = at;
                if !self.input.held.iter().any(|k| k == "shift") { self.edit.anchor = at }
                (self.edit.selecting, self.edit.follow) = (true, true);
                self.input.clicked[0] = false;
            } else if self.focus == Some(id) { self.focus = None }
        }
        let focused = self.focus == Some(id);
        if focused {
            self.edit.caret = self.edit.caret.min(t.len());
            self.edit.anchor = self.edit.anchor.min(t.len());
            if self.edit.selecting && self.input.down[0] {
                let rows = lines(l, &t);
                let at = at_mouse(self, l, &t, &rows, self.edit.scroll);
                if at != self.edit.caret { self.edit.caret = at; self.edit.follow = true }
            }
            let events = core::mem::take(&mut self.input.events);
            for e in &events {
                self.edit.follow = true;
                let (mut a, mut b) = (self.edit.caret.min(self.edit.anchor), self.edit.caret.max(self.edit.anchor));
                let mut insert: Option<String> = None;
                match e {
                    Event::Char(ch) => if !ch.is_control() { insert = Some(ch.to_string()) },
                    Event::Key(k) => {
                        let shift = k.contains("shift+");
                        let ctrl = k.contains("ctrl+");
                        let name = k.rsplit('+').next().unwrap_or("");
                        let rows = lines(l, &t);
                        let caret = self.edit.caret;
                        let row = line_of(&rows, caret);
                        let to = match name {
                            "left" => Some(if a != b && !shift { a } else { caret.saturating_sub(1) }),
                            "right" => Some(if a != b && !shift { b } else { (caret + 1).min(t.len()) }),
                            "home" => Some(rows[row].0),
                            "end" => Some(rows[row].1),
                            "up" | "down" if area => {
                                let target = if name == "up" { row.saturating_sub(1) } else { (row + 1).min(rows.len() - 1) };
                                let px = width(l, &t[rows[row].0..caret]);
                                Some(nearest(l, &t, rows[target], px))
                            }
                            _ => None,
                        };
                        if let Some(to) = to {
                            self.edit.caret = to;
                            if !shift { self.edit.anchor = to }
                            continue
                        }
                        match name {
                            "a" if ctrl => { self.edit.anchor = 0; self.edit.caret = t.len() }
                            "c" | "x" if ctrl && a != b => {
                                let cut: String = t[a..b].iter().collect();
                                self.copy(&cut);
                                if name == "x" { insert = Some(String::new()) }
                            }
                            "v" if ctrl => {
                                let p = self.paste().replace('\r', "");
                                if !p.is_empty() { insert = Some(if area { p } else { p.replace('\n', " ") }) }
                            }
                            "enter" if area => insert = Some(String::from("\n")),
                            "backspace" => {
                                if a == b { a = a.saturating_sub(1) }
                                if a != b { insert = Some(String::new()) }
                            }
                            "delete" => {
                                if a == b { b = (b + 1).min(t.len()) }
                                if a != b { insert = Some(String::new()) }
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(new) = insert {
                    let new: Vec<char> = new.chars().collect();
                    let n = new.len();
                    t.splice(a..b, new);
                    self.edit.caret = a + n;
                    self.edit.anchor = a + n;
                }
            }
            self.input.events = events;
        }
        let rows = lines(l, &t);
        let caret = if focused { self.edit.caret } else { 0 };
        let row = line_of(&rows, caret);
        let mut scroll = 0;
        if focused {
            scroll = self.edit.scroll;
            if area {
                if self.over(x, y, w, h) && self.input.scroll != 0 { scroll -= self.input.scroll; self.input.scroll = 0 }
                if self.edit.follow { scroll = scroll.clamp(row as i64 - fit + 1, row as i64) }
                scroll = scroll.clamp(0, (rows.len() as i64 - fit).max(0));
            } else {
                let cx = width(l, &t[..caret]);
                scroll = scroll.clamp((cx - room).max(0), cx);
            }
            self.edit.scroll = scroll;
            self.edit.follow = false;
        }
        self.panel(l, x, y, w, h, l.radius, l.field, if focused { l.accent } else { l.border });
        let saved = (self.clip, self.bottom);
        let (ox, oy) = self.off;
        self.clip = [saved.0[0].max(tx + ox), saved.0[1].max(y + 2 + oy), saved.0[2].min(tx + room + 4 + ox), saved.0[3].min(y + h - 2 + oy)];
        if self.clip[0] < self.clip[2] && self.clip[1] < self.clip[3] {
            let (first, count, shift) = if area { (scroll as usize, fit as usize + 1, 0) } else { (0, 1, scroll) };
            for (n, line) in rows.iter().enumerate().skip(first).take(count) {
                let top = ty + (n - first) as i64 * lh;
                if focused {
                    let (a, b) = (caret.min(self.edit.anchor).max(line.0), caret.max(self.edit.anchor).min(line.1));
                    if a < b {
                        let (l0, l1) = (width(l, &t[line.0..a]), width(l, &t[line.0..b]));
                        let before = self.opacity;
                        self.opacity = 30;
                        self.rect(tx - shift + l0, top - 2, l1 - l0, th + 4, l.accent);
                        self.opacity = before;
                    }
                }
                let shown: String = t[line.0..line.1].iter().collect();
                self.text(l, tx - shift, top, &shown, l.text_color, size);
                if focused && n == row {
                    let cx = width(l, &t[line.0..caret.clamp(line.0, line.1)]);
                    self.rect(tx - shift + cx, top - 2, 2, th + 4, l.accent);
                }
            }
        }
        (self.clip, self.bottom) = (saved.0, saved.1.max(y + h));
        t.into_iter().collect()
    }
    /// A window-sized chooser for a file (0), a place to save (1) or a folder (2). Empty text if cancelled.
    unsafe fn picker(&mut self, l: &mut Look, mode: usize, start: String) -> String {
        if self.back.is_none() { return String::new() }
        let saved = (self.off, self.clip, self.opacity);
        let behind = self.px.clone();
        self.popup = None;
        self.tip = None;
        self.input.clicked = [false; 3];
        let mut folder = start;
        let mut name = String::new();
        let mut scroll = 0i64;
        let mut listed: Option<Vec<(String, bool)>> = None;
        let mut answer: Option<String> = None;
        let join = |folder: &str, n: &str| if folder == "." { String::from(n) } else { format!("{}/{}", folder.trim_end_matches('/'), n) };
        while answer.is_none() && !self.input.closed {
            if listed.is_none() {
                let mut all: Vec<(String, bool)> = entries(&folder, true).unwrap_or_default().into_iter()
                    .map(|n| { let dir = is_folder(&join(&folder, &n)); (n, dir) })
                    .filter(|e| e.1 || mode != 2).collect();
                all.sort_by(|a, b| (!a.1, a.0.to_lowercase()).cmp(&(!b.1, b.0.to_lowercase())));
                all.insert(0, (String::from(".."), true));
                listed = Some(all);
                scroll = 0;
            }
            (self.off, self.clip, self.opacity) = ((0, 0), [0, 0, self.w, self.h], 100);
            let (x, y, w, h) = (8, 8, self.w - 16, self.h - 16);
            let th = l.height(l.text_size);
            let row = th + 12;
            self.rect(0, 0, self.w, self.h, l.field);
            self.border(x, y, w, h, l.radius, 1, l.border);
            let heading = ["Open a file", "Save as", "Choose a folder"][mode];
            self.text(l, x + 14, y + 12, heading, l.text_color, l.text_size);
            let place = if folder == "." { String::from("this folder") } else { folder.clone() };
            self.text(l, x + 14, y + 16 + row, &place, l.accent, l.text_size);
            let top = y + 16 + 2 * row;
            let bottom = y + h - 54 - if mode == 1 { row + 14 } else { 0 };
            let list = listed.as_ref().unwrap();
            scroll = (scroll - self.input.scroll * 2).clamp(0, (list.len() as i64 - (bottom - top) / row).max(0));
            let mut enter: Option<String> = None;
            self.clip = [x + 1, top.max(0), x + w - 1, bottom.min(self.h)];
            for (n, (entry, dir)) in list.iter().enumerate().skip(scroll as usize) {
                let ry = top + (n as i64 - scroll) * row;
                if ry >= bottom { break }
                if !dir && *entry == name { self.rect(x + 8, ry, w - 16, row, l.pressed) }
                else if self.over(x + 8, ry, w - 16, row) { self.rect(x + 8, ry, w - 16, row, l.hover) }
                let shown = if *dir { format!("{}/", entry) } else { entry.clone() };
                self.text(l, x + 18, ry + 6, &shown, l.text_color, l.text_size);
                if self.take_click(x + 8, ry, w - 16, row) {
                    if *dir { enter = Some(entry.clone()) } else { name = entry.clone() }
                }
            }
            self.clip = [0, 0, self.w, self.h];
            if mode == 1 {
                for e in &self.input.events {
                    match e {
                        Event::Char(ch) if !ch.is_control() && !matches!(ch, '/' | '\\') => name.push(*ch),
                        Event::Key(k) if k == "backspace" => { name.pop(); }
                        _ => {}
                    }
                }
                self.text(l, x + 14, bottom + 14, "Name:", l.text_color, l.text_size);
                let fx = x + 24 + l.width("Name:", l.text_size);
                self.rounded(fx, bottom + 6, x + w - fx - 14, row + 4, l.radius.min(8), l.background);
                let shown = format!("{}|", name);
                self.text(l, fx + 8, bottom + 14, &shown, l.text_color, l.text_size);
            }
            let ok = ["Open", "Save", "Choose"][mode];
            for (n, label) in [ok, "Cancel"].iter().enumerate() {
                let (bw, by) = (110.min((w - 30) / 2), y + h - 44);
                let bx = x + w - (2 - n as i64) * (bw + 10);
                self.rounded(bx, by, bw, 34, l.radius, if self.over(bx, by, bw, 34) { l.hover } else { l.background });
                self.border(bx, by, bw, 34, l.radius, 1, l.border);
                let tw = l.width(label, l.text_size);
                self.text(l, bx + (bw - tw) / 2, by + (34 - th) / 2, label, l.text_color, l.text_size);
                if self.take_click(bx, by, bw, 34) {
                    if n == 1 { answer = Some(String::new()) }
                    else if mode == 2 { answer = Some(folder.clone()) }
                    else if !name.is_empty() { answer = Some(join(&folder, &name)) }
                }
            }
            if self.input.pressed.iter().any(|k| k == "escape") { answer = Some(String::new()) }
            if let Some(into) = enter {
                folder = if into != ".." { join(&folder, &into) }
                    else if folder == "." { String::from("..") }
                    else if folder.split('/').all(|p| p == "..") { folder + "/.." }
                    else if folder == "/" { folder }
                    else { match folder.rsplit_once('/') { Some(("", _)) => String::from("/"), Some((up, _)) => String::from(up), None => String::from(".") } };
                listed = None;
                if mode == 0 { name.clear() }
            }
            if answer.is_none() {
                let areas = core::mem::take(&mut self.areas);
                let layouts = core::mem::take(&mut self.layouts);
                self.frame(l, true);
                (self.areas, self.layouts) = (areas, layouts);
            }
        }
        if behind.len() == self.px.len() { self.px.copy_from_slice(&behind) } else { let p = self.paper; self.px.fill(p) }
        (self.off, self.clip, self.opacity) = saved;
        self.input.clicked = [false; 3];
        self.input.pressed.clear();
        self.input.events.clear();
        answer.unwrap_or_default()
    }
    /// A message with buttons, over a dimmed copy of the window. Returns the button clicked.
    unsafe fn dialog(&mut self, l: &mut Look, message: &str, buttons: &[&str]) -> Option<usize> {
        if self.back.is_none() { return None }
        let saved = (self.off, self.clip, self.opacity);
        let mut behind = self.px.clone();
        for p in behind.iter_mut() { *p = (*p >> 1) & 0x7f7f7f }
        self.popup = None;
        self.tip = None;
        self.input.clicked = [false; 3];
        let mut answer = None;
        while answer.is_none() && !self.input.closed {
            if behind.len() != self.px.len() { behind = alloc::vec![0x777777; self.px.len()] }
            self.px.copy_from_slice(&behind);
            (self.off, self.clip, self.opacity) = ((0, 0), [0, 0, self.w, self.h], 100);
            let w = 360.min(self.w - 16);
            let body = l.wrap(message, w - 40);
            let h = l.block_height(&body, l.text_size) + 92;
            let (x, y) = ((self.w - w) / 2, (self.h - h) / 2);
            self.rounded(x, y, w, h, l.radius, l.field);
            self.border(x, y, w, h, l.radius, 1, l.border);
            self.text(l, x + 20, y + 20, &body, l.text_color, l.text_size);
            let bw = (w - 20) / buttons.len() as i64 - 10;
            for (n, label) in buttons.iter().enumerate() {
                let (bx, by) = (x + 15 + n as i64 * (bw + 10), y + h - 50);
                let fill = if self.over(bx, by, bw, 34) { l.hover } else { l.background };
                self.rounded(bx, by, bw, 34, l.radius, fill);
                self.border(bx, by, bw, 34, l.radius, 1, l.border);
                let (tw, th) = (l.width(label, l.text_size), l.height(l.text_size));
                self.text(l, bx + (bw - tw) / 2, by + (34 - th) / 2, label, l.text_color, l.text_size);
                if self.take_click(bx, by, bw, 34) { answer = Some(n) }
            }
            if self.input.pressed.iter().any(|k| k == "escape") { break }
            if answer.is_none() {
                let areas = core::mem::take(&mut self.areas);
                let layouts = core::mem::take(&mut self.layouts);
                self.frame(l, true);
                (self.areas, self.layouts) = (areas, layouts);
            }
        }
        for p in behind.iter_mut() { *p = (*p << 1) & 0xfefefe }
        if behind.len() == self.px.len() { self.px.copy_from_slice(&behind) }
        (self.off, self.clip, self.opacity) = saved;
        self.input.clicked = [false; 3];
        self.input.pressed.clear();
        answer
    }
}
fn scale(size: i64) -> i64 { ((size + 4) / 8).clamp(1, 64) }
fn text_width(t: &str, size: i64) -> i64 {
    t.split('\n').map(|l| l.chars().count() as i64).max().unwrap_or(0) * 6 * scale(size)
}

unsafe fn button_index(c: &Ctx, a: &[V]) -> usize {
    match a.first().map(|v| st(c, *v)) {
        None | Some("left") => 0,
        Some("middle") => 1,
        Some("right") => 2,
        Some(t) => c.err(&format!("'{}' is not a mouse button. Use left, middle or right", t)),
    }
}
unsafe fn now_ns() -> i64 { let t = clock(1); t.0 * 1_000_000_000 + t.1 }

unsafe fn arity(c: &Ctx, a: &[V], with: usize, without: usize, how: &str) -> bool {
    if a.len() == with { true } else if a.len() == without { false } else { c.err(how) }
}
unsafe fn options(c: &Ctx, v: V) -> Vec<String> {
    if kind(v) != LIST || items(v).is_empty() { wrong(c, v, format!("the choices are a list like [\"one\", \"two\"], got {}", type_name(v))) }
    items(v).iter().map(|x| text(*x)).collect()
}

unsafe fn image(c: &mut Ctx, a: &[V]) -> V {
    let (x, y) = (num(c, a[0]), num(c, a[1]));
    let p = String::from(st(c, a[2]));
    let size = match a.len() {
        3 => None,
        5 => Some((num(c, a[3]).clamp(0, 16384), num(c, a[4]).clamp(0, 16384))),
        _ => c.err("image: takes x, y, path, or x, y, path, width, height"),
    };
    let g = gui(c);
    if !g.pictures.contains_key(&p) {
        let z = path(c, a[2]);
        let fd = sys(2, z.as_ptr() as usize, 0, 0, 0, 0, 0);
        if fd < 0 { return c.fail(&format!("can't read {}{}", p, why(fd))) }
        let d = read_fd(fd as usize);
        sys(3, fd as usize, 0, 0, 0, 0, 0);
        let pic = if d.starts_with(b"BM") { bmp(&d) } else { png::decode(&d) };
        let Some(pic) = pic else { return c.fail(&format!("{} is not a picture that can be shown. Use a .png (not interlaced) or an uncompressed .bmp", p)) };
        g.pictures.insert(p.clone(), pic);
    }
    let pic = &g.pictures[&p];
    let (pw, ph) = (pic.w, pic.h);
    let (w, h) = size.unwrap_or((pw, ph));
    let px = pic.px.as_ptr();
    g.bottom = g.bottom.max(y + h);
    for row in 0..h {
        for col in 0..w {
            let v = *px.add((row * ph / h * pw + col * pw / w) as usize);
            let alpha = v >> 24;
            g.blend(x + col, y + row, v & 0xffffff, alpha + alpha / 255);
        }
    }
    TRUE
}
fn bmp(d: &[u8]) -> Option<png::Picture> {
    if d.len() < 54 { return None }
    let word = |at: usize| i32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) as i64;
    let (start, w, h, bits, packing) = (word(10) as usize, word(18), word(22), d[28] as usize, word(30));
    if start > d.len() || !(bits == 24 || bits == 32) || !(packing == 0 || packing == 3) || !(1..=16384).contains(&w) || h == 0 || h.abs() > 16384 { return None }
    let stride = (w as usize * bits / 8 + 3) & !3;
    if d.len() < start + stride * h.unsigned_abs() as usize { return None }
    let mut px = Vec::with_capacity((w * h.abs()) as usize);
    for row in 0..h.abs() {
        let line = start + stride * if h > 0 { h - 1 - row } else { row } as usize;
        for col in 0..w {
            let i = line + col as usize * bits / 8;
            px.push(0xff000000 | (d[i + 2] as u32) << 16 | (d[i + 1] as u32) << 8 | d[i] as u32);
        }
    }
    Some(png::Picture { w, h: h.abs(), px })
}

pub unsafe fn op(c: &mut Ctx, op: usize, a: &[V]) -> V {
    match op {
        400 => {
            let title = text(a[0]);
            let (w, h) = (a.get(1).map_or(640, |v| num(c, *v)), a.get(2).map_or(480, |v| num(c, *v)));
            if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) { c.err(&format!("a window can't be {} by {} pixels", w, h)) }
            let back = if environment("RHYST_GUI").as_deref() == Some("headless") { None } else {
                match backend::Window::open(&title, w, h) { Ok(b) => Some(b), Err(e) => c.err(&format!("can't open a window: {}", e)) }
            };
            let now = now_ns();
            GUIS.push(Some(Gui { w, h, px: alloc::vec![0xffffff; (w * h) as usize], paper: 0xffffff, opacity: 100, off: (0, 0), clip: [0, 0, w, h], bottom: 0,
                input: Input::default(), back, next_frame: 0, opened: now, last_frame: now, delta: 0, focus: None, edit: Edit::default(), copied: String::new(), menu_x: 0, drag: None,
                layouts: Vec::new(), areas: Vec::new(), scrolls: BTreeMap::new(), popup: None, tip: None, last: [0; 4],
                animations: BTreeMap::new(), timers: BTreeMap::new(), pictures: BTreeMap::new() }));
            CURRENT = GUIS.len() - 1;
            int(GUIS.len() as i64)
        }
        401 => { let i = which(c, a); b(GUIS.get(i).and_then(|g| g.as_ref()).map_or(false, |g| !g.input.closed)) }
        402 => {
            gui(c);
            let open: Vec<usize> = (0..GUIS.len()).filter(|i| GUIS[*i].is_some()).collect();
            for i in &open {
                if let Some(g) = GUIS[*i].as_mut() { g.frame(look(), Some(i) == open.last()) }
            }
            NONE
        }
        403 => { let col = color(c, a[0]); let g = gui(c); g.paper = col; g.px.fill(col); NONE }
        404 => {
            let col = color(c, a[4]);
            let (x, y, w, h) = (num(c, a[0]), num(c, a[1]), num(c, a[2]), num(c, a[3]));
            let (g, l) = (gui(c), look());
            if l.shadow > 0 && w > 0 && h > 0 { g.shadow(x, y, w, h, l.radius, l.shadow) }
            g.last = [x, y, w, h];
            g.rounded(x, y, w, h, l.radius, col); NONE
        }
        405 => { let col = color(c, a[3]); gui(c).circle(num(c, a[0]), num(c, a[1]), num(c, a[2]).clamp(0, 32768), col); NONE }
        406 => {
            let col = color(c, a[4]);
            let thick = a.get(5).map_or(1, |v| num(c, *v)).clamp(1, 4096);
            let p = [0, 1, 2, 3].map(|i| num(c, a[i]).clamp(-32768, 32768));
            gui(c).line((p[0], p[1]), (p[2], p[3]), thick, col); NONE
        }
        407 => {
            let col = color(c, a[6]);
            let p = [0, 1, 2, 3, 4, 5].map(|i| num(c, a[i]).clamp(-32768, 32768));
            gui(c).triangle([(p[0], p[1]), (p[2], p[3]), (p[4], p[5])], col); NONE
        }
        408 => { let col = color(c, a[2]); gui(c).blend(num(c, a[0]), num(c, a[1]), col, 256); NONE }
        409 => {
            let (g, l) = (gui(c), look());
            let placed = a.len() >= 3 && kind(a[0]) != STR;
            let rest = if placed { &a[2..] } else { a };
            if rest.len() > 3 { c.err("label: takes text, color, size, with x, y in front if it is not in a row: or column:") }
            let t = text(rest[0]);
            let col = rest.get(1).map_or(l.text_color, |v| color(c, *v));
            let size = rest.get(2).map_or(l.text_size, |v| num(c, *v));
            let (tw, th) = (l.width(&t, size), l.block_height(&t, size));
            let (x, y) = if placed { (num(c, a[0]), num(c, a[1])) } else { let r = g.slot(c, l, tw, th, false); (r[0], r[1]) };
            g.last = [x, y, tw, th];
            g.text(l, x, y, &t, col, size); NONE
        }
        410 => {
            let placed = arity(c, a, 5, 1, "button: takes x, y, width, height, text, or just text inside a row: or column:");
            let (g, l) = (gui(c), look());
            let t = text(*a.last().unwrap());
            let (tw, th) = (l.width(&t, l.text_size), l.height(l.text_size));
            let [x, y, w, h] = if placed { [0, 1, 2, 3].map(|i| num(c, a[i])) } else { g.slot(c, l, tw + 2 * l.padding, (th + 16).max(32), true) };
            g.last = [x, y, w, h];
            let over = g.over(x, y, w, h);
            let fill = if over && g.input.down[0] { l.pressed } else if over { l.hover } else { l.background };
            g.panel(l, x, y, w, h, l.radius, fill, l.border);
            g.text(l, x + (w - tw) / 2, y + (h - th) / 2, &t, l.text_color, l.text_size);
            b(g.take_click(x, y, w, h))
        }
        411 | 431 => {
            let placed = arity(c, a, 4, 2, if op == 411 { "checkbox: takes x, y, text, on, or text, on inside a row: or column:" } else { "switch: takes x, y, text, on, or text, on inside a row: or column:" });
            let (g, l) = (gui(c), look());
            let rest = &a[a.len() - 2..];
            let t = text(rest[0]);
            let mut on = truth(rest[1]);
            let mark = if op == 411 { 20 } else { 38 };
            let wide = mark + 8 + l.width(&t, l.text_size);
            let [x, y, _, _] = if placed { [num(c, a[0]), num(c, a[1]), 0, 0] } else { g.slot(c, l, wide, 20, false) };
            g.last = [x, y, wide, 20];
            if g.take_click(x, y, wide, 20) { on = !on }
            if op == 411 {
                g.panel(l, x, y, 20, 20, l.radius.min(10), if on { l.accent } else { l.field }, if on { l.accent } else { l.border });
                if on {
                    g.line((x + 4, y + 10), (x + 8, y + 14), 3, 0xffffff);
                    g.line((x + 8, y + 14), (x + 15, y + 5), 3, 0xffffff);
                }
            } else {
                g.rounded(x, y, 38, 20, 10, if on { l.accent } else { l.track });
                g.circle(if on { x + 28 } else { x + 10 }, y + 10, 7, 0xffffff);
            }
            let th = l.height(l.text_size);
            g.text(l, x + mark + 8, y + (20 - th) / 2, &t, l.text_color, l.text_size);
            b(on)
        }
        412 => {
            let placed = arity(c, a, 6, 3, "slider: takes x, y, width, value, smallest, largest, or value, smallest, largest inside a row: or column:");
            let (g, l) = (gui(c), look());
            let rest = &a[a.len() - 3..];
            let (mut value, min, max) = (num(c, rest[0]), num(c, rest[1]), num(c, rest[2]));
            if min > max { c.err(&format!("slider: the smallest value {} is bigger than the largest {}", min, max)) }
            let [x, y, w, _] = if placed { [num(c, a[0]), num(c, a[1]), num(c, a[2]).max(20), 20] } else { g.slot(c, l, 200, 20, true) };
            g.last = [x, y, w, 20];
            if g.input.clicked[0] && g.over(x, y, w, 20) { g.drag = Some((x, y)) }
            if g.drag == Some((x, y)) {
                let along = (g.input.mouse.0 - g.off.0 - x - 10).clamp(0, w - 20);
                value = min + (along * (max - min) + (w - 20) / 2) / (w - 20).max(1);
            }
            value = value.clamp(min, max);
            let knob = x + 10 + if max > min { (value - min) * (w - 20) / (max - min) } else { 0 };
            g.rounded(x + 10, y + 8, w - 20, 4, l.radius.min(2), l.track);
            g.rounded(x + 10, y + 8, knob - x - 10, 4, l.radius.min(2), l.accent);
            if l.shadow > 0 { g.shadow(knob - 10, y, 20, 20, 10, l.shadow) }
            g.circle(knob, y + 10, 10, l.accent);
            int(value)
        }
        413 | 435 => {
            let area = op == 435;
            let placed = if area { arity(c, a, 5, 2, "textarea: takes x, y, width, height, text, or height, text inside a row: or column:") }
                else { arity(c, a, 4, 1, "textbox: takes x, y, width, text, or just text inside a row: or column:") };
            let (g, l) = (gui(c), look());
            let value = text(*a.last().unwrap());
            let line = (l.height(l.text_size) + 12).max(28);
            let r = if placed {
                [num(c, a[0]), num(c, a[1]), num(c, a[2]), if area { num(c, a[3]) } else { line }]
            } else { g.slot(c, l, 200, if area { num(c, a[0]).max(28) } else { line }, true) };
            g.last = r;
            let t = g.editor(l, r, value, area);
            c.str(&t)
        }
        414 => image(c, a),
        415 => { let g = gui(c); int(g.input.mouse.0 - g.off.0) }
        416 => { let g = gui(c); int(g.input.mouse.1 - g.off.1) }
        417 => { let i = button_index(c, a); b(gui(c).input.down[i]) }
        418 => { let i = button_index(c, a); b(gui(c).input.clicked[i]) }
        419 => { let k = st(c, a[0]).to_lowercase(); b(gui(c).input.held.contains(&k)) }
        420 => { let k = st(c, a[0]).to_lowercase(); b(gui(c).input.pressed.contains(&k)) }
        421 => { let t = gui(c).input.typed.clone(); c.str(&t) }
        422 => int(gui(c).input.scroll),
        423 => int(gui(c).w),
        424 => int(gui(c).h),
        425 => {
            let t = text(a[0]);
            if let Some(back) = gui(c).back.as_mut() { back.title(&t) }
            NONE
        }
        426 => {
            let i = which(c, a);
            if let Some(mut g) = GUIS.get_mut(i).and_then(|g| g.take()) {
                if let Some(back) = g.back.as_mut() { back.close() }
            }
            if i == CURRENT { CURRENT = GUIS.iter().position(|g| g.is_some()).unwrap_or(0) }
            NONE
        }
        427 => {
            let (g, l) = (gui(c), look());
            let clean = g.px.clone();
            g.overlays(l);
            let (w, h) = (g.w as u32, g.h as u32);
            let mut o: Vec<u8> = Vec::with_capacity(54 + g.px.len() * 4);
            o.extend_from_slice(b"BM");
            for n in [54 + w * h * 4, 0, 54, 40, w, (-(h as i32)) as u32, 1 | 32 << 16, 0, w * h * 4, 2835, 2835, 0, 0] {
                o.extend_from_slice(&n.to_le_bytes());
            }
            for p in &g.px { o.extend_from_slice(&p.to_le_bytes()) }
            g.px = clean;
            let z = path(c, a[0]);
            let fd = sys(2, z.as_ptr() as usize, 0o1101, 0o644, 0, 0, 0);
            if fd < 0 { return c.fail(&format!("can't write {}{}", s(a[0]), why(fd))) }
            out(fd as usize, &o);
            sys(3, fd as usize, 0, 0, 0, 0, 0);
            TRUE
        }
        428 => {
            let size = a.get(1).map_or(look().text_size, |v| num(c, *v));
            int(look().width(&text(a[0]), size))
        }
        429 => { theme(c, a); NONE }
        430 => {
            let placed = arity(c, a, 4, 1, "progress: takes x, y, width, percent, or just percent inside a row: or column:");
            let (g, l) = (gui(c), look());
            let value = num(c, *a.last().unwrap()).clamp(0, 100);
            let [x, y, w, h] = if placed { [num(c, a[0]), num(c, a[1]), num(c, a[2]), 12] } else { g.slot(c, l, 200, 12, true) };
            g.last = [x, y, w, h];
            let r = l.radius.min(h / 2);
            g.rounded(x, y, w, h, r, l.track);
            g.rounded(x, y, w * value / 100, h, r, l.accent);
            NONE
        }
        432 => {
            let placed = arity(c, a, 5, 3, "radio: takes x, y, text, this choice, chosen, or text, this choice, chosen inside a row: or column:");
            let (g, l) = (gui(c), look());
            let rest = &a[a.len() - 3..];
            let t = text(rest[0]);
            let wide = 28 + l.width(&t, l.text_size);
            let [x, y, _, _] = if placed { [num(c, a[0]), num(c, a[1]), 0, 0] } else { g.slot(c, l, wide, 20, false) };
            g.last = [x, y, wide, 20];
            let now = if g.take_click(x, y, wide, 20) { rest[1] } else { rest[2] };
            g.circle(x + 10, y + 10, 10, l.border);
            g.circle(x + 10, y + 10, 9, l.field);
            if eq(now, rest[1]) { g.circle(x + 10, y + 10, 6, l.accent) }
            let th = l.height(l.text_size);
            g.text(l, x + 28, y + (20 - th) / 2, &t, l.text_color, l.text_size);
            now
        }
        433 => {
            let placed = arity(c, a, 5, 2, "dropdown: takes x, y, width, choices, chosen, or choices, chosen inside a row: or column:");
            let (g, l) = (gui(c), look());
            let rest = &a[a.len() - 2..];
            let list = options(c, rest[0]);
            let mut now = text(rest[1]);
            let th = l.height(l.text_size);
            let widest = list.iter().map(|o| l.width(o, l.text_size)).max().unwrap_or(0);
            let [x, y, w, h] = if placed { [num(c, a[0]), num(c, a[1]), num(c, a[2]), (th + 16).max(32)] } else { g.slot(c, l, widest + 48, (th + 16).max(32), true) };
            g.last = [x, y, w, h];
            let mine = g.popup.as_ref().map_or(false, |p| p.id == (x, y));
            if mine {
                if let Some(v) = g.popup.as_ref().and_then(|p| p.chosen.clone()) { now = v; g.popup = None }
            } else if g.take_click(x, y, w, h) {
                let row = (th + 12).max(28);
                let (sx, sy) = (x + g.off.0, y + g.off.1);
                let tall = row * list.len() as i64;
                let below = sy + h + 2;
                let top = if below + tall > g.h && sy - tall - 2 >= 0 { sy - tall - 2 } else { below };
                g.popup = Some(Popup { id: (x, y), x: sx, y: top, w, row, options: list, chosen: None });
            }
            g.panel(l, x, y, w, h, l.radius, if g.over(x, y, w, h) { l.hover } else { l.field }, if mine { l.accent } else { l.border });
            g.text(l, x + 10, y + (h - th) / 2, &now, l.text_color, l.text_size);
            g.triangle([(x + w - 22, y + h / 2 - 3), (x + w - 10, y + h / 2 - 3), (x + w - 16, y + h / 2 + 4)], l.text_color);
            c.str(&now)
        }
        434 => {
            let placed = arity(c, a, 5, 2, "tabs: takes x, y, width, names, chosen, or names, chosen inside a row: or column:");
            let (g, l) = (gui(c), look());
            let rest = &a[a.len() - 2..];
            let list = options(c, rest[0]);
            let mut now = text(rest[1]);
            let th = l.height(l.text_size);
            let n = list.len() as i64;
            let natural = list.iter().map(|o| l.width(o, l.text_size)).max().unwrap_or(0) + 2 * l.padding;
            let [x, y, w, h] = if placed { [num(c, a[0]), num(c, a[1]), num(c, a[2]), th + 20] } else { g.slot(c, l, natural * n, th + 20, true) };
            g.last = [x, y, w, h];
            g.rect(x, y + h - 2, w, 2, l.track);
            for (i, name) in list.iter().enumerate() {
                let (tx, tw) = (x + i as i64 * w / n, (i as i64 + 1) * w / n - i as i64 * w / n);
                if g.take_click(tx, y, tw, h) { now = name.clone() }
                if g.over(tx, y, tw, h) { g.rounded(tx, y, tw, h - 2, l.radius.min(8), l.hover) }
                if *name == now { g.rect(tx, y + h - 3, tw, 3, l.accent) }
                let nw = l.width(name, l.text_size);
                g.text(l, tx + (tw - nw) / 2, y + (h - th) / 2, name, l.text_color, l.text_size);
            }
            c.str(&now)
        }
        436 => {
            let placed = arity(c, a, 3, 1, "link: takes x, y, text, or just text inside a row: or column:");
            let (g, l) = (gui(c), look());
            let t = text(*a.last().unwrap());
            let (tw, th) = (l.width(&t, l.text_size), l.height(l.text_size));
            let [x, y, _, _] = if placed { [num(c, a[0]), num(c, a[1]), 0, 0] } else { g.slot(c, l, tw, th + 3, false) };
            g.last = [x, y, tw, th + 3];
            g.text(l, x, y, &t, l.accent, l.text_size);
            if g.over(x, y, tw, th + 3) { g.rect(x, y + th + 1, tw, 1, l.accent) }
            b(g.take_click(x, y, tw, th + 3))
        }
        437 => {
            let placed = arity(c, a, 4, 1, "paragraph: takes x, y, width, text, or just text inside a column:");
            let (g, l) = (gui(c), look());
            let t = text(*a.last().unwrap());
            let room = if placed { num(c, a[2]) } else { g.layouts.last().map_or(0, |lay| if lay.row { 240 } else { lay.w }) };
            let body = l.wrap(&t, room);
            let th = l.block_height(&body, l.text_size);
            let [x, y, _, _] = if placed { [num(c, a[0]), num(c, a[1]), 0, 0] } else { g.slot(c, l, room, th, true) };
            g.last = [x, y, room, th];
            g.text(l, x, y, &body, l.text_color, l.text_size);
            NONE
        }
        438 => {
            let t = text(a[0]);
            let g = gui(c);
            let [x, y, w, h] = g.last;
            if g.over(x, y, w, h) { g.tip = Some(t) }
            NONE
        }
        439 => {
            if !(6..=7).contains(&a.len()) { c.err("gradient: takes x, y, width, height, color, color, and optionally \"right\"") }
            let (x, y, w, h) = (num(c, a[0]), num(c, a[1]), num(c, a[2]), num(c, a[3]));
            let (p, q) = (color(c, a[4]), color(c, a[5]));
            let across = match a.get(6).map(|v| st(c, *v)) {
                None | Some("down") => false,
                Some("right") => true,
                Some(t) => c.err(&format!("a gradient goes \"down\" or \"right\", not '{}'", t)),
            };
            let (g, l) = (gui(c), look());
            let r = l.radius.min(w / 2).min(h / 2);
            g.last = [x, y, w, h];
            let saved = g.clip;
            let steps = if across { w } else { h };
            for i in 0..steps.max(0) {
                let k = (i * 256 / (steps - 1).max(1)) as u32;
                let mix = |s: u32| (((p >> s & 255) * (256 - k) + (q >> s & 255) * k) / 256) << s;
                let (sx, sy, sw, sh) = if across { (x + i, y, 1, h) } else { (x, y + i, w, 1) };
                g.clip = [saved[0].max(sx + g.off.0), saved[1].max(sy + g.off.1), saved[2].min(sx + sw + g.off.0), saved[3].min(sy + sh + g.off.1)];
                if g.clip[0] < g.clip[2] && g.clip[1] < g.clip[3] { g.rounded(x, y, w, h, r, mix(16) | mix(8) | mix(0)) }
            }
            g.clip = saved;
            NONE
        }
        440 | 441 => {
            let row = op == 440;
            let l = look();
            let g = gui(c);
            let v: Vec<i64> = a.iter().map(|x| num(c, *x)).collect();
            let lay = if v.len() >= 2 {
                Layout { row, x: v[0], y: v[1], w: v.get(2).copied().unwrap_or(g.w - v[0] - l.padding), along: 0, across: 0 }
            } else if let Some(p) = g.layouts.last() {
                let step = if p.along > 0 { l.gap } else { 0 };
                let (x, y) = if p.row { (p.x + p.along + step, p.y) } else { (p.x, p.y + p.along + step) };
                Layout { row, x, y, w: v.first().copied().unwrap_or(if p.row { 200 } else { p.w }), along: 0, across: 0 }
            } else {
                c.err(if row { "the first row: needs a position, like  row: 20, 20" } else { "the first column: needs a position, like  column: 20, 20" })
            };
            g.layouts.push(lay);
            NONE
        }
        442 => {
            let l = look();
            let g = gui(c);
            let Some(done) = g.layouts.pop() else { c.err("end_layout: has no row: or column: to end") };
            let (w, h) = if done.row { (done.along, done.across) } else { (done.across, done.along) };
            if !g.layouts.is_empty() { g.slot(c, l, w, h, false); }
            g.last = [done.x, done.y, w, h];
            NONE
        }
        443 => {
            let n = num(c, a[0]).clamp(0, 16384);
            let g = gui(c);
            let Some(lay) = g.layouts.last_mut() else { c.err("spacer: goes inside a row: or a column:") };
            lay.along += n;
            NONE
        }
        444 => {
            let v = [0, 1, 2, 3].map(|i| num(c, a[i]));
            let g = gui(c);
            let [x, y, w, h] = v;
            let id = (x, y);
            let mut at = g.scrolls.get(&id).copied().unwrap_or(0);
            if g.input.scroll != 0 && g.over(x, y, w, h) && g.popup.is_none() { at -= g.input.scroll * 40; g.input.scroll = 0 }
            at = at.max(0);
            g.scrolls.insert(id, at);
            g.areas.push(Area { id, x, y, w, h, clip: g.clip, off: g.off, bottom: g.bottom });
            let (sx, sy) = (x + g.off.0, y + g.off.1);
            g.clip = [g.clip[0].max(sx), g.clip[1].max(sy), g.clip[2].min(sx + w), g.clip[3].min(sy + h)];
            if g.clip[0] >= g.clip[2] || g.clip[1] >= g.clip[3] { g.clip = [0; 4] }
            g.off.1 -= at;
            g.bottom = y;
            NONE
        }
        445 => {
            let l = look();
            let g = gui(c);
            let Some(area) = g.areas.pop() else { c.err("end_scroll: has no scroll_area: to end") };
            let content = g.bottom - area.y;
            (g.clip, g.off) = (area.clip, area.off);
            g.bottom = area.bottom.max(area.y + area.h);
            let most = (content - area.h).max(0);
            let at = g.scrolls.get(&area.id).copied().unwrap_or(0).min(most);
            g.scrolls.insert(area.id, at);
            if most > 0 {
                let bar = (area.h * area.h / content).max(20).min(area.h);
                g.rounded(area.x + area.w - 6, area.y + (area.h - bar) * at / most, 5, bar, 2, l.border);
            }
            NONE
        }
        446 => {
            let name = text(a[0]);
            let (to, ms) = (num(c, a[1]), num(c, a[2]).max(1));
            let g = gui(c);
            let now = now_ns() / 1_000_000;
            let value = |n: &Animation| {
                let t = ((now - n.start) * 1024 / ms).clamp(0, 1024);
                let eased = t * t * (3 * 1024 - 2 * t) / (1024 * 1024);
                n.from + (n.to - n.from) * eased / 1024
            };
            let n = g.animations.entry(name).or_insert(Animation { from: to, to, start: now });
            if n.to != to { *n = Animation { from: value(n), to, start: now } }
            int(value(n))
        }
        447 => {
            let ms = num(c, a[0]).max(1);
            let g = gui(c);
            let now = now_ns();
            let due = g.timers.entry(ms).or_insert(now + ms * 1_000_000);
            if now < *due { FALSE } else { *due = (*due + ms * 1_000_000).max(now); TRUE }
        }
        448 => int(gui(c).delta),
        449 => int((now_ns() - gui(c).opened) / 1_000_000),
        450 => { let t = text(a[0]); gui(c).dialog(look(), &t, &["OK"]); NONE }
        451 => { let t = text(a[0]); b(gui(c).dialog(look(), &t, &["Yes", "No"]) == Some(0)) }
        452 => {
            let on = a.first().map_or(true, |v| truth(*v));
            let g = gui(c);
            if let Some(back) = g.back.as_mut() { back.resizable(on, g.w, g.h) }
            NONE
        }
        453 => { let i = which(c, a); if GUIS[i].is_none() { c.err("that window has been closed") } CURRENT = i; NONE }
        454 => {
            let (g, l) = (gui(c), look());
            let title = text(a[0]);
            let list = options(c, a[1]);
            let th = l.height(l.text_size);
            let h = th + 14;
            if g.menu_x == 0 { g.rect(0, 0, g.w, h, l.background) }
            let (x, w) = (g.menu_x, l.width(&title, l.text_size) + 24);
            g.menu_x += w;
            let id = (-1_000_000, x);
            let mut picked = String::new();
            let mine = g.popup.as_ref().map_or(false, |p| p.id == id);
            if mine {
                if let Some(v) = g.popup.as_ref().and_then(|p| p.chosen.clone()) { picked = v; g.popup = None }
            } else if g.take_click(x, 0, w, h) {
                let widest = list.iter().map(|o| l.width(o, l.text_size)).max().unwrap_or(0);
                g.popup = Some(Popup { id, x, y: h, w: widest + 32, row: (th + 12).max(28), options: list, chosen: None });
            }
            g.rect(x, 0, w, h, if mine || g.over(x, 0, w, h) { l.hover } else { l.background });
            g.text(l, x + 12, (h - th) / 2, &title, l.text_color, l.text_size);
            g.last = [x, 0, w, h];
            c.str(&picked)
        }
        455..=457 => {
            let start = a.first().map_or(String::from("."), |v| String::from(st(c, *v)).replace('\\', "/"));
            let t = gui(c).picker(look(), op - 455, start);
            c.str(&t)
        }
        458 => { let t = text(a[0]); gui(c).copy(&t); NONE }
        459 => { let t = gui(c).paste(); c.str(&t) }
        _ => c.err("unknown gui operation"),
    }
}

fn hold(i: &mut Input, key: String, down: bool, ctrl: bool, shift: bool) {
    if down {
        let mut full = String::new();
        if ctrl { full.push_str("ctrl+") }
        if shift { full.push_str("shift+") }
        full.push_str(&key);
        i.events.push(Event::Key(full));
        i.pressed.push(key.clone());
        if !i.held.contains(&key) { i.held.push(key) }
    } else {
        i.held.retain(|k| *k != key)
    }
}

// ---- Linux: the X11 protocol, spoken directly over its socket. Under Wayland this is XWayland. ----
#[cfg(not(windows))]
mod backend {
    use super::*;
    pub struct Window {
        fd: usize,
        id: u32,
        gc: u32,
        /// Frames are assembled here, off screen, then copied to the window in one request.
        pixmap: u32,
        pixmap_size: (i64, i64),
        depth: u8,
        max_request: usize,
        delete: u32,
        net_name: u32,
        utf8: u32,
        clipboard: u32,
        targets: u32,
        incoming: u32,
        /// What this program has copied, while it owns the clipboard.
        copied: Option<String>,
        keys: Vec<u32>,
        per_key: usize,
        min_key: usize,
        buf: Vec<u8>,
        lost: bool,
    }
    fn u16at(d: &[u8], i: usize) -> u16 { u16::from_le_bytes([d[i], d[i + 1]]) }
    fn u32at(d: &[u8], i: usize) -> u32 { u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) }
    fn words(o: &mut Vec<u8>, xs: &[u32]) { for x in xs { o.extend_from_slice(&x.to_le_bytes()) } }
    unsafe fn send(fd: usize, mut d: &[u8]) -> bool {
        while !d.is_empty() {
            // MSG_NOSIGNAL: a display that went away must not kill the program.
            let n = sys(44, fd, d.as_ptr() as usize, d.len(), 0x4000, 0, 0);
            if n == -4 { continue }
            if n <= 0 { return false }
            d = &d[n as usize..];
        }
        true
    }
    unsafe fn recv(fd: usize, d: &mut [u8]) -> bool {
        let mut got = 0;
        while got < d.len() {
            let n = sys(0, fd, d.as_mut_ptr() as usize + got, d.len() - got, 0, 0, 0);
            if n == -4 { continue }
            if n <= 0 { return false }
            got += n as usize;
        }
        true
    }
    /// The key the display wants to see before it lets a program connect.
    unsafe fn cookie(display: &str) -> Vec<u8> {
        let Some(file) = environment("XAUTHORITY").or_else(|| Some(environment("HOME")? + "/.Xauthority")) else { return Vec::new() };
        let z = file + "\0";
        let fd = sys(2, z.as_ptr() as usize, 0, 0, 0, 0, 0);
        if fd < 0 { return Vec::new() }
        let d = read_fd(fd as usize);
        sys(3, fd as usize, 0, 0, 0, 0, 0);
        let mut i = 0;
        let field = |i: &mut usize| -> Option<Vec<u8>> {
            let n = u16::from_be_bytes([*d.get(*i)?, *d.get(*i + 1)?]) as usize;
            let v = d.get(*i + 2..*i + 2 + n)?.to_vec();
            *i += 2 + n;
            Some(v)
        };
        loop {
            i += 2;
            let (Some(_), Some(number), Some(name), Some(data)) = (field(&mut i), field(&mut i), field(&mut i), field(&mut i)) else { return Vec::new() };
            if name == b"MIT-MAGIC-COOKIE-1" && (number.is_empty() || number == display.as_bytes()) { return data }
        }
    }
    impl Window {
        pub unsafe fn open(title: &str, w: i64, h: i64) -> Result<Window, String> {
            let display = environment("DISPLAY").filter(|d| !d.is_empty()).ok_or("no display was found. This needs a desktop session (X11, or Wayland with XWayland)")?;
            let number = display.rsplit(':').next().unwrap_or("0").split('.').next().unwrap_or("0").to_string();
            let fd = sys(41, 1, 1 | 0o2000000, 0, 0, 0, 0);
            if fd < 0 { return Err("can't create a socket".to_string()) }
            let fd = fd as usize;
            let mut addr = alloc::vec![1u8, 0];
            addr.extend_from_slice(format!("/tmp/.X11-unix/X{}", number).as_bytes());
            addr.push(0);
            if sys(42, fd, addr.as_ptr() as usize, addr.len(), 0, 0, 0) < 0 { return Err(format!("can't connect to display {}", display)) }
            let key = cookie(&number);
            let name: &[u8] = if key.is_empty() { b"" } else { b"MIT-MAGIC-COOKIE-1" };
            let mut o = alloc::vec![b'l', 0, 11, 0, 0, 0];
            o.extend_from_slice(&(name.len() as u16).to_le_bytes());
            o.extend_from_slice(&(key.len() as u16).to_le_bytes());
            o.extend_from_slice(&[0, 0]);
            for part in [name, &key[..]] {
                o.extend_from_slice(part);
                while o.len() % 4 != 0 { o.push(0) }
            }
            let mut head = [0u8; 8];
            if !send(fd, &o) || !recv(fd, &mut head) { return Err("the display closed the connection".to_string()) }
            let mut d = alloc::vec![0u8; u16at(&head, 6) as usize * 4];
            if !recv(fd, &mut d) || head[0] != 1 { return Err(format!("display {} refused the connection", display)) }
            let base = u32at(&d, 4);
            let vendor = (u16at(&d, 16) as usize + 3) & !3;
            let max_request = u16at(&d, 18) as usize * 4;
            let formats = d[21] as usize;
            let (min_key, max_key) = (d[26] as usize, d[27] as usize);
            let screen = 32 + vendor + 8 * formats;
            let root = u32at(&d, screen);
            let depth = d[screen + 38];
            if depth != 24 && depth != 32 { return Err(format!("the display uses {} bit color, and 24 is needed", depth)) }
            let mut win = Window { fd, id: base, gc: base + 1, pixmap: base + 2, pixmap_size: (0, 0), depth, max_request, delete: 0, net_name: 0, utf8: 0, clipboard: 0, targets: 0, incoming: 0, copied: None, keys: Vec::new(), per_key: 0, min_key, buf: Vec::new(), lost: false };
            let protocols = win.atom("WM_PROTOCOLS")?;
            win.delete = win.atom("WM_DELETE_WINDOW")?;
            win.net_name = win.atom("_NET_WM_NAME")?;
            win.utf8 = win.atom("UTF8_STRING")?;
            win.clipboard = win.atom("CLIPBOARD")?;
            win.targets = win.atom("TARGETS")?;
            win.incoming = win.atom("RHYST_PASTE")?;
            let count = max_key - min_key + 1;
            let ask = [101u8, 0, 2, 0, min_key as u8, count as u8, 0, 0];
            let (first, rest) = win.ask(&ask)?;
            win.per_key = first[1] as usize;
            win.keys = rest.chunks_exact(4).map(|x| u32at(x, 0)).collect();
            let mut o = alloc::vec![1u8, 0, 10, 0];
            words(&mut o, &[win.id, root]);
            for v in [0u16, 0, w as u16, h as u16, 0, 1] { o.extend_from_slice(&v.to_le_bytes()) }
            // No background color, and contents stay put when resized: otherwise the server blanks the window.
            words(&mut o, &[0, 0x810, 1, 1 | 2 | 4 | 8 | 0x40 | 0x20000 | 0x200000]);
            o.extend_from_slice(&[55, 0, 5, 0]);
            words(&mut o, &[win.gc, win.id, 0x10000, 0]);
            // Closing the window sends a message instead of cutting the connection.
            let delete = win.delete;
            property(&mut o, win.id, protocols, 4, 32, &delete.to_le_bytes());
            let mut hints = [0u32; 18];
            hints[0] = 16 | 32;
            hints[5] = w as u32; hints[6] = h as u32; hints[7] = w as u32; hints[8] = h as u32;
            let mut raw = Vec::new();
            words(&mut raw, &hints);
            property(&mut o, win.id, 40, 41, 32, &raw);
            property(&mut o, win.id, 39, 31, 8, title.as_bytes());
            property(&mut o, win.id, win.net_name, win.utf8, 8, title.as_bytes());
            o.extend_from_slice(&[8, 0, 2, 0]);
            words(&mut o, &[win.id]);
            if !send(fd, &o) { return Err("the display closed the connection".to_string()) }
            Ok(win)
        }
        unsafe fn ask(&mut self, request: &[u8]) -> Result<([u8; 32], Vec<u8>), String> {
            let lost = || "the display closed the connection".to_string();
            if !send(self.fd, request) { return Err(lost()) }
            loop {
                let mut r = [0u8; 32];
                if !recv(self.fd, &mut r) { return Err(lost()) }
                if r[0] == 0 { return Err(format!("the display reported error {}", r[1])) }
                if r[0] == 1 {
                    let mut rest = alloc::vec![0u8; u32at(&r, 4) as usize * 4];
                    if !recv(self.fd, &mut rest) { return Err(lost()) }
                    return Ok((r, rest))
                }
            }
        }
        unsafe fn atom(&mut self, name: &str) -> Result<u32, String> {
            let mut o = alloc::vec![16u8, 0];
            o.extend_from_slice(&(2 + (name.len() as u16 + 3) / 4).to_le_bytes());
            o.extend_from_slice(&(name.len() as u16).to_le_bytes());
            o.extend_from_slice(&[0, 0]);
            o.extend_from_slice(name.as_bytes());
            while o.len() % 4 != 0 { o.push(0) }
            Ok(u32at(&self.ask(&o)?.0, 8))
        }
        pub unsafe fn title(&mut self, t: &str) {
            let mut o = Vec::new();
            property(&mut o, self.id, 39, 31, 8, t.as_bytes());
            property(&mut o, self.id, self.net_name, self.utf8, 8, t.as_bytes());
            send(self.fd, &o);
        }
        pub unsafe fn close(&mut self) {
            if !self.lost { sys(3, self.fd, 0, 0, 0, 0, 0); }
            self.lost = true;
        }
        pub unsafe fn resizable(&mut self, on: bool, w: i64, h: i64) {
            let mut hints = [0u32; 18];
            if on { hints[0] = 16; hints[5] = 120; hints[6] = 80 } else {
                hints[0] = 16 | 32;
                hints[5] = w as u32; hints[6] = h as u32; hints[7] = w as u32; hints[8] = h as u32;
            }
            let (mut o, mut raw) = (Vec::new(), Vec::new());
            words(&mut raw, &hints);
            property(&mut o, self.id, 40, 41, 32, &raw);
            send(self.fd, &o);
        }
        pub unsafe fn present(&mut self, px: &[u32], w: i64, h: i64) {
            if self.lost { return }
            if self.pixmap_size != (w, h) {
                self.buf.clear();
                if self.pixmap_size != (0, 0) {
                    self.buf.extend_from_slice(&[54, 0, 2, 0]);
                    words(&mut self.buf, &[self.pixmap]);
                }
                self.buf.extend_from_slice(&[53, self.depth, 4, 0]);
                words(&mut self.buf, &[self.pixmap, self.id, w as u32 | (h as u32) << 16]);
                if !send(self.fd, &self.buf) { self.lost = true; return }
                self.pixmap_size = (w, h);
            }
            let rows = ((self.max_request - 24) / (w as usize * 4)).max(1);
            let mut y = 0;
            while y < h as usize {
                let n = rows.min(h as usize - y);
                let bytes = n * w as usize * 4;
                self.buf.clear();
                self.buf.extend_from_slice(&[72, 2]);
                self.buf.extend_from_slice(&((6 + bytes / 4) as u16).to_le_bytes());
                words(&mut self.buf, &[self.pixmap, self.gc, w as u32 | (n as u32) << 16, (y as u32) << 16, (self.depth as u32) << 8]);
                let part = &px[y * w as usize..(y + n) * w as usize];
                self.buf.extend_from_slice(core::slice::from_raw_parts(part.as_ptr() as *const u8, bytes));
                if !send(self.fd, &self.buf) { self.lost = true; return }
                y += n;
            }
            self.buf.clear();
            self.buf.extend_from_slice(&[62, 0, 7, 0]);
            words(&mut self.buf, &[self.pixmap, self.id, self.gc, 0, 0, w as u32 | (h as u32) << 16]);
            if !send(self.fd, &self.buf) { self.lost = true }
        }
        fn keysym(&self, code: usize, column: usize) -> u32 {
            self.keys.get((code - self.min_key) * self.per_key + column).copied().unwrap_or(0)
        }
        pub unsafe fn copy(&mut self, t: &str) {
            if self.lost { return }
            self.copied = Some(String::from(t));
            let mut o = alloc::vec![22u8, 0, 4, 0];
            words(&mut o, &[self.id, self.clipboard, 0]);
            send(self.fd, &o);
        }
        pub unsafe fn paste(&mut self) -> String {
            if let Some(t) = &self.copied { return t.clone() }
            if self.lost { return String::new() }
            let mut o = alloc::vec![24u8, 0, 6, 0];
            words(&mut o, &[self.id, self.clipboard, self.utf8, self.incoming, 0]);
            if !send(self.fd, &o) { return String::new() }
            let start = now_ns();
            let mut later = Input::default();
            loop {
                if now_ns() - start > 700_000_000 { return String::new() }
                let mut p = [self.fd as u32, 1u32];
                if sys(7, p.as_mut_ptr() as usize, 1, 50, 0, 0, 0) <= 0 { continue }
                let mut e = [0u8; 32];
                if !recv(self.fd, &mut e) { return String::new() }
                if e[0] & 0x7f == 31 {
                    if u32at(&e, 20) == 0 { return String::new() }
                    let mut o = alloc::vec![20u8, 1, 6, 0];
                    words(&mut o, &[self.id, self.incoming, 0, 0, 0x100000]);
                    let Ok((head, data)) = self.ask(&o) else { return String::new() };
                    let n = (u32at(&head, 16) as usize).min(data.len());
                    if head[1] != 8 { return String::new() }
                    return String::from_utf8_lossy(&data[..n]).into_owned()
                }
                self.event(&e, &mut later);
            }
        }
        /// Another program wants what we copied.
        unsafe fn give(&mut self, e: &[u8; 32]) {
            let (time, requestor, selection, target) = (u32at(e, 4), u32at(e, 12), u32at(e, 16), u32at(e, 20));
            let mut prop = if u32at(e, 24) == 0 { target } else { u32at(e, 24) };
            let mut o = Vec::new();
            match &self.copied {
                Some(t) if (target == self.utf8 || target == 31) && t.len() + 64 < self.max_request => property(&mut o, requestor, prop, target, 8, t.as_bytes()),
                Some(_) if target == self.targets => {
                    let mut raw = Vec::new();
                    words(&mut raw, &[self.targets, self.utf8, 31]);
                    property(&mut o, requestor, prop, 4, 32, &raw);
                }
                _ => prop = 0,
            }
            o.extend_from_slice(&[25, 0, 11, 0]);
            words(&mut o, &[requestor, 0, 31, time, requestor, selection, target, prop, 0, 0]);
            send(self.fd, &o);
        }
        pub unsafe fn poll(&mut self, i: &mut Input) {
            loop {
                if self.lost { i.closed = true; return }
                let mut p = [self.fd as u32, 1u32];
                if sys(7, p.as_mut_ptr() as usize, 1, 0, 0, 0, 0) <= 0 { return }
                let mut e = [0u8; 32];
                if !recv(self.fd, &mut e) { self.lost = true; continue }
                self.event(&e, i);
            }
        }
        unsafe fn event(&mut self, e: &[u8; 32], i: &mut Input) {
            let pos = (u16at(e, 24) as i16 as i64, u16at(e, 26) as i16 as i64);
            match e[0] & 0x7f {
                kind @ (2 | 3) => {
                    let code = e[1] as usize;
                    if code < self.min_key { return }
                    let state = u16at(e, 28);
                    let sym = self.keysym(code, 0);
                    if let Some(name) = key_name(sym) { hold(i, name, kind == 2, state & 4 != 0, state & 1 != 0) }
                    if kind == 2 && state & 0xc == 0 {
                        let mut typed = self.keysym(code, (state & 1) as usize);
                        if typed == 0 { typed = sym }
                        let n = match typed {
                            0x20..=0x7e | 0xa0..=0xff => typed,
                            0x0100_0000..=0x0110_ffff => typed - 0x0100_0000,
                            _ => 0,
                        };
                        if let Some(ch) = char::from_u32(n).filter(|_| n != 0) { i.typed.push(ch); i.events.push(Event::Char(ch)) }
                    }
                }
                kind @ (4 | 5) => {
                    i.mouse = pos;
                    match e[1] {
                        b @ 1..=3 => {
                            i.down[b as usize - 1] = kind == 4;
                            if kind == 4 { i.clicked[b as usize - 1] = true }
                        }
                        4 if kind == 4 => i.scroll += 1,
                        5 if kind == 4 => i.scroll -= 1,
                        _ => {}
                    }
                }
                6 => i.mouse = pos,
                10 => { i.held.clear(); i.down = [false; 3] }
                22 => i.resized = Some((u16at(e, 20) as i64, u16at(e, 22) as i64)),
                29 => self.copied = None,
                30 => self.give(e),
                33 => if u32at(e, 12) == self.delete { i.closed = true; self.close() },
                1 | 35 => {
                    let mut skip = alloc::vec![0u8; u32at(e, 4) as usize * 4];
                    recv(self.fd, &mut skip);
                }
                _ => {}
            }
        }
    }
    fn property(o: &mut Vec<u8>, window: u32, name: u32, kind: u32, format: u8, data: &[u8]) {
        let padded = (data.len() + 3) & !3;
        o.extend_from_slice(&[18, 0]);
        o.extend_from_slice(&((6 + padded / 4) as u16).to_le_bytes());
        words(o, &[window, name, kind, format as u32, (data.len() / (format as usize / 8)) as u32]);
        o.extend_from_slice(data);
        o.resize(o.len() + padded - data.len(), 0);
    }
    fn key_name(sym: u32) -> Option<String> {
        Some(match sym {
            0x20 => "space".to_string(),
            0x21..=0x7e => (sym as u8 as char).to_lowercase().to_string(),
            0xff08 => "backspace".to_string(), 0xff09 => "tab".to_string(), 0xff0d | 0xff8d => "enter".to_string(),
            0xff1b => "escape".to_string(), 0xffff => "delete".to_string(), 0xff50 => "home".to_string(), 0xff57 => "end".to_string(),
            0xff51 => "left".to_string(), 0xff52 => "up".to_string(), 0xff53 => "right".to_string(), 0xff54 => "down".to_string(),
            0xffe1 | 0xffe2 => "shift".to_string(), 0xffe3 | 0xffe4 => "ctrl".to_string(), 0xffe9 | 0xffea => "alt".to_string(),
            _ => return None,
        })
    }
}

// ---- Windows: user32 for the window, gdi32 to put the pixels on it. ----
#[cfg(windows)]
mod backend {
    use super::*;
    use core::ffi::c_void;
    type H = isize;
    type Proc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;
    #[repr(C)]
    struct Class {
        size: u32, style: u32, proc_: Proc, class_extra: i32, window_extra: i32, instance: H,
        icon: H, cursor: H, background: H, menu: *const u16, name: *const u16, small_icon: H,
    }
    #[link(name = "user32", kind = "raw-dylib")]
    extern "system" {
        fn RegisterClassExW(c: *const Class) -> u16;
        fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, instance: H, param: *mut c_void) -> H;
        fn DefWindowProcW(h: H, msg: u32, wp: usize, lp: isize) -> isize;
        fn DestroyWindow(h: H) -> i32;
        fn ShowWindow(h: H, how: i32) -> i32;
        fn PeekMessageW(msg: *mut [u64; 6], h: H, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const [u64; 6]) -> i32;
        fn DispatchMessageW(msg: *const [u64; 6]) -> isize;
        fn AdjustWindowRect(rect: *mut [i32; 4], style: u32, menu: i32) -> i32;
        fn GetDC(h: H) -> H;
        fn ReleaseDC(h: H, dc: H) -> i32;
        fn ValidateRect(h: H, rect: *const c_void) -> i32;
        fn SetWindowTextW(h: H, t: *const u16) -> i32;
        fn LoadCursorW(instance: H, name: usize) -> H;
        fn SetProcessDPIAware() -> i32;
        fn SetWindowLongPtrW(h: H, index: i32, value: isize) -> isize;
        fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, height: i32, flags: u32) -> i32;
        fn SetCapture(h: H) -> H;
        fn ReleaseCapture() -> i32;
        fn GetKeyState(key: i32) -> i16;
        fn OpenClipboard(h: H) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> H;
        fn SetClipboardData(format: u32, data: H) -> H;
    }
    #[link(name = "kernel32", kind = "raw-dylib")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> H;
        fn GlobalLock(h: H) -> *mut u16;
        fn GlobalUnlock(h: H) -> i32;
        fn GlobalSize(h: H) -> usize;
    }
    #[link(name = "gdi32", kind = "raw-dylib")]
    extern "system" {
        fn StretchDIBits(dc: H, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: *const u32, info: *const [u32; 11], usage: u32, rop: u32) -> i32;
    }
    // What the window procedure has seen since the last poll.
    static mut SEEN: Vec<(H, Input)> = Vec::new();
    static mut HIGH: u16 = 0;
    fn utf16(t: &str) -> Vec<u16> { t.encode_utf16().chain([0]).collect() }
    fn key_name(vk: usize) -> Option<String> {
        Some(match vk {
            0x30..=0x39 | 0x41..=0x5a => (vk as u8 as char).to_lowercase().to_string(),
            0x20 => "space".to_string(), 0x08 => "backspace".to_string(), 0x09 => "tab".to_string(), 0x0d => "enter".to_string(),
            0x1b => "escape".to_string(), 0x2e => "delete".to_string(), 0x24 => "home".to_string(), 0x23 => "end".to_string(),
            0x25 => "left".to_string(), 0x26 => "up".to_string(), 0x27 => "right".to_string(), 0x28 => "down".to_string(),
            0x10 => "shift".to_string(), 0x11 => "ctrl".to_string(), 0x12 => "alt".to_string(),
            _ => return None,
        })
    }
    unsafe extern "system" fn procedure(h: H, msg: u32, wp: usize, lp: isize) -> isize {
        let Some((_, i)) = SEEN.iter_mut().find(|s| s.0 == h) else { return DefWindowProcW(h, msg, wp, lp) };
        let pos = (lp as i16 as i64, (lp >> 16) as i16 as i64);
        let mut button = |i: &mut Input, n: usize, down: bool| {
            i.mouse = pos;
            i.down[n] = down;
            if down { i.clicked[n] = true; SetCapture(h); } else { ReleaseCapture(); }
        };
        match msg {
            0x10 => { i.closed = true; DestroyWindow(h); return 0 }
            0x0f => { ValidateRect(h, core::ptr::null()); return 0 }
            0x14 => return 1,
            0x05 => if wp != 1 { i.resized = Some(((lp & 0xffff) as i64, (lp >> 16 & 0xffff) as i64)) },
            0x08 => { i.held.clear(); i.down = [false; 3] }
            0x100 => { if let Some(k) = key_name(wp) { hold(i, k, true, GetKeyState(0x11) < 0, GetKeyState(0x10) < 0) } }
            0x101 => { if let Some(k) = key_name(wp) { hold(i, k, false, false, false) } }
            0x102 => {
                let u = wp as u16;
                if (0xd800..0xdc00).contains(&u) { HIGH = u } else {
                    let n = if (0xdc00..0xe000).contains(&u) { 0x10000 + ((HIGH as u32 - 0xd800) << 10) + (u as u32 - 0xdc00) } else { u as u32 };
                    if let Some(ch) = char::from_u32(n).filter(|c| !c.is_control()) { i.typed.push(ch); i.events.push(Event::Char(ch)) }
                }
            }
            0x200 => i.mouse = pos,
            0x201 => button(i, 0, true),
            0x202 => button(i, 0, false),
            0x204 => button(i, 2, true),
            0x205 => button(i, 2, false),
            0x207 => button(i, 1, true),
            0x208 => button(i, 1, false),
            0x20a => i.scroll += ((wp >> 16) as i16 as i64).signum(),
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
    pub struct Window { h: H }
    impl Window {
        pub unsafe fn open(title: &str, w: i64, h: i64) -> Result<Window, String> {
            SetProcessDPIAware();
            let name = utf16("RhystWindow");
            let class = Class {
                size: core::mem::size_of::<Class>() as u32, style: 0, proc_: procedure, class_extra: 0, window_extra: 0, instance: 0,
                icon: 0, cursor: LoadCursorW(0, 32512), background: 0, menu: core::ptr::null(), name: name.as_ptr(), small_icon: 0,
            };
            RegisterClassExW(&class);
            let style = 0x00ca0000; // title bar, close and minimize, fixed size
            let mut r = [0, 0, w as i32, h as i32];
            AdjustWindowRect(&mut r, style, 0);
            let win = CreateWindowExW(0, name.as_ptr(), utf16(title).as_ptr(), style, 0x80000000u32 as i32, 0x80000000u32 as i32, r[2] - r[0], r[3] - r[1], 0, 0, 0, core::ptr::null_mut());
            if win == 0 { return Err("Windows did not create it. This needs a desktop session".to_string()) }
            SEEN.push((win, Input::default()));
            ShowWindow(win, 5);
            Ok(Window { h: win })
        }
        pub unsafe fn title(&mut self, t: &str) { SetWindowTextW(self.h, utf16(t).as_ptr()); }
        pub unsafe fn close(&mut self) { DestroyWindow(self.h); SEEN.retain(|s| s.0 != self.h); }
        pub unsafe fn copy(&mut self, t: &str) {
            if OpenClipboard(self.h) == 0 { return }
            EmptyClipboard();
            let wide = utf16(&t.replace("\r", "").replace('\n', "\r\n"));
            let mem = GlobalAlloc(2, wide.len() * 2);
            if mem != 0 {
                let p = GlobalLock(mem);
                if !p.is_null() {
                    core::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    GlobalUnlock(mem);
                    SetClipboardData(13, mem);
                }
            }
            CloseClipboard();
        }
        pub unsafe fn paste(&mut self) -> String {
            if OpenClipboard(self.h) == 0 { return String::new() }
            let mut out = String::new();
            let mem = GetClipboardData(13);
            if mem != 0 {
                let p = GlobalLock(mem);
                if !p.is_null() {
                    let units = core::slice::from_raw_parts(p, GlobalSize(mem) / 2);
                    let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
                    out = String::from_utf16_lossy(&units[..end]).replace('\r', "");
                    GlobalUnlock(mem);
                }
            }
            CloseClipboard();
            out
        }
        pub unsafe fn resizable(&mut self, on: bool, _w: i64, _h: i64) {
            // Visible, with a title bar, close and minimize; plus a sizing border and maximize when on.
            SetWindowLongPtrW(self.h, -16, if on { 0x10cf0000 } else { 0x10ca0000 });
            SetWindowPos(self.h, 0, 0, 0, 0, 0, 0x27);
        }
        pub unsafe fn present(&mut self, px: &[u32], w: i64, h: i64) {
            let dc = GetDC(self.h);
            let info: [u32; 11] = [40, w as u32, (-h as i32) as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0, 0];
            StretchDIBits(dc, 0, 0, w as i32, h as i32, 0, 0, w as i32, h as i32, px.as_ptr(), &info, 0, 0x00cc0020);
            ReleaseDC(self.h, dc);
        }
        pub unsafe fn poll(&mut self, i: &mut Input) {
            let mut msg = [0u64; 6];
            while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if let Some((_, seen)) = SEEN.iter_mut().find(|s| s.0 == self.h) {
                i.events.append(&mut seen.events);
                i.mouse = seen.mouse;
                i.down = seen.down;
                i.clicked = core::mem::take(&mut seen.clicked);
                i.scroll = core::mem::take(&mut seen.scroll);
                i.held = seen.held.clone();
                i.pressed = core::mem::take(&mut seen.pressed);
                i.typed = core::mem::take(&mut seen.typed);
                i.closed = seen.closed;
                i.resized = seen.resized.take();
            }
        }
    }
}

// Classic 5x7 font for ASCII 32 to 126, one byte per column, lowest bit on top (from Adafruit GFX, BSD license).
const FONT: [[u8; 5]; 95] = [
    [0,0,0,0,0], [0,0,0x5f,0,0], [0,7,0,7,0], [0x14,0x7f,0x14,0x7f,0x14], [0x24,0x2a,0x7f,0x2a,0x12], [0x23,0x13,8,0x64,0x62],
    [0x36,0x49,0x56,0x20,0x50], [0,8,7,3,0], [0,0x1c,0x22,0x41,0], [0,0x41,0x22,0x1c,0], [0x2a,0x1c,0x7f,0x1c,0x2a], [8,8,0x3e,8,8],
    [0,0x80,0x70,0x30,0], [8,8,8,8,8], [0,0,0x60,0x60,0], [0x20,0x10,8,4,2],
    [0x3e,0x51,0x49,0x45,0x3e], [0,0x42,0x7f,0x40,0], [0x72,0x49,0x49,0x49,0x46], [0x21,0x41,0x49,0x4d,0x33], [0x18,0x14,0x12,0x7f,0x10],
    [0x27,0x45,0x45,0x45,0x39], [0x3c,0x4a,0x49,0x49,0x31], [0x41,0x21,0x11,9,7], [0x36,0x49,0x49,0x49,0x36], [0x46,0x49,0x49,0x29,0x1e],
    [0,0,0x14,0,0], [0,0x40,0x34,0,0], [0,8,0x14,0x22,0x41], [0x14,0x14,0x14,0x14,0x14], [0,0x41,0x22,0x14,8], [2,1,0x59,9,6],
    [0x3e,0x41,0x5d,0x59,0x4e], [0x7c,0x12,0x11,0x12,0x7c], [0x7f,0x49,0x49,0x49,0x36], [0x3e,0x41,0x41,0x41,0x22], [0x7f,0x41,0x41,0x41,0x3e],
    [0x7f,0x49,0x49,0x49,0x41], [0x7f,9,9,9,1], [0x3e,0x41,0x41,0x51,0x73], [0x7f,8,8,8,0x7f], [0,0x41,0x7f,0x41,0], [0x20,0x40,0x41,0x3f,1],
    [0x7f,8,0x14,0x22,0x41], [0x7f,0x40,0x40,0x40,0x40], [0x7f,2,0x1c,2,0x7f], [0x7f,4,8,0x10,0x7f], [0x3e,0x41,0x41,0x41,0x3e],
    [0x7f,9,9,9,6], [0x3e,0x41,0x51,0x21,0x5e], [0x7f,9,0x19,0x29,0x46], [0x26,0x49,0x49,0x49,0x32], [3,1,0x7f,1,3], [0x3f,0x40,0x40,0x40,0x3f],
    [0x1f,0x20,0x40,0x20,0x1f], [0x3f,0x40,0x38,0x40,0x3f], [0x63,0x14,8,0x14,0x63], [3,4,0x78,4,3], [0x61,0x59,0x49,0x4d,0x43],
    [0,0x7f,0x41,0x41,0x41], [2,4,8,0x10,0x20], [0,0x41,0x41,0x41,0x7f], [4,2,1,2,4], [0x40,0x40,0x40,0x40,0x40], [0,3,7,8,0],
    [0x20,0x54,0x54,0x78,0x40], [0x7f,0x28,0x44,0x44,0x38], [0x38,0x44,0x44,0x44,0x28], [0x38,0x44,0x44,0x28,0x7f], [0x38,0x54,0x54,0x54,0x18],
    [0,8,0x7e,9,2], [0x18,0xa4,0xa4,0x9c,0x78], [0x7f,8,4,4,0x78], [0,0x44,0x7d,0x40,0], [0x20,0x40,0x40,0x3d,0], [0x7f,0x10,0x28,0x44,0],
    [0,0x41,0x7f,0x40,0], [0x7c,4,0x78,4,0x78], [0x7c,8,4,4,0x78], [0x38,0x44,0x44,0x44,0x38], [0xfc,0x18,0x24,0x24,0x18],
    [0x18,0x24,0x24,0x18,0xfc], [0x7c,8,4,4,8], [0x48,0x54,0x54,0x54,0x24], [4,4,0x3f,0x44,0x24], [0x3c,0x40,0x40,0x20,0x7c],
    [0x1c,0x20,0x40,0x20,0x1c], [0x3c,0x40,0x30,0x40,0x3c], [0x44,0x28,0x10,0x28,0x44], [0x4c,0x90,0x90,0x90,0x7c], [0x44,0x64,0x54,0x4c,0x44],
    [0,8,0x36,0x41,0], [0,0,0x77,0,0], [0,0x41,0x36,8,0], [2,1,2,4,2],
];
