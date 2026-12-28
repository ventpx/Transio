use crate::core::{Color, Rectangle};
use crate::graphics::compositor::{self, Information};
use crate::graphics::damage;
use crate::graphics::error::{self, Error};
use crate::graphics::{self, Shell, Viewport};
use crate::{Layer, Renderer, Settings};

use std::collections::VecDeque;
use std::num::NonZeroU32;

pub struct Compositor {
    context: softbuffer::Context<Box<dyn compositor::Display>>,
    settings: Settings,
}

pub struct Surface {
    window: softbuffer::Surface<
        Box<dyn compositor::Display>,
        Box<dyn compositor::Window>,
    >,
    clip_mask: Option<tiny_skia::Mask>,
    frames: VecDeque<Frame>,
    max_age: usize,
}

impl crate::graphics::Compositor for Compositor {
    type Renderer = Renderer;
    type Surface = Surface;

    async fn with_backend(
        settings: graphics::Settings,
        display: impl compositor::Display,
        _compatible_window: impl compositor::Window,
        _shell: Shell,
        backend: Option<&str>,
    ) -> Result<Self, Error> {
        match backend {
            None | Some("tiny-skia") | Some("tiny_skia") => {
                Ok(new(settings.into(), display))
            }
            Some(backend) => Err(Error::GraphicsAdapterNotFound {
                backend: "tiny-skia",
                reason: error::Reason::DidNotMatch {
                    preferred_backend: backend.to_owned(),
                },
            }),
        }
    }

    fn create_renderer(&self) -> Self::Renderer {
        Renderer::new(
            self.settings.default_font,
            self.settings.default_text_size,
        )
    }

    fn create_surface<W: compositor::Window + Clone>(
        &mut self,
        window: W,
        width: u32,
        height: u32,
    ) -> Self::Surface {
        let window = softbuffer::Surface::new(
            &self.context,
            Box::new(window.clone()) as _,
        )
        .expect("Create softbuffer surface for window");

        let mut surface = Surface {
            window,
            clip_mask: None,
            frames: VecDeque::new(),
            max_age: 1,
        };

        if width > 0 && height > 0 {
            self.configure_surface(&mut surface, width, height);
        }

        surface
    }

    fn configure_surface(
        &mut self,
        surface: &mut Self::Surface,
        width: u32,
        height: u32,
    ) {
        surface.frames.clear();
        surface.clip_mask = None;
        let (Some(w), Some(h)) =
            (NonZeroU32::new(width), NonZeroU32::new(height))
        else {
            return;
        };
        if surface.window.resize(w, h).is_err() {
            return;
        }
        surface.clip_mask = tiny_skia::Mask::new(width, height);
    }

    fn information(&self) -> Information {
        Information {
            adapter: String::from("CPU"),
            backend: String::from("tiny-skia"),
        }
    }

    fn present(
        &mut self,
        renderer: &mut Self::Renderer,
        surface: &mut Self::Surface,
        viewport: &Viewport,
        background_color: Color,
        on_pre_present: impl FnOnce(),
    ) -> Result<(), compositor::SurfaceError> {
        present(
            renderer,
            surface,
            viewport,
            background_color,
            on_pre_present,
        )
    }

    fn screenshot(
        &mut self,
        renderer: &mut Self::Renderer,
        viewport: &Viewport,
        background_color: Color,
    ) -> Vec<u8> {
        screenshot(renderer, viewport, background_color)
    }
}

pub fn new(
    settings: Settings,
    display: impl compositor::Display,
) -> Compositor {
    #[allow(unsafe_code)]
    let context = softbuffer::Context::new(Box::new(display) as _)
        .expect("Create softbuffer context");

    Compositor { context, settings }
}

// Buffer age refers to a specific presented frame, which need not be
// the latest one. Never mix its layers with a different background or DPI.
struct Frame {
    layers: Vec<Layer>,
    background: Color,
    scale: f32,
}

fn frame_damage(
    frames: &VecDeque<Frame>,
    age: u8,
    current: &[Layer],
    viewport: &Viewport,
    background: Color,
) -> Vec<Rectangle> {
    let canvas = Rectangle::with_size(viewport.logical_size());
    let previous = age.checked_sub(1).and_then(|i| frames.get(i as usize));
    let Some(frame) = previous.filter(|f| {
        f.background == background && f.scale == viewport.scale_factor()
    }) else {
        return vec![canvas];
    };

    let mut dirty = damage::diff(
        &frame.layers,
        current,
        |layer| vec![layer.bounds],
        Layer::damage,
    );
    // iced groups in logical units and discards sub-unit strips. They can
    // still contain physical pixels at fractional or high DPI.
    for r in &mut dirty {
        if r.width < 1. || r.height < 1. {
            *r = r.expand(1.);
        }
    }
    let grouped = damage::group(dirty, canvas);
    // Avoid replaying the entire scene for overlapping selection strips.
    if grouped.len() > 1
        && grouped.iter().map(Rectangle::area).sum::<f32>() >= canvas.area()
    {
        vec![canvas]
    } else {
        grouped
    }
}

