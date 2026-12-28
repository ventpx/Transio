// Exercise actual hit testing through the layered iced widgets. Recreate the
// view between events, as the daemon does on every published edit.
use super::*;
use iced::advanced::{Layout, Shell, clipboard, layout, widget::Tree};

struct Fixture {
    id: Id,
    studio: Studio,
    tree: Tree,
    renderer: iced::Renderer,
    cfg: Config,
}
impl Fixture {
    fn new() -> Self {
        Self::with_config(Config {
            enabled: true,
            ..Default::default()
        })
    }
    fn with_config(cfg: Config) -> Self {
        let mut studio = Studio::default();
        let screen = Screen {
            monitor: 0,
            bounds: Rectangle::with_size(Size::new(900., 680.)),
            windows: vec![],
            pixels: Arc::new(RgbaImage::from_fn(1800, 1360, |x, y| {
                ::image::Rgba([x as u8, y as u8, 0, 255])
            })),
        };
        let _ = studio.update(
            Action::Loaded(Ok(Some(Source::Screens(vec![screen])))),
            &cfg,
        );
        let id = *studio.screens.keys().next().unwrap();
        let _ = studio.update(
            Action::Chosen(
                id,
                Rectangle {
                    x: 190.,
                    y: 85.,
                    width: 674.,
                    height: 380.,
                },
            ),
            &cfg,
        );
        Self {
            id,
            studio,
            tree: Tree::empty(),
            renderer: iced::Renderer::new(iced::Font::DEFAULT, iced::Pixels(14.)),
            cfg,
        }
    }
    fn session(&self) -> &Session {
        self.studio.session.as_ref().unwrap()
    }
    fn edit(&mut self, e: Edit) {
        self.studio.session.as_mut().unwrap().edit(e).unwrap();
    }
    fn messages(&mut self, event: iced::Event, p: Point) -> Vec<Action> {
        let mut view = self.studio.view(self.id, &self.cfg, true, true);
        self.tree.diff(view.as_widget());
        let bounds = Rectangle::with_size(Size::new(900., 680.));
        let layout = view.as_widget_mut().layout(
            &mut self.tree,
            &self.renderer,
            &layout::Limits::new(Size::ZERO, bounds.size()),
        );
        let mut messages = vec![];
        view.as_widget_mut().update(
            &mut self.tree,
            &event,
            Layout::new(&layout),
            mouse::Cursor::Available(p),
            &self.renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &bounds,
        );
        messages
    }
    fn mouse(&mut self, event: mouse::Event, p: Point) {
        for msg in self.messages(iced::Event::Mouse(event), p) {
            let _ = self.studio.update(msg, &self.cfg);
        }
    }
    fn drag(&mut self, a: Point, b: Point) {
        self.mouse(mouse::Event::CursorMoved { position: a }, a);
        self.mouse(mouse::Event::ButtonPressed(mouse::Button::Left), a);
        for f in [0.5, 1.] {
            let position = a + (b - a) * f;
            self.mouse(mouse::Event::CursorMoved { position }, position);
        }
        self.mouse(mouse::Event::ButtonReleased(mouse::Button::Left), b);
    }
}

#[test]
fn loupe_shows_original_pixels_over_the_toolbar() {
    use iced::advanced::{Renderer as _, renderer::Headless};
    let mut f = Fixture::new();
    let p = Point::new(428., 400.);
    let mut view = f.studio.view(f.id, &f.cfg, true, true);
    let bounds = Rectangle::with_size(Size::new(900., 680.));
    f.tree.diff(view.as_widget());
    let layout = view.as_widget_mut().layout(
        &mut f.tree,
        &f.renderer,
        &layout::Limits::new(Size::ZERO, bounds.size()),
    );
    f.renderer.reset(bounds);
    view.as_widget().draw(
        &f.tree,
        &mut f.renderer,
        &Theme::new(iced::Theme::Dark),
        &Default::default(),
        Layout::new(&layout),
        mouse::Cursor::Available(p),
        &bounds,
    );
    let rgba = f.renderer.screenshot(Size::new(900, 680), 1., Color::BLACK);
    // The first cell of the row below the crosshair overlaps the toolbar.
    let i = (480 * 900 + 467) * 4;
    let expected = f.session().base.get_pixel(476 - 9, 630 + 1);
    assert_eq!(rgba[i..i + 4], expected.0);
}

