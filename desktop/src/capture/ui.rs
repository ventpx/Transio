use super::*;
use crate::theme::{self, Theme};
use iced::{
    Alignment, Color, Element, Fill, mouse,
    widget::{
        button, canvas, column, container, image, mouse_area, responsive, row, scrollable, space,
        stack, text, text_input, tooltip,
    },
};
type Ui<'a> = Element<'a, Action, Theme>;
type Bar<'a> = iced::widget::Row<'a, Action, Theme>;
#[derive(Clone, Copy)]
struct Language(bool);
impl Language {
    fn l(self, en: &'static str, zh: &'static str) -> &'static str {
        if self.0 { zh } else { en }
    }
}
fn control<'a>(name: impl Into<String>, action: Action, selected: bool) -> Ui<'a> {
    button(text(name.into()).size(13))
        .padding([6, 9])
        .style(if selected {
            theme::selected
        } else {
            theme::quiet
        })
        .on_press(action)
        .into()
}
fn edit<'a>(name: impl Into<String>, e: Edit) -> Ui<'a> {
    control(name, Action::Change(e), false)
}
fn primary<'a>(label: &'static str, action: Action) -> Ui<'a> {
    button(text(label).size(13))
        .padding([7, 15])
        .style(theme::primary)
        .on_press(action)
        .into()
}
fn bar<'a>() -> Bar<'a> {
    row![].align_y(Alignment::Center).spacing(3)
}
fn strip<'a>(bar: Bar<'a>) -> Ui<'a> {
    scrollable(bar)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ))
        .width(Fill)
        .into()
}