pub fn present(
    renderer: &mut Renderer,
    surface: &mut Surface,
    viewport: &Viewport,
    background_color: Color,
    on_pre_present: impl FnOnce(),
) -> Result<(), compositor::SurfaceError> {
    let physical_size = viewport.physical_size();
    let clip_mask = surface
        .clip_mask
        .as_mut()
        .ok_or(compositor::SurfaceError::Outdated)?;

    let mut buffer = surface
        .window
        .buffer_mut()
        .map_err(|_| compositor::SurfaceError::Lost)?;

    if buffer.width().get() != physical_size.width
        || buffer.height().get() != physical_size.height
        || clip_mask.width() != physical_size.width
        || clip_mask.height() != physical_size.height
    {
        surface.frames.clear();
        return Err(compositor::SurfaceError::Outdated);
    }

    let age = buffer.age();
    let damage = frame_damage(
        &surface.frames,
        age,
        renderer.layers(),
        viewport,
        background_color,
    );
    if !damage.is_empty() {
        let mut pixels = tiny_skia::PixmapMut::from_bytes(
            bytemuck::cast_slice_mut(&mut buffer),
            physical_size.width,
            physical_size.height,
        )
        .ok_or(compositor::SurfaceError::Outdated)?;

        renderer.draw(
            &mut pixels,
            clip_mask,
            viewport,
            &damage,
            background_color,
        );
    }

    on_pre_present();
    #[cfg(target_os = "windows")]
    let presented = {
        let full = Rectangle::with_size(viewport.logical_size());
        let canvas = Rectangle::with_size(crate::core::Size::new(
            physical_size.width as f32,
            physical_size.height as f32,
        ));
        // Win32 softbuffer issues one BitBlt per rectangle. Expose events
        // and fragmented updates still need a full present.
        let regions = if damage.len() <= 8 && damage.first() != Some(&full) {
            damage
                .iter()
                .filter_map(|bounds| {
                    let r = crate::clip::damage(
                        *bounds * viewport.scale_factor(),
                        canvas,
                    )?
                    .snap()?;
                    Some(softbuffer::Rect {
                        x: r.x,
                        y: r.y,
                        width: NonZeroU32::new(r.width)?,
                        height: NonZeroU32::new(r.height)?,
                    })
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if regions.is_empty() {
            buffer.present()
        } else {
            buffer.present_with_damage(&regions)
        }
    };
    #[cfg(not(target_os = "windows"))]
    let presented = buffer.present();
    if presented.is_err() {
        surface.frames.clear();
        return Err(compositor::SurfaceError::Lost);
    }

    // Older or unknown ages fall back to a clean redraw rather than
    // retaining an arbitrary number of scene snapshots.
    surface.max_age = surface.max_age.max(age as usize).min(4);
    surface.frames.truncate(surface.max_age - 1);
    surface.frames.push_front(Frame {
        layers: renderer.layers().to_vec(),
        background: background_color,
        scale: viewport.scale_factor(),
    });
    Ok(())
}

pub fn screenshot(
    renderer: &mut Renderer,
    viewport: &Viewport,
    background_color: Color,
) -> Vec<u8> {
    let size = viewport.physical_size();
    let Some(mut pixels) = tiny_skia::Pixmap::new(size.width, size.height)
    else {
        return Vec::new();
    };
    let Some(mut clip_mask) = tiny_skia::Mask::new(size.width, size.height)
    else {
        return Vec::new();
    };

    renderer.draw(
        &mut pixels.as_mut(),
        &mut clip_mask,
        viewport,
        &[Rectangle::with_size(viewport.logical_size())],
        background_color,
    );

    let mut bytes = pixels.take();
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Size;

    #[test]
    fn buffer_age_selects_its_own_background_and_scale() {
        let view = Viewport::with_physical_size(Size::new(240, 180), 1.5);
        let frame = |background, scale| Frame {
            layers: Vec::new(),
            background,
            scale,
        };
        let frames = VecDeque::from([
            frame(Color::WHITE, 1.5),
            frame(Color::BLACK, 1.5),
            frame(Color::WHITE, 1.),
        ]);
        let dirty = |age, color| frame_damage(&frames, age, &[], &view, color);
        let full = vec![Rectangle::with_size(view.logical_size())];
        assert!(dirty(1, Color::WHITE).is_empty());
        assert!(dirty(2, Color::BLACK).is_empty());
        for age in [0, 2, 3, 4, 255] {
            assert_eq!(dirty(age, Color::WHITE), full);
        }
    }
}
