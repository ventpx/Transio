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

fn screenshot(f: &mut Fixture, p: Point) -> Vec<u8> {
    use iced::advanced::{Renderer as _, renderer::Headless};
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
    f.renderer.screenshot(Size::new(900, 680), 1., Color::BLACK)
}

#[test]
fn loupe_shows_original_pixels_over_the_toolbar() {
    let mut f = Fixture::new();
    let rgba = screenshot(&mut f, Point::new(428., 400.));
    // The first cell of the row below the crosshair overlaps the toolbar.
    let i = (480 * 900 + 467) * 4;
    let expected = f.session().base.get_pixel(476 - 9, 630 + 1);
    assert_eq!(rgba[i..i + 4], expected.0);
}

#[test]
fn toolbar_ends_share_the_same_highlight_and_copy_stays_reachable() {
    use iced::advanced::Renderer as _;
    let mut f = Fixture::new();
    for (width, dark, upload) in [
        (900., false, false),
        (676., true, true),
        (512., true, false),
    ] {
        let (mut bar, length) =
            f.studio
                .session
                .as_ref()
                .unwrap()
                .toolbar(Language(true), dark, upload, width);
        let mut tree = Tree::new(bar.as_widget());
        let limits = layout::Limits::new(Size::ZERO, Size::new(width, BAR_HEIGHT));
        let node = bar.as_widget_mut().layout(&mut tree, &f.renderer, &limits);
        assert_eq!(node.size(), Size::new(length, BAR_HEIGHT));
        let bounds = node.bounds();
        let mut actions = vec![];
        for event in [
            iced::Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            )),
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ] {
            let cursor = if matches!(event, iced::Event::Window(_)) {
                mouse::Cursor::Unavailable
            } else {
                mouse::Cursor::Available(Point::new(length - 21., 21.))
            };
            bar.as_widget_mut().update(
                &mut tree,
                &event,
                Layout::new(&node),
                cursor,
                &f.renderer,
                &mut clipboard::Null,
                &mut Shell::new(&mut actions),
                &bounds,
            );
        }
        assert!(matches!(actions.as_slice(), [Action::Output(Output::Copy)]));
        f.renderer.reset(bounds);
        let theme = Theme::new(if dark {
            iced::Theme::Dark
        } else {
            iced::Theme::Light
        });
        bar.as_widget().draw(
            &tree,
            &mut f.renderer,
            &theme,
            &Default::default(),
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &bounds,
        );
        let fill = theme::primary(&theme, button::Status::Active)
            .background
            .unwrap();
        let mut circles: Vec<_> = f
            .renderer
            .layers()
            .iter()
            .flat_map(|layer| &layer.quads)
            .filter(|(_, bg)| *bg == fill)
            .map(|(q, _)| q)
            .collect();
        assert_eq!(circles.len(), 2);
        circles.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
        assert_eq!(circles[0].bounds.center(), Point::new(21., 21.));
        assert_eq!(circles[1].bounds.center(), Point::new(length - 21., 21.));
        assert_eq!(circles[0].bounds.size(), circles[1].bounds.size());
        assert_eq!(circles[0].border.radius, circles[1].border.radius);
    }
}