impl Studio {
    pub fn title(&self, id: Id, zh: bool) -> &'static str {
        if self.history == Some(id) {
            Language(zh).l("Transio · Capture History", "Transio · 截图历史")
        } else {
            Language(zh).l("Transio · Capture & Annotate", "Transio · 截图与标注")
        }
    }
    pub fn view<'a>(&'a self, id: Id, p: &'a Config, chinese: bool, dark: bool) -> Ui<'a> {
        let lang = Language(chinese);
        let l = |en, zh| lang.l(en, zh);
        if let Some(o) = self.screens.get(&id) {
            return stack![
                image(o.handle.clone())
                    .content_fit(iced::ContentFit::Fill)
                    .width(Fill)
                    .height(Fill),
                canvas(Area {
                    id,
                    overlay: o,
                    picking: self.picking,
                    lang
                })
                .width(Fill)
                .height(Fill)
            ]
            .into();
        }
        if let Some(pin) = self.pins.get(&id) {
            return mouse_area(image(pin.clone()).width(Fill).height(Fill))
                .on_press(Action::Drag(id))
                .on_right_press(Action::Close(id))
                .interaction(mouse::Interaction::Grab)
                .into();
        }
        if self.history == Some(id) {
            return self.recent(lang);
        }
        if let Some(s) = &self.scroll
            && s.id == id
        {
            use scroll::Outcome::*;
            let hint = match s.status {
                Lost => l("Scroll back slowly", "请缓慢回滚以恢复匹配"),
                Limit => l("Capture limit reached", "已达采集上限"),
                Revisited => l("Previous content kept", "已保留之前的内容"),
                _ => l("Scroll in the selected area", "在选区内缓慢滚动"),
            };
            return container(
                column![
                    text(self.notice.as_deref().unwrap_or(hint)).size(13),
                    image(s.thumbnail.clone()).width(Fill).height(Fill),
                    text(format!("{} × {} px", s.region.w, s.height))
                        .size(12)
                        .style(theme::caption),
                    bar()
                        .push(control(l("Cancel", "取消"), Action::Close(id), false))
                        .push(space().width(Fill))
                        .push(primary(l("Edit", "去编辑"), Action::Finish))
                ]
                .align_x(Alignment::Center)
                .spacing(7),
            )
            .style(theme::card)
            .padding(10)
            .width(Fill)
            .height(Fill)
            .into();
        }
        if let Some(s) = &self.session
            && s.id == id
        {
            return self.editor_view(s, p, lang, dark);
        }
        space().into()
    }

    fn editor_view<'a>(
        &'a self,
        s: &'a Session,
        p: &'a Config,
        lang: Language,
        _dark: bool,
    ) -> Ui<'a> {
        let l = |en, zh| lang.l(en, zh);
        let ed = &s.editor;
        let mut toolbar = bar();
        let labels = [
            l("Select", "选择"),
            l("Rectangle", "矩形"),
            l("Ellipse", "椭圆"),
            l("Arrow", "箭头"),
            l("Pen", "画笔"),
            l("Highlight", "高亮"),
            l("Mosaic", "马赛克"),
            l("Number", "序号"),
            l("Text", "文字"),
        ];
        for (i, t) in document::TOOLS.into_iter().enumerate() {
            let label = labels[i];
            let item = control(label, Action::Change(Edit::Tool(t)), ed.tool == t);
            #[cfg(target_os = "macos")]
            let item = if let Some(icon) = crate::view::icons::symbol_image(
                [
                    "cursorarrow",
                    "rectangle",
                    "oval",
                    "arrow.up.right",
                    "pencil.tip",
                    "highlighter",
                    "square.grid.3x3.fill",
                    "1.circle",
                    "textformat",
                ][i],
                _dark,
            ) {
                let b = button(
                    column![image(icon).width(24).height(19), text(label).size(11)]
                        .spacing(3)
                        .align_x(Alignment::Center),
                )
                .style(if ed.tool == t {
                    theme::selected
                } else {
                    theme::quiet
                })
                .padding([5, 9])
                .on_press(Action::Change(Edit::Tool(t)));
                tooltip(b, text(label).size(12), tooltip::Position::Bottom)
                    .style(theme::card)
                    .into()
            } else {
                item
            };
            toolbar = toolbar.push(item);
        }
        let top = bar()
            .push(strip(toolbar))
            .push(edit(l("Undo", "撤销"), Edit::Undo(false)))
            .push(edit(l("Redo", "重做"), Edit::Undo(true)))
            .push(control(
                l("Style", "美化"),
                Action::Change(Edit::Background(usize::from(ed.design.background == 0))),
                ed.design.background != 0,
            ));
        let mut props = bar();
        if ed.tool != Tool::Select || ed.selected.is_some() {
            for (i, color) in COLORS.iter().copied().enumerate() {
                let [_, r, g, b] = color.to_be_bytes();
                let selected = i == ed.color;
                let dot = container(space().width(16).height(16)).style(move |t: &Theme| {
                    container::Style {
                        background: Some(Color::from_rgb8(r, g, b).into()),
                        border: iced::Border {
                            color: if selected {
                                theme::link(t)
                            } else {
                                theme::separator(t)
                            },
                            width: if selected { 2. } else { 1. },
                            radius: 9.into(),
                        },
                        ..Default::default()
                    }
                });
                props = props.push(
                    tooltip(
                        button(dot)
                            .style(if selected {
                                theme::selected
                            } else {
                                theme::quiet
                            })
                            .padding(5)
                            .on_press(Action::Change(Edit::Color(i))),
                        text(format!("#{color:06X}")).size(12),
                        tooltip::Position::Bottom,
                    )
                    .style(theme::card),
                );
            }
            props = props
                .push(edit("−", Edit::Width(-1.)))
                .push(text(format!("{:.0} px", ed.width)).size(12))
                .push(edit("+", Edit::Width(1.)));
        }
        if let Some(m) = ed.selected() {
            if m.tool == Tool::Text {
                props = props.push(
                    text_input(l("Enter text", "输入文字"), &m.text)
                        .id("capture-text")
                        .size(13)
                        .width(155)
                        .on_input(|v| Action::Change(Edit::Text(v))),
                );
            }
            props = props
                .push(edit(l("Smaller", "缩小"), Edit::Scale(1. / 1.15)))
                .push(edit(l("Larger", "放大"), Edit::Scale(1.15)))
                .push(edit("↶ 15°", Edit::Rotate(-15.)))
                .push(edit("↷ 15°", Edit::Rotate(15.)));
            if matches!(m.tool, Tool::Number | Tool::Arrow) {
                props = props
                    .push(text(l("Curve", "弯曲")).size(12))
                    .push(edit("−", Edit::Bend(-0.15)))
                    .push(edit("+", Edit::Bend(0.15)));
            }
            props = props.push(edit(l("Delete", "删除"), Edit::Delete));
        } else if ed.tool == Tool::Select {
            props = props.push(
                text(l(
                    "Choose a tool to annotate. Use Select to move or edit a mark.",
                    "选择工具开始标注，用「选择」移动或修改已有标注。",
                ))
                .size(12)
                .style(theme::caption),
            );
        } else if ed.tool == Tool::Text {
            props = props.push(
                text(l("Click the image to insert text", "点击画面插入文字"))
                    .size(12)
                    .style(theme::caption),
            );
        }
        let mut header = column![top, strip(props)].spacing(6);
        let d = &ed.design;
        if d.background > 0 {
            let mut style = bar();
            for (bg, name) in [
                (1, l("Twilight", "暮蓝")),
                (2, l("Sunset", "落日")),
                (3, l("Wallpaper", "桌面壁纸")),
            ] {
                style = style.push(control(
                    name,
                    Action::Change(Edit::Background(bg)),
                    d.background == bg,
                ));
            }
            style = style
                .push(text(l("Padding", "边距")).size(12))
                .push(edit("−", Edit::Padding(-8)))
                .push(text(d.padding).size(12))
                .push(edit("+", Edit::Padding(8)))
                .push(text(l("Corners", "圆角")).size(12))
                .push(edit("−", Edit::Radius(-4)))
                .push(text(d.radius).size(12))
                .push(edit("+", Edit::Radius(4)))
                .push(control(
                    l("Shadow", "阴影"),
                    Action::Change(Edit::Shadow),
                    d.shadow,
                ));
            header = header.push(strip(style));
        }
        let pad = if d.background == 0 {
            0.
        } else {
            d.padding as f32
        };
        let w = s.base.width() as f32 + pad * 2.;
        let h = s.base.height() as f32 + pad * 2.;
        let stage = responsive(move |size| {
            let scale = (size.width / w).min(size.height / h) * s.zoom;
            let art = stack![
                image(s.render.clone())
                    .content_fit(iced::ContentFit::Fill)
                    .width(Fill)
                    .height(Fill),
                canvas(Drawing { scale, pad, ed }).width(Fill).height(Fill)
            ]
            .width(w * scale)
            .height(h * scale);
            let content = container(art)
                .center_x((w * scale).max(size.width))
                .center_y((h * scale).max(size.height));
            scrollable(content)
                .direction(scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::hidden(),
                    horizontal: scrollable::Scrollbar::hidden(),
                })
                .width(Fill)
                .height(Fill)
                .into()
        });
        let mut actions = bar()
            .push(
                text(format!("{} × {}", w as u32, h as u32))
                    .size(12)
                    .style(theme::caption),
            )
            .push(edit("−", Edit::Zoom(0.8)))
            .push(text(format!("{:.0}%", s.zoom * 100.)).size(12))
            .push(edit("+", Edit::Zoom(1.25)));
        if s.region.is_some() && d.marks.is_empty() && d.background == 0 {
            actions = actions.push(control(
                l("Scroll capture", "长截图"),
                Action::Scroll,
                false,
            ));
        }
        actions = actions.push(space().width(Fill));
        actions = actions.push(control(l("Cancel", "取消"), Action::Close(s.id), false));
        if !s.busy {
            actions = actions
                .push(control(
                    l("Pin", "钉图"),
                    Action::Output(Output::Pin),
                    false,
                ))
                .push(control(
                    l("Save…", "另存为…"),
                    Action::Output(Output::Save),
                    false,
                ));
            if !p.endpoint.is_empty() {
                actions = actions.push(control(
                    l("Upload", "上传"),
                    Action::Output(Output::Upload),
                    false,
                ))
            }
            actions = actions.push(primary(l("Copy", "复制"), Action::Output(Output::Copy)));
        } else {
            actions = actions.push(text(l("Processing…", "正在处理…")).size(13))
        }
        let mut result =
            column![container(header).style(theme::card).padding(9), stage].spacing(10);
        if let Some(n) = &self.notice {
            result = result.push(text(n).size(12).style(theme::warning))
        }
        result
            .push(
                container(actions)
                    .style(theme::card)
                    .width(Fill)
                    .padding([7, 10]),
            )
            .padding(12)
            .into()
    }

    fn recent(&self, lang: Language) -> Ui<'_> {
        let l = |en, zh| lang.l(en, zh);
        let lib = &self.library;
        let mut filters = bar();
        let kinds = [
            (None, l("All", "全部")),
            (Some(Kind::Image), l("Images", "截图")),
            (Some(Kind::Recording), l("Recordings", "录屏")),
            (Some(Kind::Color), l("Colors", "取色")),
            (Some(Kind::Text), l("Text", "文本")),
        ];
        for (k, label) in kinds {
            filters = filters.push(control(label, Action::Filter(k), lib.filter == k));
        }
        filters = filters.push(control(l("★ Starred", "★ 收藏"), Action::Stars, lib.stars));
        let search = bar()
            .push(
                text_input(l("Search history", "搜索历史记录"), &lib.query)
                    .on_input(Action::Query)
                    .size(14),
            )
            .push(control(
                l("Add recording…", "添加录屏…"),
                Action::ImportVideo,
                false,
            ))
            .push(control(
                l("Add clipboard text", "添加剪贴板文本"),
                Action::ImportText,
                false,
            ));
        let mut items = column![].spacing(6);
        let mut count = 0;
        for i in lib
            .items
            .iter()
            .filter(|i| i.matches(lib.filter, lib.stars, &lib.query))
        {
            count += 1;
            let label = kinds.iter().find(|(k, _)| *k == Some(i.kind)).unwrap().1;
            let preview: Ui = match i.kind {
                Kind::Image => button(
                    image(Handle::from_path(lib.thumbnail(i.id)))
                        .width(76)
                        .height(48),
                )
                .padding(0)
                .style(theme::quiet)
                .on_press(Action::Reopen(i.id))
                .into(),
                Kind::Color => {
                    let color = u32::from_str_radix(i.value.trim_start_matches('#'), 16)
                        .ok()
                        .map(|v| Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8))
                        .unwrap_or(Color::TRANSPARENT);
                    container(space().width(64).height(38))
                        .style(move |_| container::Style {
                            background: Some(color.into()),
                            border: iced::border::rounded(8),
                            ..Default::default()
                        })
                        .into()
                }
                _ => text(label).size(13).style(theme::caption).into(),
            };
            let line = bar()
                .push(container(preview).center_x(82))
                .push(
                    text(i.value.chars().take(100).collect::<String>())
                        .size(13)
                        .width(Fill),
                )
                .push(control(
                    if i.star { "★" } else { "☆" },
                    Action::Star(i.id),
                    i.star,
                ))
                .push(control(l("Copy", "复制"), Action::Recopy(i.id), false))
                .push(control(l("Remove", "移除"), Action::Delete(i.id), false));
            items = items.push(container(line).style(theme::card).padding(9));
        }
        let mut page = column![search, filters].spacing(10).padding(16);
        if let Some(n) = &self.notice {
            page = page.push(text(n).size(13).style(theme::caption))
        }
        if count == 0 {
            page = page.push(
                container(
                    text(l("No matching items", "暂无符合条件的记录"))
                        .size(14)
                        .style(theme::caption),
                )
                .center(Fill),
            )
        } else {
            page = page.push(scrollable(items).height(Fill))
        }
        page.into()
    }
}