#[test]
fn toolbar_opens_properties_on_first_click_and_preserves_manual_collapse() {
    let mut f = Fixture::new();
    assert_eq!(f.session().panel, None);
    let at = toolbar_position(
        Size::new(900., 680.),
        f.session().region.unwrap().rect,
        640.,
    );
    let button = |index: usize| at + iced::Vector::new(22. + 34. * index as f32, 21.);
    for (index, tool) in document::TOOLS.into_iter().enumerate() {
        let p = button(index);
        f.drag(p, p);
        assert_eq!(f.session().editor.tool, tool);
        assert_eq!(f.session().panel, Some(Panel::Properties), "{tool:?}");
    }

    f.edit(Edit::Toggle(Panel::Style));
    let pen = button(4);
    f.drag(pen, pen);
    f.drag(Point::new(320., 200.), Point::new(540., 200.));
    assert_eq!(f.session().panel, Some(Panel::Properties));
    f.drag(pen, pen);
    assert_eq!(f.session().panel, None);
    f.drag(Point::new(320., 250.), Point::new(540., 250.));
    assert_eq!(f.session().panel, None);
    f.drag(pen, pen);
    assert_eq!(f.session().panel, Some(Panel::Properties));
}

#[test]
fn select_tool_keeps_all_eight_handles_and_toolbar_across_relayouts() {
    let mut f = Fixture::new();
    assert_eq!(f.session().editor.tool, Tool::Select);
    // Padding changes the preview aspect ratio but not the selected screen pixels.
    f.edit(Edit::Background(Background::Blur));
    for (dx, dy) in [
        (-1, 0),
        (1, 0),
        (-1, -1),
        (1, -1),
        (-1, 1),
        (1, 1),
        (0, -1),
        (0, 1),
    ] {
        let old = f.session().region.unwrap().rect;
        let start = Point::new(
            old.center_x() + old.width * dx as f32 / 2.,
            old.center_y() + old.height * dy as f32 / 2.,
        );
        let step = iced::Vector::new(-6. * dx as f32, -4. * dy as f32);
        f.mouse(mouse::Event::CursorMoved { position: start }, start);
        f.mouse(mouse::Event::ButtonPressed(mouse::Button::Left), start);
        let mut expected = old;
        for n in 1..=3 {
            expected.x += step.x.max(0.);
            expected.y += step.y.max(0.);
            expected.width -= step.x.abs();
            expected.height -= step.y.abs();
            let position = start + step * n as f32;
            f.mouse(mouse::Event::CursorMoved { position }, position);
            assert_eq!(f.session().resizing, Some(expected), "drag ({dx}, {dy})");
        }
        f.mouse(
            mouse::Event::ButtonReleased(mouse::Button::Left),
            start + step * 3.,
        );
        assert!(f.session().resizing.is_none());
        assert_eq!(f.session().region.unwrap().rect, expected);
        let at = toolbar_position(Size::new(900., 680.), expected, 640.);
        let button = at + iced::Vector::new(56., 21.);
        f.drag(button, button);
        assert_eq!(f.session().editor.tool, Tool::Box);
        f.edit(Edit::Tool(Tool::Select));
    }
}

#[test]
fn resize_rebuilds_retina_crop_and_offsets_annotations_once() {
    let mut f = Fixture::new();
    f.edit(Edit::Tool(Tool::Arrow));
    f.drag(Point::new(280., 160.), Point::new(450., 240.));
    let before = f.session().editor.design.clone();
    assert_eq!(before.marks[0].points[0], Point::new(180., 150.));
    f.drag(Point::new(190., 85.), Point::new(110., 60.));
    let s = f.session();
    assert!(s.resizing.is_none());
    assert_eq!(s.base.dimensions(), (1508, 810));
    assert_eq!(s.base[(0, 0)].0, [220, 120, 0, 255]);
    assert_eq!(s.editor.design.marks[0].points[0], Point::new(340., 200.));
    f.edit(Edit::Undo(false));
    assert_eq!(f.session().editor.design, before);
    assert_eq!(f.session().base.dimensions(), (1348, 760));
    f.edit(Edit::Undo(true));
    assert_eq!(f.session().base.dimensions(), (1508, 810));
}

