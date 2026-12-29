use super::*;
use gtk::{
    cairo::{Context, Format, ImageSurface, LinearGradient, RadialGradient},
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
// One mask for both moving lights. Color and music level remain dynamic.
fn light_mask() -> Option<ImageSurface> {
    let mask = ImageSurface::create(Format::A8, 512, 512).ok()?;
    let ctx = Context::new(&mask).ok()?;
    let light = RadialGradient::new(256., 256., 0., 256., 256., 256.);
    for (offset, opacity) in [(0., 1.), (0.38, 0.78), (0.73, 0.23), (1., 0.)] {
        light.add_color_stop_rgba(offset, 1., 1., 1., opacity);
    }
    ctx.set_source(&light).ok()?;
    ctx.paint().ok()?;
    Some(mask)
}

pub(super) struct Deck {
    pub picture: gtk::Picture,
    pub area: gtk::DrawingArea,
    pub level: Rc<Cell<f64>>,
    pub background: gtk::DrawingArea,
    image: Rc<RefCell<Option<Pixbuf>>>,
    color: Rc<Cell<Rgb>>,
    phase: Rc<Cell<f64>>,
    revision: Rc<Cell<u64>>,
    animation: RefCell<Option<gtk::TickCallbackId>>,
}
impl Deck {
    pub fn new() -> Self {
        let area = gtk::DrawingArea::new();
        area.set_content_height(244);
        area.set_vexpand(true);
        let image: Rc<RefCell<Option<Pixbuf>>> = Rc::default();
        let color = Rc::new(Cell::new(DEFAULT));
        let img = image.clone();
        let palette = Rc::new(Cell::new(DEFAULT));
        let current = palette.clone();
        let logo = Pixbuf::from_file_at_scale("local.volna.Player.svg", 220, 220, true).ok();
        let level = Rc::new(Cell::new(0.0f64));
        let amp = level.clone();
        let phase = Rc::new(Cell::new(0.0f64));
        let elapsed = phase.clone();
        let revision = Rc::new(Cell::new(0u64));
        let generation = revision.clone();
        let mask = light_mask();
        let cached = RefCell::new(None);
        area.set_draw_func(move |widget, c, width, height| {
            let (w, h) = (width as f64, height as f64);
            let size = (w * 0.65).min(h - 35.).min(520.).max(40.);
            let x = (w - size * 1.25) * 0.5;
            let y = (h - size) * 0.5;
            let (r, g, b) = palette.get();
            // Feather both pools to transparent before the edges of the deck.
            let t = elapsed.get();
            let energy = amp.get().clamp(0., 1.);
            let drift = (t * 0.27).sin();
            let lift = (t * 0.34).cos();
            for (px, py, rx, ry, red, green, blue, alpha) in [
                (
                    0.32 + 0.065 * drift,
                    0.48 + 0.06 * lift,
                    0.38,
                    0.44,
                    r,
                    g,
                    b,
                    0.65,
                ),
                (
                    0.70 + 0.055 * lift,
                    0.52 - 0.07 * drift,
                    0.35,
                    0.43,
                    r * 0.52 + 0.13,
                    g * 0.52 + 0.32,
                    b * 0.52 + 0.45,
                    0.51,
                ),
            ] {
                let _ = c.save();
                c.translate(w * px, h * py);
                let strength = alpha * (1. + 0.10 * energy);
                if let Some(mask) = &mask {
                    c.scale(w * rx / 256., h * ry / 256.);
                    c.rectangle(-256., -256., 512., 512.);
                    c.clip();
                    c.set_source_rgba(red, green, blue, strength);
                    let _ = c.mask_surface(mask, -256., -256.);
                } else {
                    c.scale(w * rx, h * ry);
                    let light = RadialGradient::new(0., 0., 0., 0., 0., 1.);
                    for (offset, opacity) in [(0., 1.), (0.38, 0.78), (0.73, 0.23), (1., 0.)] {
                        light.add_color_stop_rgba(offset, red, green, blue, strength * opacity);
                    }
                    let _ = c.set_source(&light);
                    let _ = c.paint();
                }
                let _ = c.restore();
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
            c.rotate(t * 0.24);
            c.translate(-cx, -cy);
            let _ = c.set_source(&record);
            let _ = c.fill();
            let _ = c.restore();
            // The grooves are concentric. Only the reflection beneath them rotates.
            let paint_face = |c: &Context| {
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
            };
            let scale = widget.scale_factor().max(1);
            let key = (width, height, scale, generation.get());
            let mut slot = cached.borrow_mut();
            if slot.as_ref().map(|(k, _)| *k) != Some(key) {
                *slot = None;
                if let Ok(surface) =
                    ImageSurface::create(Format::ARgb32, width * scale, height * scale)
                {
                    surface.set_device_scale(scale as f64, scale as f64);
                    if let Ok(ctx) = Context::new(&surface) {
                        paint_face(&ctx);
                        if ctx.status().is_ok() {
                            *slot = Some((key, surface));
                        }
                    }
                }
            }
            if let Some((_, surface)) = slot.as_ref() {
                let _ = c.set_source_surface(surface, 0., 0.);
                let _ = c.paint();
            } else {
                paint_face(c);
            }
        });
        let background = gtk::DrawingArea::new();
        let target = color.clone();
        let face = area.downgrade();
        background.set_draw_func(move |bg, c, w, h| {
            let (r, g, b) = target.get();
            let (a, d, e) = current.get();
            let mix = |x: f64, y: f64| x + (y - x) * 0.10;
            let col = (mix(a, r), mix(d, g), mix(e, b));
            current.set(col);
            if let Some(area) = face.upgrade() {
                area.queue_draw();
            }
            if (r - a).abs() + (g - d).abs() + (b - e).abs() > 0.012 {
                let weak = bg.downgrade();
                glib::timeout_add_local_once(Duration::from_millis(32), move || {
                    if let Some(bg) = weak.upgrade() {
                        bg.queue_draw();
                    }
                });
            }
            let (r, g, b) = col;
            // Rasterize the full-window gradients once per palette/size change.
            // A recorded gradient would otherwise be evaluated on every deck frame.
            let scale = bg.scale_factor().max(1);
            let draw = |c: &Context| {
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
            };
            if let Ok(surface) = ImageSurface::create(Format::ARgb32, w * scale, h * scale) {
                surface.set_device_scale(scale as f64, scale as f64);
                if let Ok(ctx) = Context::new(&surface) {
                    draw(&ctx);
                    let _ = c.set_source_surface(&surface, 0., 0.);
                    let _ = c.paint();
                    return;
                }
            }
            draw(c);
        });
        let picture = gtk::Picture::for_filename("local.volna.Player.svg");
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_can_shrink(true);
        Self {
            picture,
            level,
            background,
            area,
            image,
            color,
            phase,
            revision,
            animation: RefCell::new(None),
        }
    }
    pub fn set(&self, p: Option<Pixbuf>) {
        self.revision.set(self.revision.get().wrapping_add(1));
        self.color.set(p.as_ref().map(tint).unwrap_or(DEFAULT));
        self.background.queue_draw();
        if let Some(ref image) = p {
            self.picture
                .set_paintable(Some(&gtk::gdk::Texture::for_pixbuf(image)));
        } else {
            self.picture.set_filename(Some("local.volna.Player.svg"));
        }
        *self.image.borrow_mut() = p;
        self.area.queue_draw()
    }
    pub fn play(&self, on: bool) {
        let mut animation = self.animation.borrow_mut();
        if !on {
            if let Some(tick) = animation.take() {
                tick.remove();
            }
            return;
        }
        if animation.is_some() {
            return;
        }
        let phase = self.phase.clone();
        let last = Cell::new(None);
        *animation = Some(self.area.add_tick_callback(move |area, clock| {
            let now = clock.frame_time();
            let delta = now - last.get().unwrap_or(now);
            if last.get().is_none() || delta >= 32_000 {
                last.set(Some(now));
                // Never jump ahead after the window was hidden.
                phase.set(phase.get() + delta.clamp(0, 60_000) as f64 / 1e6);
                area.queue_draw();
            }
            glib::ControlFlow::Continue
        }));
    }
}