struct Area<'a> {
    id: Id,
    overlay: &'a Overlay,
    picking: bool,
    lang: Language,
}
#[derive(Default)]
struct Gesture {
    start: Option<Point>,
    pointer: Option<Point>,
}
impl Area<'_> {
    fn selection(&self, g: &Gesture, p: Point, size: Size) -> Rectangle {
        if self.picking {
            return Rectangle::new(p, Size::new(1., 1.));
        }
        if let Some(start) = g.start
            && start.distance(p) > 3.
        {
            return document::rect(start, p);
        }
        self.overlay
            .screen
            .windows
            .iter()
            .copied()
            .find(|r| r.contains(p))
            .unwrap_or(Rectangle::with_size(size))
    }
}
fn local(cursor: mouse::Cursor, b: Rectangle) -> Option<Point> {
    cursor.position().map(|p| {
        Point::new(
            (p.x - b.x).clamp(0., b.width),
            (p.y - b.y).clamp(0., b.height),
        )
    })
}
impl canvas::Program<Action, Theme> for Area<'_> {
    type State = Gesture;
    fn update(
        &self,
        g: &mut Gesture,
        event: &iced::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Action>> {
        let iced::Event::Mouse(e) = event else {
            return None;
        };
        // A burst of queued events can share the latest cursor position.
        // Preserve individual motion samples, including the point before a press.
        let p = match e {
            mouse::Event::CursorMoved { position } => local(mouse::Cursor::Available(*position), b),
            _ => g.pointer.or_else(|| local(cursor, b)),
        }?;
        match e {
            mouse::Event::CursorMoved { .. } => g.pointer = Some(p),
            mouse::Event::ButtonPressed(mouse::Button::Left) => g.start = Some(p),
            mouse::Event::ButtonPressed(mouse::Button::Right) => {
                return Some(canvas::Action::publish(Action::Close(self.id)).and_capture());
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if g.start.is_some() => {
                let r = self.selection(g, p, b.size());
                g.start = None;
                if r.width > 0. && r.height > 0. {
                    return Some(canvas::Action::publish(Action::Chosen(self.id, r)).and_capture());
                }
            }
            _ => return None,
        }
        Some(canvas::Action::request_redraw())
    }
    fn draw(
        &self,
        g: &Gesture,
        renderer: &iced::Renderer,
        _: &Theme,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, b.size());
        let pos = cursor.position_in(b);
        let r = pos
            .map(|p| self.selection(g, p, b.size()))
            .unwrap_or_default();
        let (x, y, right, bottom) = (r.x, r.y, r.x + r.width, r.y + r.height);
        for (x, y, w, h) in [
            (0., 0., b.width, y),
            (0., bottom, b.width, b.height - bottom),
            (0., y, x, r.height),
            (right, y, b.width - right, r.height),
        ] {
            if w > 0. && h > 0. {
                frame.fill_rectangle(
                    Point::new(x, y),
                    Size::new(w, h),
                    Color::from_rgba(0., 0., 0., 0.48),
                );
            }
        }
        if let Some(p) = pos {
            let region = self.overlay.screen.crop(r);
            frame.stroke_rectangle(
                r.position(),
                r.size(),
                canvas::Stroke::default()
                    .with_color(Color::WHITE)
                    .with_width(2.),
            );
            let hint = if self.picking {
                let img = &self.overlay.screen.pixels;
                let [r, g, b, _] = img
                    .get_pixel(
                        region.x.min(img.width() - 1),
                        region.y.min(img.height() - 1),
                    )
                    .0;
                format!("#{r:02X}{g:02X}{b:02X}")
            } else {
                format!(
                    "{} × {}   ·   {}",
                    region.w,
                    region.h,
                    self.lang
                        .l("Drag or click  ·  Esc", "拖拽框选或单击窗口  ·  Esc 取消")
                )
            };
            let width = if self.picking { 90. } else { 294. };
            let at = Point::new(
                (p.x + 15.).min(b.width - width - 6.).max(0.),
                if p.y > b.height - 60. {
                    p.y - 46.
                } else {
                    p.y + 18.
                },
            );
            frame.fill(
                &canvas::Path::rounded_rectangle(at, Size::new(width, 31.), 8.into()),
                Color::from_rgba8(30, 31, 35, 0.9),
            );
            frame.fill_text(canvas::Text {
                content: hint,
                position: at + iced::Vector::new(10., 6.),
                color: Color::WHITE,
                size: 13.into(),
                shaping: iced::widget::text::Shaping::Advanced,
                ..Default::default()
            });
        }
        vec![frame.into_geometry()]
    }
    fn mouse_interaction(&self, _: &Gesture, _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        mouse::Interaction::Crosshair
    }
}

