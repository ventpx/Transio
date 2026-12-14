//! Non-destructive edits in source pixel coordinates. The undo stack never
//! owns the source bitmap, and an entire drag is one operation.
use iced::{Point, Rectangle, Vector};
use image::{Pixel, Rgba, RgbaImage, imageops};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tiny_skia as sk;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Box,
    Oval,
    Arrow,
    Line,
    Dashed,
    Pen,
    Highlight,
    Mosaic,
    MosaicBox,
    Number,
    Text,
}
impl Tool {
    pub fn is_line(self) -> bool {
        matches!(self, Self::Arrow | Self::Line | Self::Dashed)
    }
    pub fn is_mosaic(self) -> bool {
        matches!(self, Self::Mosaic | Self::MosaicBox)
    }
}

pub fn brush_radius(width: f32) -> f32 {
    width * 5.
}

pub const TOOLS: [Tool; 9] = [
    Tool::Select,
    Tool::Box,
    Tool::Oval,
    Tool::Arrow,
    Tool::Pen,
    Tool::Highlight,
    Tool::Mosaic,
    Tool::Number,
    Tool::Text,
];
pub const COLORS: [u32; 7] = [
    0xff3b30, 0xff9500, 0xffcc00, 0x34c759, 0x007aff, 0x19191c, 0xffffff,
];

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub tool: Tool,
    pub points: Vec<Point>,
    pub color: u32,
    pub width: f32,
    pub angle: f32,
    pub bend: f32,
    pub text: String,
}
pub fn rect(a: Point, b: Point) -> Rectangle {
    Rectangle {
        x: a.x.min(b.x),
        y: a.y.min(b.y),
        width: (a.x - b.x).abs(),
        height: (a.y - b.y).abs(),
    }
}