#[test]
fn toolbar_opens_properties_on_first_click_and_preserves_manual_collapse() {
    let mut f = Fixture::new();
    assert_eq!(f.session().panel, None);
    let at = toolbar_position(
        Size::new(900., 680.),
        f.session().region.unwrap().rect,
        708.,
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
    let visible = |rect: Rectangle| {
        let width = (rect.width + 48.) * rect.height / (rect.height + 48.);
        Rectangle {
            x: rect.center_x() - width * 0.5,
            width,
            ..rect
        }
    };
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
        let frame = visible(old);
        let start = Point::new(
            frame.center_x() + frame.width * dx as f32 / 2.,
            frame.center_y() + frame.height * dy as f32 / 2.,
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
        let at = toolbar_position(Size::new(900., 680.), visible(expected), 708.);
        let button = at + iced::Vector::new(56., 21.);
        f.drag(button, button);
        assert_eq!(f.session().editor.tool, Tool::Box);
        f.edit(Edit::Tool(Tool::Select));
    }
}

#[test]
fn handles_hug_the_wallpaper_during_and_after_resize() {
    let mut f = Fixture::new();
    let wallpaper = [12, 220, 192, 255];
    let s = f.studio.session.as_mut().unwrap();
    s.editor.wallpaper = Some(Arc::new(RgbaImage::from_pixel(
        1,
        1,
        ::image::Rgba(wallpaper),
    )));
    s.editor.design.style.background = Background::Wallpaper;
    s.editor.design.style.shadow = false;
    // At 2×, 48 px of padding on each side reduces the long axis from 400
    // to 336 logical pixels. Both handles should move 32 pixels inwards.
    for (size, edges) in [
        (Size::new(400., 144.), [(262, 162, 1, 0), (598, 162, -1, 0)]),
        (Size::new(144., 400.), [(302, 122, 0, 1), (302, 458, 0, -1)]),
    ] {
        let rect = Rectangle::new(Point::new(230., 90.), size);
        let s = f.session();
        let screen = &s.backdrop.as_ref().unwrap().screen;
        let crop = screen.crop(rect).selection(&screen.pixels).unwrap();
        let image = s
            .editor
            .design
            .render(&crop, 1., s.editor.wallpaper.as_deref());
        f.studio.session.as_mut().unwrap().render = handle(&Arc::new(image));
        for done in [false, true] {
            f.edit(Edit::Resize(rect, done));
            let rgba = screenshot(&mut f, Point::ORIGIN);
            let matches_color = |x: i32, y: i32, color: [u8; 4]| {
                let index = ((y * 900 + x) * 4) as usize;
                rgba[index..index + 4]
                    .iter()
                    .zip(color)
                    .all(|(a, b)| a.abs_diff(b) <= 1)
            };
            for (x, y, dx, dy) in edges {
                assert!(matches_color(x, y, [0, 122, 255, 255]));
                // Check either side of the stroke away from the circular grip.
                let (x, y) = (x + 20 * dy, y + 20 * dx);
                assert!(matches_color(x + 2 * dx, y + 2 * dy, wallpaper));
                assert!(!matches_color(x - 2 * dx, y - 2 * dy, wallpaper));
            }
        }
        assert_eq!(f.session().region.unwrap().rect, rect);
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
fn live_blur_matches_the_committed_crop_without_moving_marks_twice() {
    let mut f = Fixture::new();
    f.edit(Edit::Background(Background::Blur));
    f.edit(Edit::Tool(Tool::Box));
    f.edit(Edit::Down(Point::new(180., 150.), 1.));
    f.edit(Edit::Move(Point::new(380., 250.)));
    f.edit(Edit::Up);
    let original = f.session().editor.design.clone();
    let old = f.session().region.unwrap();
    let rect = Rectangle::new(Point::new(160., 100.), Size::new(400., 250.));
    let change = Action::Change(Edit::Resize(rect, false));
    let _ = f.studio.update(change.clone(), &f.cfg);
    let _ = f.studio.update(change, &f.cfg);
    let s = f.session();
    assert!(s.painting && !s.dirty);
    let screen = &s.backdrop.as_ref().unwrap().screen;
    let frame = Session::resize_preview(
        &screen.pixels,
        old,
        screen.crop(rect),
        original.clone(),
        None,
    )
    .unwrap();
    let _ = f.studio.update(
        Action::ResizePreview(f.id, old.rect, Ok(frame.clone())),
        &f.cfg,
    );
    assert_eq!(f.session().editor.design, original);
    assert_eq!(f.session().region.unwrap().rect, old.rect);
    let rgba = screenshot(&mut f, Point::new(160., 100.));

    let _ = f
        .studio
        .update(Action::Change(Edit::Resize(rect, true)), &f.cfg);
    let s = f.session();
    assert_eq!(s.render.id(), frame.id());
    assert!(s.painting && s.preview.is_none());
    assert_eq!(s.base.dimensions(), (800, 500));
    assert_eq!(s.editor.design.marks[0].points[0], Point::new(240., 120.));
    let Handle::Rgba { pixels, .. } = frame else {
        panic!()
    };
    let full = s.editor.design.render(&s.base, 1., None);
    // The 896 × 596 image fits the selection at 250 / 596. Sample the left margin.
    let offset = (225 * 900 + 180) * 4;
    assert_eq!(rgba[offset..offset + 4], full[(20, 299)].0);
    assert!(pixels.as_ref() == full.as_raw().as_slice());
    f.edit(Edit::Undo(false));
    assert_eq!(f.session().editor.design, original);
}

#[test]
fn resize_coalesces_motion_and_ignores_a_draft_after_release() {
    let mut f = Fixture::new();
    let old = f.session().region.unwrap();
    let first = Rectangle { x: 80., ..old.rect };
    let last = Rectangle { x: 50., ..old.rect };
    let _ = f
        .studio
        .update(Action::Change(Edit::Resize(first, false)), &f.cfg);
    assert!(!f.session().painting);
    f.edit(Edit::Resize(old.rect, true));
    f.edit(Edit::Background(Background::Twilight));
    let change = |r, done| Action::Change(Edit::Resize(r, done));
    assert!(f.studio.update(change(first, false), &f.cfg).units() > 0);
    assert_eq!(f.studio.update(change(last, false), &f.cfg).units(), 0);
    assert!(f.session().dirty);
    assert_eq!(f.session().resizing, Some(last));
    let previous = f.session().render.id();
    let _ = f.studio.update(change(last, true), &f.cfg);
    let late = Handle::from_rgba(1, 1, vec![0; 4]);
    let task = f
        .studio
        .update(Action::ResizePreview(f.id, old.rect, Ok(late)), &f.cfg);
    assert!(task.units() > 0);
    let s = f.session();
    assert!(s.painting && !s.dirty && s.preview.is_none());
    assert_eq!(s.render.id(), previous);
    assert_eq!(s.region.unwrap().rect, last);
    assert_eq!(s.base[(0, 0)].0, [100, 170, 0, 255]);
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
fn new_annotations_share_a_five_pixel_base_width() {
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
        assert_eq!(mark.width, 5., "{tool:?}");
        f.edit(Edit::Up);
    }
    f.edit(Edit::Width(-2.));
    f.edit(Edit::Tool(Tool::Arrow));
    assert_eq!(f.session().editor.width, 3.);
}

#[test]
fn clicking_an_empty_selection_does_not_schedule_a_preview_render() {
    let mut f = Fixture::new();
    let p = Point::new(340., 215.);
    f.drag(p, p);
    assert!(!f.session().painting);
    assert!(!f.session().dirty);
    assert!(!f.session().editor.can_undo(false));
}

#[test]
fn toggling_tools_and_adjusting_future_strokes_skip_bitmap_repaints() {
    let mut f = Fixture::new();
    for edit in [
        Edit::Tool(Tool::Line),
        Edit::Width(1.),
        Edit::Color(0xff4400),
    ] {
        let _ = f.studio.update(Action::Change(edit), &f.cfg);
        assert!(!f.session().painting);
    }
    assert_eq!(f.session().editor.width, 6.);
    assert!(!f.session().editor.can_undo(false));
    f.drag(Point::new(320., 200.), Point::new(540., 200.));
    assert!(f.session().painting);
    assert!(f.session().editor.can_undo(false));
    f.edit(Edit::Undo(false));
    assert!(f.session().editor.can_undo(true));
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
fn exporting_releases_the_preview_and_cancel_allows_repainting() {
    let mut f = Fixture::new();
    f.edit(Edit::Tool(Tool::Pen));
    f.edit(Edit::Down(Point::new(30., 40.), 0.));
    f.edit(Edit::Move(Point::new(180., 61.)));
    f.edit(Edit::Up);
    let s = f.session();
    let crop = s.editor.design.selection;
    let frame =
        s.preview
            .clone()
            .unwrap()
            .render(&s.base, s.scale, s.editor.design.clone(), None, None);
    let _ = f.studio.update(Action::Output(Output::Save), &f.cfg);
    assert!(f.session().preview.is_none());
    let _ = f
        .studio
        .update(Action::Preview(f.id, crop, Ok(Box::new(frame))), &f.cfg);
    assert!(f.session().preview.is_none());
    let _ = f
        .studio
        .update(Action::Rendered(f.id, Output::Save, Ok(None)), &f.cfg);
    assert!(!f.session().busy);
    assert_eq!(f.session().editor.design.marks.len(), 1);
    let _ = f.studio.update(Action::Change(Edit::Undo(false)), &f.cfg);
    assert!(f.session().editor.design.marks.is_empty());
    assert!(f.session().painting);
}

#[test]
fn a_late_preview_does_not_retain_the_full_size_drag_layer() {
    let mut f = Fixture::new();
    f.edit(Edit::Tool(Tool::Pen));
    for y in [40., 75.] {
        f.edit(Edit::Down(Point::new(30., y), 0.));
        f.edit(Edit::Move(Point::new(180., y + 21.)));
        if y == 40. {
            f.edit(Edit::Up);
        }
    }
    let s = f.studio.session.as_mut().unwrap();
    assert_eq!(s.scale, 1.);
    let frame = s.preview.take().unwrap().render(
        &s.base,
        s.scale,
        s.editor.design.clone(),
        s.editor.dragging(),
        None,
    );
    assert_eq!(frame.1.marks.len(), 1);
    assert!(!Arc::ptr_eq(&frame.1.pixels, &s.base));
    let crop = s.editor.design.selection;
    f.edit(Edit::Up);
    let _ = f
        .studio
        .update(Action::Preview(f.id, crop, Ok(Box::new(frame))), &f.cfg);
    let s = f.session();
    assert!(Arc::ptr_eq(&s.preview.as_ref().unwrap().pixels, &s.base));
    let Handle::Rgba { pixels, .. } = &s.render else {
        panic!()
    };
    assert_eq!(
        pixels.as_ref(),
        s.editor
            .design
            .render(&s.base, 1., None)
            .as_raw()
            .as_slice()
    );
}

#[test]
fn opening_styles_does_not_decode_wallpaper_and_late_loads_do_not_override_edits() {
    let mut f = Fixture::new();
    let _ = f
        .studio
        .update(Action::Change(Edit::Toggle(Panel::Style)), &f.cfg);
    assert!(matches!(
        f.session().wallpaper_state,
        WallpaperState::Checking
    ));
    let asset = wallpaper::Asset::Image("wallpaper.png".into());
    let _ = f
        .studio
        .update(Action::WallpaperFound(f.id, Some(asset)), &f.cfg);
    let _ = f
        .studio
        .update(Action::Change(Edit::Background(Background::Sunset)), &f.cfg);
    assert!(matches!(
        f.session().wallpaper_state,
        WallpaperState::Available(_)
    ));
    assert!(f.session().editor.wallpaper.is_none());
    let _ = f.studio.update(
        Action::Change(Edit::Background(Background::Wallpaper)),
        &f.cfg,
    );
    assert!(matches!(
        f.session().wallpaper_state,
        WallpaperState::Loading(None)
    ));
    let _ = f.studio.update(Action::Change(Edit::Undo(false)), &f.cfg);
    let _ = f.studio.update(
        Action::Wallpaper(f.id, Some(Arc::new(RgbaImage::new(1, 1)))),
        &f.cfg,
    );
    assert_eq!(
        f.session().editor.design.style.background,
        Background::Sunset
    );
    let _ = f.studio.update(Action::Change(Edit::Undo(true)), &f.cfg);
    assert_eq!(
        f.session().editor.design.style.background,
        Background::Wallpaper
    );
    assert!(f.session().editor.wallpaper.is_some());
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

#[test]
fn ocr_tools_and_highlights_are_clickable_without_drawing_and_recrop_invalidates_text() {
    use reader::Command;
    let mut f = Fixture::new();
    let area = f.session().region.unwrap().rect;
    let at = toolbar_position(Size::new(900., 680.), area, 708.);
    let click = |f: &mut Fixture, p| {
        f.messages(
            iced::Event::Mouse(mouse::Event::CursorMoved { position: p }),
            p,
        );
        f.messages(
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            p,
        );
        f.messages(
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            p,
        )
    };
    let scan = at + iced::Vector::new(516., 21.);
    assert!(matches!(
        click(&mut f, scan).as_slice(),
        [Action::Read(Command::Original)]
    ));
    assert!(matches!(
        click(&mut f, scan + iced::Vector::new(34., 0.)).as_slice(),
        [Action::Read(Command::Translate)]
    ));
    let r = &mut f.studio.session.as_mut().unwrap().reader;
    r.open = true;
    r.page = Some(Arc::new(transio_platform::OcrPage {
        engine: "test",
        text: "one".into(),
        reflowed: false,
        bands: vec![vec![vec![transio_platform::OcrLine {
            text: "one".into(),
            x: 0.1,
            y: 0.7,
            width: 0.2,
            height: 0.2,
        }]]],
    }));
    let line = Point::new(area.x + area.width * 0.2, area.y + area.height * 0.2);
    assert!(matches!(
        click(&mut f, line).as_slice(),
        [Action::Read(Command::Line(Some(0)))]
    ));
    assert!(f.session().editor.design.marks.is_empty());
    f.edit(Edit::Resize(
        Rectangle {
            width: area.width - 10.,
            ..area
        },
        true,
    ));
    assert!(f.session().reader.page.is_none());
    assert!(!f.session().reader.open);
}