#[test]
fn inline_text_grip_moves_the_same_custom_colored_mark() {
    let mut f = Fixture::new();
    f.edit(Edit::Tool(Tool::Text));
    let at = Point::new(340., 150.);
    f.drag(at, at);
    f.edit(Edit::Text("你好".into()));
    f.edit(Edit::Hex("#1c77d5".into()));
    assert_eq!(f.session().editing_text().unwrap().text, "你好");
    f.drag(Point::new(330., 158.), Point::new(376., 170.));
    let mark = f.session().editing_text().unwrap();
    assert_eq!(mark.points[0], Point::new(392., 154.));
    assert_eq!(mark.color, 0x1c77d5);
    assert_eq!(f.session().editor.design.marks.len(), 1);
    f.edit(Edit::CommitText);
    assert!(f.session().editing_text().is_none());
    f.drag(Point::new(390., 166.), Point::new(400., 180.));
    assert_eq!(f.session().editor.design.marks.len(), 1);
    assert_eq!(
        f.session().editing_text().unwrap().points[0],
        Point::new(412., 182.)
    );
}

#[test]
fn new_annotations_share_an_eight_pixel_base_width() {
    let mut f = Fixture::new();
    for tool in
        document::TOOLS
            .into_iter()
            .skip(1)
            .chain([Tool::Line, Tool::Dashed, Tool::MosaicBox])
    {
        f.edit(Edit::Tool(tool));
        f.edit(Edit::Down(Point::new(45., 50.), 1.));
        f.edit(Edit::Move(Point::new(155., 120.)));
        let mark = f.session().editor.selected().unwrap();
        assert_eq!(mark.tool, tool);
        assert_eq!(mark.width, 8., "{tool:?}");
        f.edit(Edit::Up);
    }
    f.edit(Edit::Width(-2.));
    f.edit(Edit::Tool(Tool::Arrow));
    assert_eq!(f.session().editor.width, 6.);
}

#[test]
fn line_variants_and_thickness_preserve_existing_geometry() {
    let mut f = Fixture::new();
    f.edit(Edit::Tool(Tool::Arrow));
    f.drag(Point::new(320., 200.), Point::new(540., 200.));
    let mark = f.session().editor.selected().unwrap().clone();
    for kind in [Tool::Line, Tool::Dashed, Tool::Arrow] {
        f.edit(Edit::Line(kind));
        assert_eq!(f.session().editor.selected().unwrap().tool, kind);
        assert_eq!(f.session().editor.selected().unwrap().points, mark.points);
    }
    f.edit(Edit::Width(2.));
    assert_eq!(
        f.session().editor.selected().unwrap().width,
        mark.width + 2.
    );
    f.edit(Edit::Undo(false));
    assert_eq!(f.session().editor.design.marks[0], mark);
}

#[test]
fn double_click_only_closes_the_clicked_pin_and_drag_resets_clicks() {
    use mouse::{Button::*, Event::*};
    let mut f = Fixture::new();
    let editor = f.id;
    let other = Id::unique();
    f.id = Id::unique();
    for id in [f.id, other] {
        f.studio.pins.insert(id, f.session().render.clone());
    }
    let p = Point::new(110., 120.);
    let click = |f: &mut Fixture| {
        f.mouse(ButtonPressed(Left), p);
        f.mouse(ButtonReleased(Left), p);
    };
    click(&mut f);
    f.drag(p, Point::new(170., 120.));
    click(&mut f);
    assert!(f.studio.owns(f.id));
    click(&mut f);
    assert!(!f.studio.owns(f.id));
    assert!(f.studio.owns(other));
    assert!(f.studio.owns(editor));
    f.id = other;
    f.mouse(ButtonPressed(Right), p);
    assert!(!f.studio.owns(other));
}