impl Mark {
    pub fn bounds(&self) -> Rectangle {
        let a = self.points[0];
        if self.tool == Tool::Text {
            let size = self.width * 6.;
            return Rectangle {
                x: a.x,
                y: a.y,
                width: text_size(&self.text, size).max(size),
                height: size * 1.4,
            };
        }
        let mut min = a;
        let mut max = a;
        for p in &self.points {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        if self.tool == Tool::Number || self.tool.is_line() {
            let c = self.control();
            min.y = min.y.min(c.y);
            max.y = max.y.max(c.y);
            min.x = min.x.min(c.x);
            max.x = max.x.max(c.x);
        }
        rect(min, max)
    }
    fn control(&self) -> Point {
        let [a, b] = [self.points[0], self.points[1]];
        a + (b - a) * 0.5 + Vector::new(a.y - b.y, b.x - a.x) * self.bend
    }
    fn transform(&self, scale: f32) -> sk::Transform {
        let c = self.bounds().center();
        sk::Transform::from_rotate_at(self.angle, c.x, c.y).post_scale(scale, scale)
    }
    pub fn hit(&self, p: Point, tol: f32) -> bool {
        let b = self.bounds();
        let mut q = sk::Point::from_xy(p.x, p.y);
        sk::Transform::from_rotate_at(-self.angle, b.center_x(), b.center_y()).map_point(&mut q);
        let probe = Point::new(q.x, q.y);
        let distance = |a: Point, b: Point| {
            let v = b - a;
            let d = probe - a;
            let t = (d.x * v.x + d.y * v.y) / (v.x * v.x + v.y * v.y).max(f32::EPSILON);
            probe.distance(a + v * t.clamp(0., 1.))
        };
        if self.tool == Tool::Mosaic {
            return self
                .points
                .windows(2)
                .any(|s| distance(s[0], s[1]) <= brush_radius(self.width) + tol);
        }
        if self.tool.is_line() {
            let (a, b) = (self.points[0], self.points[1]);
            if self.tool == Tool::Arrow && probe.distance(b) <= tol + self.width * 3. {
                return true;
            }
            if self.bend == 0. {
                return distance(a, b) <= tol + self.width;
            }
            let c = self.control();
            let mut previous = a;
            return (1..=48).any(|i| {
                let t = i as f32 / 48.;
                let point = a + (c - a) * (2. * t * (1. - t)) + (b - a) * (t * t);
                let hit = distance(previous, point) <= tol + self.width;
                previous = point;
                hit
            });
        }
        let margin = tol + self.width * if self.tool == Tool::Number { 4. } else { 1. };
        b.expand(margin).contains(Point::new(q.x, q.y))
    }

    fn draw(&self, map: &mut sk::Pixmap, scale: f32) {
        let t = self.transform(scale);
        let [_, r, g, b] = self.color.to_be_bytes();
        let mut ink = sk::Paint::default();
        ink.set_color_rgba8(
            r,
            g,
            b,
            if self.tool == Tool::Highlight {
                90
            } else {
                255
            },
        );
        let stroke = sk::Stroke {
            width: self.width * if self.tool == Tool::Highlight { 5. } else { 1. },
            dash: if self.tool == Tool::Dashed {
                sk::StrokeDash::new(vec![self.width * 3.5, self.width * 2.5], 0.)
            } else {
                None
            },
            line_cap: sk::LineCap::Round,
            line_join: sk::LineJoin::Round,
            ..Default::default()
        };
        let a = self.points[0];
        let end = self.points[1];
        let bounds = self.bounds();
        let mut path = sk::PathBuilder::new();
        match self.tool {
            Tool::Select => return,
            Tool::Box | Tool::Oval | Tool::MosaicBox => {
                let Some(area) =
                    sk::Rect::from_xywh(bounds.x, bounds.y, bounds.width, bounds.height)
                else {
                    return;
                };
                if self.tool == Tool::MosaicBox {
                    mosaic(map, sk::PathBuilder::from_rect(area), t, self.width * scale);
                    return;
                }
                if self.tool == Tool::Box {
                    path.push_rect(area)
                } else {
                    path.push_oval(area)
                }
            }
            Tool::Pen | Tool::Highlight | Tool::Mosaic => {
                path.move_to(a.x, a.y);
                for p in self.points.iter().skip(1) {
                    path.line_to(p.x, p.y)
                }
            }
            Tool::Arrow | Tool::Line | Tool::Dashed | Tool::Number => {
                let c = self.control();
                path.move_to(a.x, a.y);
                path.quad_to(c.x, c.y, end.x, end.y);
                if self.tool == Tool::Arrow {
                    let angle = (end.y - c.y).atan2(end.x - c.x);
                    for delta in [-0.5, 0.5] {
                        path.move_to(end.x, end.y);
                        path.line_to(
                            end.x - self.width * 4. * (angle + delta).cos(),
                            end.y - self.width * 4. * (angle + delta).sin(),
                        );
                    }
                }
            }
            Tool::Text => {}
        }
        if self.tool == Tool::Mosaic {
            let radius = brush_radius(self.width);
            let outline = if bounds.width == 0. && bounds.height == 0. {
                sk::PathBuilder::from_circle(a.x, a.y, radius)
            } else {
                path.finish().and_then(|p| {
                    p.stroke(
                        &sk::Stroke {
                            width: radius * 2.,
                            ..stroke
                        },
                        scale,
                    )
                })
            };
            if let Some(outline) = outline {
                mosaic(map, outline, t, self.width * scale);
            }
            return;
        }
        if let Some(path) = path.finish() {
            map.stroke_path(&path, &ink, &stroke, t, None);
        }
        let number = self.tool == Tool::Number;
        if number && let Some(circle) = sk::PathBuilder::from_circle(a.x, a.y, self.width * 3.8) {
            map.fill_path(&circle, &ink, sk::FillRule::Winding, t, None);
        }
        if number || self.tool == Tool::Text {
            let rgb = if !number {
                [r, g, b]
            } else if r as u16 * 3 + g as u16 * 6 + b as u16 > 1500 {
                [12; 3]
            } else {
                [255; 3]
            };
            let size = self.width * if number { 4.4 } else { 6. };
            if let Some(glyphs) = label(&self.text, size, rgb) {
                let p = if number {
                    a - Vector::new(glyphs.width() as f32 / 2., glyphs.height() as f32 / 2.)
                } else {
                    a
                };
                map.draw_pixmap(
                    p.x.round() as i32,
                    p.y.round() as i32,
                    glyphs.as_ref(),
                    &sk::PixmapPaint {
                        quality: sk::FilterQuality::Bilinear,
                        ..Default::default()
                    },
                    t,
                    None,
                );
            }
        }
    }
}

// Clip a continuous stroke (or rotated box) to a small binary mask. Anchor
// tiles to the image so extending a stroke never shifts existing pixels.
fn mosaic(map: &mut sk::Pixmap, outline: sk::Path, t: sk::Transform, width: f32) {
    let Some(path) = outline.transform(t) else {
        return;
    };
    let b = path.bounds();
    let step = (width * 3.).round().max(3.) as u32;
    let left = b.left() as u32 / step * step;
    let top = b.top() as u32 / step * step;
    let right = map.width().min(b.right().ceil() as u32);
    let bottom = map.height().min(b.bottom().ceil() as u32);
    if right <= left || bottom <= top {
        return;
    }
    let Some(mut mask) = sk::Mask::new(right - left, bottom - top) else {
        return;
    };
    mask.fill_path(
        &path,
        sk::FillRule::Winding,
        false,
        sk::Transform::from_translate(-(left as f32), -(top as f32)),
    );
    let w = map.width();
    let h = map.height();
    let pixels = map.pixels_mut();
    for y in (top..bottom).step_by(step as usize) {
        for x in (left..right).step_by(step as usize) {
            let color =
                pixels[((y + step / 2).min(h - 1) * w + (x + step / 2).min(w - 1)) as usize];
            for j in y..bottom.min(y + step) {
                for i in x..right.min(x + step) {
                    if mask.data()[((j - top) * mask.width() + i - left) as usize] != 0 {
                        pixels[(j * w + i) as usize] = color;
                    }
                }
            }
        }
    }
}

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache};
thread_local! {
    static FONTS:std::cell::RefCell<(FontSystem,SwashCache)>=std::cell::RefCell::new((FontSystem::new(),SwashCache::new()));
}
fn layout(fonts: &mut FontSystem, text: &str, size: f32) -> (Buffer, f32) {
    let mut buf = Buffer::new(fonts, Metrics::new(size, size * 1.35));
    buf.set_text(fonts, text, &Attrs::new(), Shaping::Advanced, None);
    buf.shape_until_scroll(fonts, false);
    let width = buf.layout_runs().map(|r| r.line_w).fold(0., f32::max);
    (buf, width)
}
fn text_size(text: &str, size: f32) -> f32 {
    FONTS.with_borrow_mut(|(fonts, _)| layout(fonts, text, size).1)
}
fn label(text: &str, size: f32, [r, g, b]: [u8; 3]) -> Option<sk::Pixmap> {
    FONTS.with_borrow_mut(|(fonts, cache)| {
        let (buf, width) = layout(fonts, text, size);
        let mut map = sk::Pixmap::new(
            (width.ceil() as u32 + 2).min(16384),
            (size * 1.35).ceil() as u32,
        )?;
        let stride = map.width() as usize;
        buf.draw(
            fonts,
            cache,
            cosmic_text::Color::rgb(r, g, b),
            |x, y, _, _, c| {
                if x >= 0 && y >= 0 && x < map.width() as i32 && y < map.height() as i32 {
                    map.pixels_mut()[y as usize * stride + x as usize] =
                        sk::ColorU8::from_rgba(c.r(), c.g(), c.b(), c.a()).premultiply()
                }
            },
        );
        Some(map)
    })
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Background {
    #[default]
    None,
    Twilight,
    Sunset,
    Wallpaper,
    Blur,
}

// Only the corner squares need clipping. Use pixel-centre coverage and
// clear RGB as well as alpha outside the path for lossless PNG/TIFF output.
fn round_corners(image: &mut RgbaImage, radius: f32) {
    let (w, h) = image.dimensions();
    let r = radius.min(w.min(h) as f32 / 2.);
    for y in 0..r.ceil() as u32 {
        for x in 0..r.ceil() as u32 {
            let coverage = (r + 0.5 - (r - x as f32 - 0.5).hypot(r - y as f32 - 0.5)).clamp(0., 1.);
            if coverage >= 1. {
                continue;
            }
            for (u, v) in [
                (x, y),
                (w - 1 - x, y),
                (x, h - 1 - y),
                (w - 1 - x, h - 1 - y),
            ] {
                let p = &mut image[(u, v)];
                p[3] = (p[3] as f32 * coverage).round() as u8;
                if p[3] == 0 {
                    *p = Rgba([0; 4]);
                }
            }
        }
    }
}

fn fill(source: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    image::DynamicImage::ImageRgba8(source.clone())
        .resize_to_fill(w, h, imageops::FilterType::Triangle)
        .into_rgba8()
}

fn blurred(source: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    // Downsample before filtering so the blur looks consistent at preview
    // and export scale. Use the edited pixels, including any redactions.
    let ratio = (256. / source.width().max(source.height()) as f32).min(1.);
    let small = imageops::resize(
        source,
        (source.width() as f32 * ratio).round().max(1.) as u32,
        (source.height() as f32 * ratio).round().max(1.) as u32,
        imageops::FilterType::Triangle,
    );
    let sigma = (small.width().min(small.height()) as f32 * 0.11).clamp(1., 20.);
    fill(&imageops::fast_blur(&small, sigma), w, h)
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Design {
    pub selection: Option<Rectangle>,
    pub marks: Vec<Mark>,
    pub style: Beautify,
}

// Only these preferences survive the editing session. Never serialize
// source pixels, crops, annotations or the wallpaper itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Beautify {
    pub padding: u32,
    pub background: Background,
    pub radius: Option<u32>,
    pub outer_radius: u32,
    pub shadow: bool,
}

impl Default for Beautify {
    fn default() -> Self {
        Self {
            padding: 48,
            background: Background::None,
            radius: None,
            outer_radius: 20,
            shadow: true,
        }
    }
}

impl Beautify {
    pub fn bounded(self) -> Self {
        Self {
            padding: self.padding.min(320),
            radius: self.radius.map(|r| r.min(320)),
            outer_radius: self.outer_radius.min(320),
            ..self
        }
    }
    pub fn available(mut self, has_wallpaper: bool) -> Self {
        if self.background == Background::Wallpaper && !has_wallpaper {
            self.background = Background::None;
        }
        self
    }
    pub fn radius(&self) -> u32 {
        self.radius
            .unwrap_or(if self.background == Background::None {
                0
            } else {
                16
            })
    }
}

impl Design {
    pub fn render(&self, base: &RgbaImage, scale: f32, wall: Option<&RgbaImage>) -> RgbaImage {
        let (w, h) = base.dimensions();
        let mut image = base.clone();
        if !self.marks.is_empty() {
            let mut map = sk::Pixmap::new(w, h).expect("valid image dimensions");
            for (dst, src) in map.pixels_mut().iter_mut().zip(base.pixels()) {
                let [r, g, b, a] = src.0;
                *dst = sk::ColorU8::from_rgba(r, g, b, a).premultiply();
            }
            for m in &self.marks {
                m.draw(&mut map, scale)
            }
            for (dst, src) in image.pixels_mut().zip(map.pixels()) {
                let c = src.demultiply();
                *dst = Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
            }
        }
        let style = self.style.available(wall.is_some());
        if style.background == Background::None {
            round_corners(&mut image, style.radius() as f32 * scale);
            return image;
        }
        let pad = (style.padding as f32 * scale).round() as u32;
        let (ow, oh) = (w + 2 * pad, h + 2 * pad);
        let mut out = match style.background {
            Background::Blur => blurred(&image, ow, oh),
            Background::Wallpaper => fill(wall.expect("available wallpaper"), ow, oh),
            Background::None => unreachable!(),
            Background::Twilight | Background::Sunset => {
                let (a, b) = if style.background == Background::Sunset {
                    ([255., 194., 140.], [205., 80., 143.])
                } else {
                    ([96., 183., 254.], [105., 67., 192.])
                };
                RgbaImage::from_fn(ow, oh, |x, y| {
                    let t = (x as f32 / ow as f32 + y as f32 / oh as f32) * 0.5;
                    let c = |i: usize| (a[i] * (1. - t) + b[i] * t) as u8;
                    Rgba([c(0), c(1), c(2), 255])
                })
            }
        };
        let radius = (style.radius() as f32 * scale).min(w.min(h) as f32 / 2.);
        let distance = |x: f32, y: f32| {
            let dx = (x - w as f32 / 2.).abs() - w as f32 / 2. + radius;
            let dy = (y - h as f32 / 2.).abs() - h as f32 / 2. + radius;
            (dx.max(0.).powi(2) + dy.max(0.).powi(2)).sqrt() + dx.max(dy).min(0.) - radius
        };
        for (x, y, px) in out.enumerate_pixels_mut() {
            let (u, v) = (x as f32 - pad as f32 + 0.5, y as f32 - pad as f32 + 0.5);
            if style.shadow {
                let d = distance(u, v - 8. * scale).max(0.) / (18. * scale);
                px.blend(&Rgba([0, 0, 0, (70. * (-d * d).exp()) as u8]));
            }
            if u >= 0. && v >= 0. && u < w as f32 && v < h as f32 {
                let mut fg = *image.get_pixel(u as u32, v as u32);
                fg[3] = (fg[3] as f32 * (0.5 - distance(u, v)).clamp(0., 1.)) as u8;
                px.blend(&fg);
            }
        }
        round_corners(&mut out, style.outer_radius as f32 * scale);
        out
    }
}

#[derive(Default)]
pub struct Editor {
    pub design: Design,
    pub tool: Tool,
    pub selected: Option<usize>,
    pub color: u32,
    pub width: f32,
    pub wallpaper: Option<Arc<RgbaImage>>,
    undo: Vec<Design>,
    redo: Vec<Design>,
    drag: Option<(Point, bool)>,
    moved: bool,
}
impl Editor {
    pub fn new(width: f32) -> Self {
        Self {
            width,
            color: COLORS[0],
            ..Default::default()
        }
    }
    pub fn selected(&self) -> Option<&Mark> {
        self.design.marks.get(self.selected?)
    }
    pub fn checkpoint(&mut self) {
        if self.undo.last() != Some(&self.design) {
            if self.undo.len() >= 64 {
                self.undo.remove(0);
            }
            self.undo.push(self.design.clone());
        }
        self.redo.clear();
    }
    pub fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(state) = from.pop() {
            to.push(std::mem::replace(&mut self.design, state));
            self.selected = None;
            self.drag = None;
        }
    }
    pub fn start(&mut self, p: Point, tol: f32) {
        let hit = if matches!(self.tool, Tool::Text | Tool::Select) {
            self.design
                .marks
                .iter()
                .rposition(|m| (self.tool == Tool::Select || m.tool == Tool::Text) && m.hit(p, tol))
        } else {
            None
        };
        let select = self.tool == Tool::Select || hit.is_some();
        if select {
            self.selected = hit;
            if let Some(m) = self.selected() {
                let (width, color) = (m.width, m.color);
                self.width = width;
                self.color = color;
            } else {
                return;
            }
        }
        if !select {
            self.checkpoint();
            let text = if self.tool == Tool::Number {
                (self
                    .design
                    .marks
                    .iter()
                    .filter_map(|m| {
                        m.text
                            .parse::<u32>()
                            .ok()
                            .filter(|_| m.tool == Tool::Number)
                    })
                    .max()
                    .unwrap_or(0)
                    + 1)
                .to_string()
            } else {
                String::new()
            };
            self.selected = Some(self.design.marks.len());
            self.design.marks.push(Mark {
                tool: self.tool,
                points: vec![p, p],
                color: self.color,
                width: self.width,
                angle: 0.,
                bend: 0.,
                text,
            });
        }
        self.drag = Some((p, select));
        self.moved = false;
    }
    pub fn grab_text(&mut self, p: Point) {
        self.drag = Some((p, true));
        self.moved = false;
    }
    pub fn motion(&mut self, p: Point) {
        let (Some((prev, moving)), Some(i)) = (self.drag, self.selected) else {
            return;
        };
        if p == prev {
            return;
        }
        if moving && !self.moved {
            self.checkpoint();
            self.moved = true;
        }
        let m = &mut self.design.marks[i];
        if moving || m.tool == Tool::Text {
            for q in &mut m.points {
                *q += p - prev
            }
        } else if matches!(m.tool, Tool::Pen | Tool::Highlight | Tool::Mosaic) {
            m.points.push(p)
        } else {
            m.points[1] = p
        }
        self.drag = Some((p, moving));
    }
    pub fn finish(&mut self) {
        if let Some((_, moving)) = self.drag.take()
            && !moving
            && let Some(m) = self.selected()
            && !matches!(m.tool, Tool::Text | Tool::Number | Tool::Mosaic)
            && m.bounds().width.max(m.bounds().height) < 1.
        {
            self.design.marks.pop();
            self.selected = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draw(t: Tool) -> Editor {
        let mut e = Editor::new(4.);
        e.tool = t;
        e.start(Point::new(30., 30.), 2.);
        if t == Tool::Text {
            e.design.marks[0].text = "Transio".into()
        } else {
            e.motion(Point::new(85., 65.));
            e.motion(Point::new(130., 90.));
        }
        e.finish();
        e
    }
    #[test]
    fn all_tools_render_without_touching_input() {
        let input = RgbaImage::from_fn(180, 125, |x, y| Rgba([x as u8, y as u8, 75, 255]));
        let original = input.clone();
        for tool in TOOLS
            .into_iter()
            .skip(1)
            .chain([Tool::MosaicBox, Tool::Line, Tool::Dashed])
        {
            let mut e = draw(tool);
            let out = e.design.render(&input, 1., None);
            assert_ne!(out.as_raw(), original.as_raw(), "{tool:?}");
            e.design.marks[0].angle = 30.;
            assert_ne!(
                out.as_raw(),
                e.design.render(&input, 1., None).as_raw(),
                "{tool:?}"
            );
            e.history(false);
            assert_eq!(e.design.render(&input, 1., None), original);
            e.history(true);
            assert_eq!(e.design.marks.len(), 1);
        }
        assert_eq!(input, original)
    }
    #[test]
    fn mosaic_follows_fast_strokes_and_leaves_unpainted_interior_intact() {
        let input = RgbaImage::from_fn(150, 150, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        let mut ed = Editor::new(3.);
        ed.tool = Tool::Mosaic;
        ed.start(Point::new(10., 10.), 0.);
        ed.motion(Point::new(130., 10.));
        ed.motion(Point::new(130., 130.));
        ed.finish();
        let painted = ed.design.render(&input, 1., None);
        for i in 10..=130 {
            assert_ne!(painted[(i, 10)], input[(i, 10)]);
            assert_ne!(painted[(129, i)], input[(129, i)]);
        }
        assert_eq!(painted[(55, 70)], input[(55, 70)]);
        let m = ed.selected().unwrap();
        assert!(!m.hit(Point::new(55., 70.), 1.));
        assert!(m.hit(Point::new(65., 12.), 1.));
        ed.start(Point::new(55., 70.), 0.);
        ed.finish();
        assert_ne!(
            ed.design.render(&input, 1., None)[(55, 70)],
            input[(55, 70)]
        );
        ed.history(false);
        assert_eq!(ed.design.render(&input, 1., None), painted);
        ed.history(false);
        assert_eq!(ed.design.render(&input, 1., None), input);
    }

    #[test]
    fn dragging_is_one_checkpoint_and_click_preserves_redo() {
        let mut e = draw(Tool::Arrow);
        let original = e.design.clone();
        e.tool = Tool::Select;
        let p = Point::new(50., 40.);
        e.start(p, 2.);
        e.motion(Point::new(55., 43.));
        e.motion(Point::new(60., 65.));
        e.finish();
        let moved = e.design.clone();
        assert_eq!(moved.marks[0].points[0], Point::new(40., 55.));
        e.history(false);
        assert_eq!(e.design, original);
        e.start(p, 2.);
        e.finish();
        e.history(true);
        assert_eq!(e.design, moved);
    }
    #[test]
    fn plain_and_styled_corners_round_the_exported_alpha() {
        let source = RgbaImage::from_pixel(120, 80, Rgba([210, 80, 80, 255]));
        let mut d = Design::default();
        assert_eq!(d.render(&source, 1., None), source);
        d.style.radius = Some(16);
        let plain = d.render(&source, 1., None);
        assert_eq!(plain.dimensions(), source.dimensions());
        assert_eq!(plain[(0, 0)].0, [0; 4]);
        assert_eq!(plain[(80, 0)], source[(80, 0)]);
        assert!(plain.pixels().any(|p| p[3] > 0 && p[3] < 255));
        d.style.background = Background::Twilight;
        d.style.padding = 12;
        d.style.outer_radius = 24;
        let framed = d.render(&source, 1., None);
        assert_eq!(framed.dimensions(), (144, 104));
        for (x, y) in [(0, 0), (143, 0), (0, 103), (143, 103)] {
            assert_eq!(framed[(x, y)].0, [0; 4]);
        }
        assert_ne!(framed[(12, 12)], source[(0, 0)]);
        assert_eq!(framed[(70, 40)], source[(58, 28)]);
        for result in [plain, framed] {
            for fmt in [image::ImageFormat::Png, image::ImageFormat::Tiff] {
                let bytes = super::super::native::encode(&result, fmt).unwrap();
                assert_eq!(
                    image::load_from_memory(&bytes).unwrap().into_rgba8(),
                    result
                );
            }
        }
    }
    #[test]
    fn blur_uses_the_current_image_and_preserves_foreground_detail() {
        let source = RgbaImage::from_fn(160, 100, |x, _| {
            Rgba([if x < 80 { 255 } else { 0 }, 0, 30, 255])
        });
        let design = Design {
            style: Beautify {
                background: Background::Blur,
                padding: 20,
                outer_radius: 15,
                ..Default::default()
            },
            ..Default::default()
        };
        let out = design.render(&source, 1., None);
        assert!(out[(100, 5)][0] > 50 && out[(100, 5)][0] < 200);
        assert_eq!(out[(99, 70)][0], 255);
        assert_eq!(out[(100, 70)][0], 0);
        assert_eq!(out[(0, 0)][3], 0);
        let other = RgbaImage::from_pixel(160, 100, Rgba([0, 200, 0, 255]));
        assert_ne!(out[(100, 5)], design.render(&other, 1., None)[(100, 5)]);
    }
    #[test]
    fn line_styles_have_distinct_heads_and_gaps() {
        let blank = RgbaImage::from_pixel(200, 100, Rgba([255; 4]));
        let mut editor = Editor::new(4.);
        editor.tool = Tool::Arrow;
        editor.start(Point::new(10., 50.), 0.);
        editor.motion(Point::new(190., 50.));
        editor.finish();
        let arrow = editor.design.render(&blank, 1., None);
        editor.design.marks[0].tool = Tool::Line;
        let line = editor.design.render(&blank, 1., None);
        editor.design.marks[0].tool = Tool::Dashed;
        let dashed = editor.design.render(&blank, 1., None);
        assert_ne!(arrow[(177, 43)], line[(177, 43)]);
        editor.design.marks[0].bend = 0.4;
        assert!(editor.design.marks[0].hit(Point::new(100., 86.), 2.));
        assert!(!editor.design.marks[0].hit(Point::new(100., 50.), 2.));
        assert!((10..190).all(|x| line[(x, 50)] != blank[(x, 50)]));
        let gaps = (10..190)
            .filter(|&x| dashed[(x, 50)] == blank[(x, 50)])
            .count();
        assert!((30..130).contains(&gaps));
    }
    #[test]
    fn style_is_composited_at_export_size() {
        let input = RgbaImage::from_pixel(40, 30, Rgba([255; 4]));
        let wall = RgbaImage::from_pixel(40, 30, Rgba([55, 70, 85, 255]));
        let mut design = Design {
            style: Beautify {
                background: Background::Wallpaper,
                radius: Some(7),
                padding: 10,
                outer_radius: 0,
                shadow: false,
            },
            ..Default::default()
        };
        let out = design.render(&input, 1., Some(&wall));
        assert_eq!(out.dimensions(), (60, 50));
        assert_eq!(out.get_pixel(10, 10), wall.get_pixel(0, 0));
        assert_eq!(out.get_pixel(30, 25), input.get_pixel(0, 0));
        design.style.shadow = true;
        assert!(design.render(&input, 1., Some(&wall)).get_pixel(30, 43)[0] < 55);
        design.style.background = Background::Twilight;
        let gradient = design.render(&input, 1., None);
        assert_ne!(gradient.get_pixel(0, 0), gradient.get_pixel(59, 49));
    }
}