struct Drawing<'a> {
    scale: f32,
    pad: f32,
    ed: &'a Editor,
}
impl canvas::Program<Action, Theme> for Drawing<'_> {
    type State = bool;
    fn update(
        &self,
        drag: &mut bool,
        event: &iced::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Action>> {
        let iced::Event::Mouse(e) = event else {
            return None;
        };
        let position = || {
            let cursor = if let mouse::Event::CursorMoved { position } = e {
                mouse::Cursor::Available(*position)
            } else {
                cursor
            };
            local(cursor, b)
                .map(|p| Point::new(p.x / self.scale - self.pad, p.y / self.scale - self.pad))
        };
        let change = match e {
            mouse::Event::ButtonPressed(mouse::Button::Left) if cursor.is_over(b) => {
                *drag = true;
                Edit::Down(position()?, 6. / self.scale)
            }
            mouse::Event::CursorMoved { .. } if *drag => Edit::Move(position()?),
            mouse::Event::ButtonReleased(mouse::Button::Left) if *drag => {
                *drag = false;
                Edit::Up
            }
            _ => return None,
        };
        Some(canvas::Action::publish(Action::Change(change)).and_capture())
    }
    fn draw(
        &self,
        _: &bool,
        renderer: &iced::Renderer,
        _: &Theme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let Some(mark) = self.ed.selected() else {
            return vec![];
        };
        let r = mark
            .bounds()
            .expand(mark.width * if mark.tool == Tool::Number { 4. } else { 1. });
        let mut frame = canvas::Frame::new(renderer, b.size());
        let center = r.center();
        frame.translate(iced::Vector::new(
            (center.x + self.pad) * self.scale,
            (center.y + self.pad) * self.scale,
        ));
        frame.rotate(mark.angle.to_radians());
        let size = Size::new(r.width * self.scale + 6., r.height * self.scale + 6.);
        for (width, color) in [(2.5, Color::WHITE), (1.3, Color::from_rgb8(0, 122, 255))] {
            frame.stroke_rectangle(
                Point::new(-size.width / 2., -size.height / 2.),
                size,
                canvas::Stroke::default()
                    .with_color(color)
                    .with_width(width),
            );
        }
        vec![frame.into_geometry()]
    }
    fn mouse_interaction(&self, drag: &bool, _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        if *drag {
            mouse::Interaction::Grabbing
        } else if self.ed.tool == Tool::Select {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Crosshair
        }
    }
}