#[test]
fn saved_style_survives_undo_redo_cancel_and_a_fresh_studio() {
    let mut f = Fixture::with_config(serde_json::from_str(r#"{"enabled":true}"#).unwrap());
    assert_eq!(
        f.session().editor.design.style,
        document::Beautify::default()
    );
    for edit in [
        Edit::Background(Background::Blur),
        Edit::Radius(8),
        Edit::OuterRadius(4),
        Edit::Padding(-8),
        Edit::Shadow,
        Edit::Undo(false),
        Edit::Undo(true),
    ] {
        let (_, changed) = f
            .studio
            .update_preferences(Action::Change(edit), &mut f.cfg);
        assert!(changed);
        assert_eq!(f.cfg.beautify, f.session().editor.design.style);
    }
    let (_, changed) = f
        .studio
        .update_preferences(Action::Change(Edit::Tool(Tool::Arrow)), &mut f.cfg);
    assert!(!changed);
    let _ = f.studio.close(f.id);
    let saved = serde_json::to_vec(&f.cfg).unwrap();
    let mut restored = Fixture::with_config(serde_json::from_slice(&saved).unwrap());
    let s = restored.session();
    assert!(s.painting);
    assert_eq!(
        s.editor.design.style,
        document::Beautify {
            background: Background::Blur,
            radius: Some(24),
            outer_radius: 24,
            padding: 40,
            shadow: false
        }
    );
    let _ = restored.studio.update(Action::Scroll, &restored.cfg);
    assert!(restored.studio.scroll.is_some());
}

#[test]
fn wallpaper_restore_waits_for_asset_and_falls_back_to_transparent_corners() {
    let mut f = Fixture::with_config(Config {
        enabled: true,
        beautify: document::Beautify {
            background: Background::Wallpaper,
            radius: Some(24),
            ..Default::default()
        },
        ..Default::default()
    });
    let _ = f.studio.update(Action::Output(Output::Pin), &f.cfg);
    assert!(matches!(
        f.session().wallpaper_state,
        WallpaperState::Loading(Some(Output::Pin))
    ));
    let (_, changed) = f
        .studio
        .update_preferences(Action::Wallpaper(f.id, None), &mut f.cfg);
    assert!(!changed);
    assert_eq!(f.cfg.beautify.background, Background::Wallpaper);
    let s = f.session();
    assert!(matches!(s.wallpaper_state, WallpaperState::Finished));
    assert!(s.busy);
    let result = s.editor.design.render(&s.base, 1., None);
    assert_eq!(result.dimensions(), s.base.dimensions());
    for x in [0, result.width() - 1] {
        for y in [0, result.height() - 1] {
            assert_eq!(result[(x, y)].0, [0; 4]);
        }
    }
}

#[test]
fn loupe_keys_sample_retina_selection_without_stealing_copy_or_text() {
    use iced::keyboard::{
        Event, Key, Location, Modifiers,
        key::{Code, Physical},
    };
    let mut f = Fixture::new();
    let p = Point::new(221., 110.);
    let key = |modifiers: Modifiers| {
        iced::Event::Keyboard(Event::KeyPressed {
            key: Key::Character("c".into()),
            modified_key: Key::Character("c".into()),
            physical_key: Physical::Code(Code::KeyC),
            location: Location::Standard,
            modifiers,
            text: Some("c".into()),
            repeat: false,
        })
    };
    let rgb = f.messages(key(Modifiers::empty()), p);
    assert!(matches!(rgb.as_slice(),[Action::Sampled(Some(v))] if v=="rgb(186, 220, 0)"));
    let hex = f.messages(key(Modifiers::SHIFT), p);
    assert!(matches!(hex.as_slice(),[Action::Sampled(Some(v))] if v=="#BADC00"));
    assert_eq!(loupe::swatch("rgb(186, 220, 0)"), loupe::swatch("#BADC00"));
    assert!(f.messages(key(Modifiers::COMMAND), p).is_empty());
    assert!(
        f.messages(key(Modifiers::empty()), Point::ORIGIN)
            .is_empty()
    );
    f.edit(Edit::Tool(Tool::Text));
    f.edit(Edit::Down(Point::new(20., 20.), 1.));
    f.edit(Edit::Up);
    assert!(f.messages(key(Modifiers::empty()), p).is_empty());
}

#[test]
fn scroll_frame_stays_outside_capture_and_closes_as_a_group() {
    let mut f = Fixture::new();
    let region = f.session().region.unwrap();
    // At the right edge the 36 pt gap cannot fit a preview.
    let fallback = floating_ui::Layout::new(region).unwrap();
    assert!(fallback.preview.x + fallback.preview.width <= region.rect.x);
    f.edit(Edit::Resize(
        Rectangle {
            width: 420.,
            ..region.rect
        },
        true,
    ));
    let _ = f.studio.update(Action::Scroll, &f.cfg);
    let s = f.studio.scroll.as_ref().unwrap();
    let r = s.region.desktop_rect();
    assert_eq!(s.windows().count(), 6);
    assert!(s.layout.controls.y >= r.y + r.height);
    assert!(s.layout.preview.x > r.x + r.width);
    for edge in s.layout.edges {
        assert!(edge.intersection(&r).is_none());
    }
    let thumb = s.layout.thumbnail(s.region.w, s.region.h);
    assert_eq!(thumb.y, r.y);
    let long = s.layout.thumbnail(s.region.w, s.region.h * 5);
    assert!(long.height > thumb.height);
    assert!(long.intersection(&r).is_none());
    assert!(long.intersection(&s.layout.controls).is_none());
    let ids = s.windows().collect::<Vec<_>>();
    let _ = f.studio.close(s.preview);
    assert!(ids.iter().all(|&id| !f.studio.owns(id)));
}
