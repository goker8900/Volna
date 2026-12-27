use super::*;
use gtk::{
    cairo::{Context, LinearGradient, RadialGradient},
    gdk_pixbuf::Pixbuf,
};
use std::{
    cell::{Cell, RefCell},
    f64::consts::TAU,
    rc::Rc,
};
type Rgb = (f64, f64, f64);
const DEFAULT: Rgb = (0.49, 0.27, 0.98);
fn tint(p: &Pixbuf) -> Rgb {
    let Some(s) = p.scale_simple(20, 20, gtk::gdk_pixbuf::InterpType::Bilinear) else {
        return DEFAULT;
    };
    let bytes = s.read_pixel_bytes();
    let mut total = 0.;
    let mut sum = [0.; 3];
    for y in 0..20 {
        for x in 0..20 {
            let off = y * s.rowstride() as usize + x * s.n_channels() as usize;
            let c = [
                bytes[off] as f64,
                bytes[off + 1] as f64,
                bytes[off + 2] as f64,
            ];
            let max = c[0].max(c[1]).max(c[2]);
            let min = c[0].min(c[1]).min(c[2]);
            let w = (max - min).powi(3);
            if max < 45. {
                continue;
            }
            total += w;
            for i in 0..3 {
                sum[i] += c[i] * w / max
            }
        }
    }
    if total < 10000. {
        return DEFAULT;
    }
    let f = |i: usize| (sum[i] / total).clamp(0.13, 1.);
    (f(0), f(1), f(2))
}
fn circle(c: &Context, x: f64, y: f64, r: f64) {
    c.new_path();
    c.arc(x, y, r, 0., TAU);
}
fn round(c: &Context, x: f64, y: f64, w: f64, r: f64) {
    c.new_path();
    for (i, (a, b)) in [
        (x + w - r, y + r),
        (x + w - r, y + w - r),
        (x + r, y + w - r),
        (x + r, y + r),
    ]
    .into_iter()
    .enumerate()
    {
        c.arc(a, b, r, (i as f64 - 1.) * TAU / 4., i as f64 * TAU / 4.)
    }
    c.close_path()
}
pub(super) struct Deck {
    pub area: gtk::DrawingArea,
    pub level: Rc<Cell<f64>>,
    pub background: gtk::DrawingArea,
    image: Rc<RefCell<Option<Pixbuf>>>,
    color: Rc<Cell<Rgb>>,
    playing: Rc<Cell<bool>>,
}
impl Deck {
    pub fn new() -> Self {
        let area = gtk::DrawingArea::new();
        area.set_content_height(244);
        area.set_vexpand(true);
        let image: Rc<RefCell<Option<Pixbuf>>> = Rc::default();
        let color = Rc::new(Cell::new(DEFAULT));
        let playing = Rc::new(Cell::new(false));
        let (img, palette, play) = (image.clone(), color.clone(), playing.clone());
        let logo = Pixbuf::from_file_at_scale("local.volna.Player.svg", 220, 220, true).ok();
        let level = Rc::new(Cell::new(0.0f64));
        let amp = level.clone();
        let phase = Cell::new(0.0f64);
        area.set_draw_func(move |_, c, width, height| {
            let (w, h) = (width as f64, height as f64);
            let size = (w * 0.65).min(h - 35.).min(520.).max(40.);
            let x = (w - size * 1.25) * 0.5;
            let y = (h - size) * 0.5;
            let (r, g, b) = palette.get();
            let glow = RadialGradient::new(w * 0.45, h * 0.52, 0., w * 0.45, h * 0.52, w * 0.65);
            glow.add_color_stop_rgba(0., r, g, b, 0.68);
            glow.add_color_stop_rgba(1., r, g, b, 0.);
            let _ = c.set_source(&glow);
            let fade = gtk::cairo::LinearGradient::new(0., 0., 0., h);
            for (offset, opacity) in [(0., 0.), (0.26, 1.), (0.74, 1.), (1., 0.)] {
                fade.add_color_stop_rgba(offset, 1., 1., 1., opacity);
            }
            let _ = c.mask(&fade);
            let t = phase.get();
            let energy = if play.get() { amp.get() } else { 0. };
            if play.get() {
                phase.set(t + 0.032)
            }
            // Layer broad translucent ribbons behind the record.
            for i in 0..3 {
                let k = i as f64;
                let start = h * (0.32 + 0.12 * k + (0.07 + energy * 0.16) * (t + k).sin());
                let end =
                    h * (0.54 + 0.09 * k + (0.11 + energy * 0.14) * (t * 0.82 + k * 1.6).cos());
                let ribbon = LinearGradient::new(0., start, w, end);
                ribbon.add_color_stop_rgba(0., 0.37 + 0.25 * k, 0.84 - 0.18 * k, 1., 0.32);
                ribbon.add_color_stop_rgba(0.5, r, g, b, 0.12);
                ribbon.add_color_stop_rgba(1., 0.95 - 0.24 * k, 0.50 + 0.19 * k, 1., 0.36);
                c.move_to(-2., start);
                c.curve_to(
                    w * 0.28,
                    start - h * 0.44,
                    w * 0.69,
                    end + h * 0.34,
                    w + 2.,
                    end,
                );
                c.line_to(w + 2., end + h * (0.055 + energy * 0.12));
                c.curve_to(
                    w * 0.73,
                    end + h * 0.55,
                    w * 0.25,
                    start - h * 0.36,
                    -2.,
                    start + h * 0.14,
                );
                c.close_path();
                let _ = c.set_source(&ribbon);
                let _ = c.fill();
            }
            let cx = x + size * 0.79;
            let cy = h * 0.5;
            let rad = size * 0.47;
            circle(c, cx, cy, rad);
            let record = LinearGradient::new(cx, cy - rad, cx, cy + rad);
            for (stop, v) in [
                (0., 0.06),
                (0.18, 0.18),
                (0.4, 0.035),
                (0.59, 0.07),
                (0.82, 0.20),
                (1., 0.02),
            ] {
                record.add_color_stop_rgb(stop, v, v, v + 0.022)
            }
            let _ = c.save();
            c.translate(cx, cy);
            c.rotate(t * 0.65);
            c.translate(-cx, -cy);
            let _ = c.set_source(&record);
            let _ = c.fill();
            let _ = c.restore();
            c.set_line_width(0.7);
            for i in 0..46 {
                circle(c, cx, cy, rad * (0.34 + 0.014 * i as f64));
                c.set_source_rgba(0.72, 0.74, 0.87, if i % 9 == 0 { 0.29 } else { 0.105 });
                let _ = c.stroke();
            }
            circle(c, cx, cy, rad);
            c.set_source_rgba(1., 1., 1., 0.42);
            let _ = c.stroke();
            for i in 1..13 {
                let n = i as f64;
                round(c, x - n, y - n + 5., size + 2. * n, 17. + n);
                c.set_source_rgba(0., 0., 0., 0.04);
                let _ = c.fill();
            }
            let _ = c.save();
            round(c, x, y, size, 16.);
            c.clip();
            c.set_source_rgb(0.10, 0.08, 0.19);
            let _ = c.paint();
            let borrow = img.borrow();
            if let Some(p) = borrow.as_ref().or(logo.as_ref()) {
                let side = if borrow.is_some() { size } else { size * 0.59 };
                c.translate(x + (size - side) / 2., y + (size - side) / 2.);
                c.scale(side / p.width() as f64, side / p.height() as f64);
                c.set_source_pixbuf(p, 0., 0.);
                let _ = c.paint();
            }
            let _ = c.restore();
            round(c, x, y, size, 16.);
            c.set_source_rgba(1., 1., 1., 0.18);
            let _ = c.stroke();
        });
        let weak = area.downgrade();
        let on = playing.clone();
        glib::timeout_add_local(Duration::from_millis(80), move || {
            if let Some(a) = weak.upgrade() {
                if on.get() && a.is_mapped() {
                    a.queue_draw()
                }
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        let background = gtk::DrawingArea::new();
        let target = color.clone();
        let current = Cell::new(DEFAULT);
        background.set_draw_func(move |bg, c, w, h| {
            let (r, g, b) = target.get();
            let (a, d, e) = current.get();
            let mix = |x: f64, y: f64| x + (y - x) * 0.10;
            let col = (mix(a, r), mix(d, g), mix(e, b));
            current.set(col);
            if (r - a).abs() + (g - d).abs() + (b - e).abs() > 0.012 {
                let weak = bg.downgrade();
                glib::timeout_add_local_once(Duration::from_millis(32), move || {
                    if let Some(bg) = weak.upgrade() {
                        bg.queue_draw();
                    }
                });
            }
            let (r, g, b) = col;
            let (w, h) = (w as f64, h as f64);
            for (x, y, red, green, blue, opacity) in [
                (0.16, 0.16, r, g, b, 0.43),
                (0.96, 1., 0.12, 0.64, 0.72, 0.26),
                (0., 1., 0.33, 0.24, 0.76, 0.29),
            ] {
                let glow = RadialGradient::new(w * x, h * y, 0., w * x, h * y, w * 0.72);
                glow.add_color_stop_rgba(0., red, green, blue, opacity);
                glow.add_color_stop_rgba(1., red, green, blue, 0.);
                let _ = c.set_source(&glow);
                let _ = c.paint();
            }
        });
        Self {
            level,
            background,
            area,
            image,
            color,
            playing,
        }
    }
    pub fn set(&self, p: Option<Pixbuf>) {
        self.color.set(p.as_ref().map(tint).unwrap_or(DEFAULT));
        self.background.queue_draw();
        *self.image.borrow_mut() = p;
        self.area.queue_draw()
    }
    pub fn play(&self, on: bool) {
        self.playing.set(on)
    }
}
