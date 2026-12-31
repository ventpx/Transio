mod color;
#[cfg(test)]
mod interaction_tests;
mod loupe;
mod pinned;
mod reading;
mod resize;
use super::*;
use crate::theme::{self, Theme};
use crate::view::icons::{Symbol, symbol_image, symbol_on_accent};
use iced::{
    Alignment, Color, Element, Fill, mouse,
    widget::{
        button, canvas, column, container, image, mouse_area, opaque, pin, responsive, row,
        scrollable, space, stack, text, text_input, tooltip,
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
fn bar_option<'a>(name: impl Into<String>, edit: Edit, selected: bool) -> Ui<'a> {
    button(container(text(name.into()).size(13)).center_y(28))
        .padding([0, 10])
        .style(move |t, status| bar_button(t, status, selected))
        .on_press(Action::Change(edit))
        .into()
}
fn edit<'a>(name: impl Into<String>, e: Edit) -> Ui<'a> {
    bar_option(name, e, false)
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
const GAP: f32 = 8.;
const BAR_HEIGHT: f32 = 42.;
const BUTTON_GAP: f32 = 2.;
const DIVIDER_WIDTH: f32 = 8.;

fn bar_button(t: &Theme, status: button::Status, highlighted: bool) -> button::Style {
    let mut style = if highlighted {
        theme::primary(t, status)
    } else {
        theme::quiet(t, status)
    };
    style.border = style.border.rounded(BAR_HEIGHT / 2.);
    if t.high_contrast && highlighted {
        style.border = style.border.width(1.).color(theme::ink(t));
    }
    style
}

fn bar_material(t: &Theme) -> container::Style {
    let mut style = material(t);
    style.border = style.border.rounded(BAR_HEIGHT / 2.);
    if !t.high_contrast {
        style.border = style.border.width(0.5);
    }
    style
}

fn material(t: &Theme) -> container::Style {
    let edge = if t.high_contrast {
        theme::separator(t)
    } else {
        theme::ink(t).scale_alpha(0.16)
    };
    container::Style {
        background: Some(
            theme::original_color(t, 0xfafafc, 0x363639)
                .scale_alpha(if t.high_contrast { 1. } else { 0.94 })
                .into(),
        ),
        border: iced::Border::default().rounded(18).width(1).color(edge),
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.18),
            offset: iced::Vector::new(0., 3.),
            blur_radius: 12.,
        },
        ..theme::card(t)
    }
}

fn divider<'a>() -> Ui<'a> {
    container(
        container(space().width(1).height(16))
            .style(|t: &Theme| container::background(theme::ink(t).scale_alpha(0.18))),
    )
    .center_x(DIVIDER_WIDTH)
    .into()
}

// Keep normal selections at their original screen coordinates. Only fit a
// new viewport for files, zoom, or a selection too tall to leave a toolbar.
pub(super) fn fits_in_place(size: Size, rect: Rectangle) -> bool {
    let reserve = BAR_HEIGHT + GAP * 2.;
    rect.y >= reserve || rect.y + rect.height + reserve <= size.height
}

pub(super) fn viewport(
    size: Size,
    selection: Option<Rectangle>,
    pixels: Size,
    zoom: f32,
) -> (Rectangle, f32) {
    let reserve = BAR_HEIGHT + GAP * 2.;
    let fit = Size::new(
        (size.width - GAP * 2.).max(1.),
        (size.height - reserve - GAP).max(1.),
    );
    let original = selection.filter(|r| zoom == 1. && fits_in_place(size, *r));
    if let Some(r) = original {
        return (r, (r.width / pixels.width).min(r.height / pixels.height));
    }
    let scale = (fit.width / pixels.width).min(fit.height / pixels.height) * zoom;
    let width = (pixels.width * scale).min(fit.width);
    let height = (pixels.height * scale).min(fit.height);
    (
        Rectangle {
            x: ((size.width - width) / 2.).round(),
            y: ((size.height - reserve - height + GAP) / 2.).floor(),
            width,
            height,
        },
        scale,
    )
}

fn preview_bounds(area: Rectangle, pixels: Size, scale: f32) -> Rectangle {
    let width = pixels.width * scale;
    let height = pixels.height * scale;
    Rectangle {
        x: area.center_x() - width * 0.5,
        y: area.center_y() - height * 0.5,
        width,
        height,
    }
}

fn toolbar_position(size: Size, art: Rectangle, width: f32) -> Point {
    let below = art.y + art.height + GAP;
    let y = if below + BAR_HEIGHT + GAP <= size.height {
        below
    } else {
        art.y - BAR_HEIGHT - GAP
    };
    Point::new(
        (art.x + art.width - width)
            .min(size.width - GAP - width)
            .max(GAP),
        y.max(GAP),
    )
}

impl Session {
    fn toolbar(&self, lang: Language, dark: bool, upload: bool, width: f32) -> (Ui<'_>, f32) {
        use Action::{Change, Output as Send};
        let l = |en, zh| lang.l(en, zh);
        let ed = &self.editor;
        let scroll = self.region.is_some();
        let count = document::TOOLS.len() + 10 + usize::from(upload) + usize::from(scroll);
        // One button plus both end insets always spans the bar height.
        let fixed = BAR_HEIGHT + 2. * (DIVIDER_WIDTH + BUTTON_GAP);
        let steps = (count - 1) as f32;
        let pitch = ((width - fixed) / steps).floor().clamp(30., 34.);
        let diameter = pitch - BUTTON_GAP;
        let inset = (BAR_HEIGHT - diameter) / 2.;
        // Start the scrolling strip on a whole button, leaving Copy visible.
        let visible_steps = ((width - fixed) / pitch).floor().min(steps);
        let length = (fixed + visible_steps * pitch).max(BAR_HEIGHT).min(width);
        let item = |icon, label: &'static str, action: Option<Action>, selected| {
            let enabled = action.is_some();
            let highlighted = enabled && (selected || matches!(icon, Symbol::CopyImage));
            let glyph = if highlighted {
                symbol_on_accent(icon)
            } else {
                symbol_image(icon, dark)
            };
            let b = button(
                container(image(glyph).width(20).height(20).opacity(if enabled {
                    1.
                } else {
                    0.38_f32
                }))
                .center(diameter),
            )
            .padding(0)
            .style(move |t, status| bar_button(t, status, highlighted))
            .on_press_maybe(action);
            tooltip(b, text(label).size(12), tooltip::Position::Top)
                .delay(std::time::Duration::from_millis(280))
                .gap(9)
                .snap_within_viewport(true)
                .style(theme::card)
        };
        let mut tools = row![].spacing(BUTTON_GAP).align_y(Alignment::Center);
        let icons = [
            (Symbol::Select, l("Select", "选择")),
            (Symbol::Rectangle, l("Rectangle", "矩形")),
            (Symbol::Oval, l("Ellipse", "椭圆")),
            match ed.tool {
                Tool::Line => (Symbol::Line, l("Line", "直线")),
                Tool::Dashed => (Symbol::Dashed, l("Dashed line", "虚线")),
                _ => (Symbol::Arrow, l("Arrow or line", "箭头与线条")),
            },
            (Symbol::Pencil, l("Pen", "画笔")),
            (Symbol::Highlight, l("Highlight", "高亮")),
            (
                Symbol::Mosaic,
                l("Mosaic · brush or box", "马赛克 · 涂抹或框选"),
            ),
            (Symbol::Number, l("Number", "序号")),
            (Symbol::Text, l("Text", "文字")),
        ];
        for (t, (icon, label)) in document::TOOLS.into_iter().zip(icons) {
            let active = !self.reader.open
                && (ed.tool == t
                    || (t == Tool::Arrow && ed.tool.is_line())
                    || (t == Tool::Mosaic && ed.tool.is_mosaic()));
            let edit = if active {
                Edit::Toggle(Panel::Properties)
            } else {
                Edit::Tool(t)
            };
            tools = tools.push(item(icon, label, Some(Change(edit)), active));
        }
        tools = tools
            .push(item(
                Symbol::Properties,
                l("Properties & zoom", "属性与缩放"),
                Some(Change(Edit::Toggle(Panel::Properties))),
                self.panel == Some(Panel::Properties),
            ))
            .push(item(
                Symbol::Style,
                l("Style", "美化"),
                Some(Change(Edit::Toggle(Panel::Style))),
                self.panel == Some(Panel::Style),
            ))
            .push(divider())
            .push(item(
                Symbol::Undo,
                l("Undo", "撤销"),
                ed.can_undo(false).then_some(Change(Edit::Undo(false))),
                false,
            ))
            .push(item(
                Symbol::Redo,
                l("Redo", "重做"),
                ed.can_undo(true).then_some(Change(Edit::Undo(true))),
                false,
            ))
            .push(divider());
        if scroll {
            let available = ed.design.marks.is_empty() && !self.busy;
            tools = tools.push(item(
                Symbol::Scroll,
                l("Scroll capture before annotating", "长截图 · 标注前可用"),
                available.then_some(Action::Scroll),
                false,
            ));
        }
        tools = tools
            .push(item(
                Symbol::ScanText,
                l("Recognize text locally", "提取文字 · 本机识别"),
                (!self.busy).then_some(Action::Read(reader::Command::Original)),
                self.reader.open && !self.reader.translated,
            ))
            .push(item(
                Symbol::Translate,
                l("Translate selection", "翻译选区"),
                (!self.busy).then_some(Action::Read(reader::Command::Translate)),
                self.reader.open && self.reader.translated,
            ));
        tools = tools.push(item(
            Symbol::Cancel,
            l("Cancel · Esc", "取消 · Esc"),
            Some(Action::Close(self.id)),
            false,
        ));
        let send = |out| (!self.busy).then_some(Send(out));
        tools = tools
            .push(item(
                Symbol::Pin,
                l("Pin", "钉图"),
                send(Output::Pin),
                false,
            ))
            .push(item(
                Symbol::Save,
                l("Save…", "另存为…"),
                send(Output::Save),
                false,
            ));
        if upload {
            tools = tools.push(item(
                Symbol::Upload,
                l("Upload", "上传"),
                send(Output::Upload),
                false,
            ));
        }
        let copy = item(
            Symbol::CopyImage,
            l("Copy · Enter", "复制 · Enter"),
            send(Output::Copy),
            false,
        );
        let line: Ui = if visible_steps < steps {
            let strip = scrollable(tools)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                ))
                .width((length - 2. * inset - pitch).max(1.));
            row![strip, copy].spacing(BUTTON_GAP).into()
        } else {
            tools.push(copy).into()
        };
        (
            opaque(container(line).padding(inset).style(bar_material)),
            length,
        )
    }

    fn properties(&self, lang: Language) -> Bar<'_> {
        let l = |en, zh| lang.l(en, zh);
        let ed = &self.editor;
        let mut props = bar();
        let tool = ed.selected().map(|m| m.tool).unwrap_or(ed.tool);
        if tool.is_line() {
            for (kind, label) in [
                (Tool::Arrow, l("Arrow", "箭头")),
                (Tool::Line, l("Line", "直线")),
                (Tool::Dashed, l("Dashed", "虚线")),
            ] {
                props = props.push(bar_option(label, Edit::Line(kind), tool == kind));
            }
        }
        if ed.tool.is_mosaic() {
            for (mode, label) in [
                (Tool::Mosaic, l("Brush", "涂抹")),
                (Tool::MosaicBox, l("Box", "框选")),
            ] {
                props = props.push(bar_option(label, Edit::Tool(mode), ed.tool == mode));
            }
        }
        if tool != Tool::Select {
            if !tool.is_mosaic() {
                for color in COLORS {
                    props = props.push(
                        tooltip(
                            color::swatch(Some(color), ed.color),
                            text(format!("#{color:06X}")).size(12),
                            tooltip::Position::Bottom,
                        )
                        .style(theme::card),
                    );
                }
                props = props.push(
                    tooltip(
                        color::swatch(None, ed.color),
                        text(l("Custom color", "自定义颜色")).size(12),
                        tooltip::Position::Top,
                    )
                    .style(theme::card),
                );
            }
            let width = if tool == Tool::Mosaic {
                document::brush_radius(ed.width) * 2.
            } else {
                ed.width
            };
            let step = |delta: f32, enabled: bool| {
                // Center the strokes themselves, independent of the font baseline.
                let stroke_style = move |t: &Theme| {
                    let ink = if enabled || t.high_contrast {
                        theme::ink(t)
                    } else {
                        // Opaque ink keeps the plus sign uniform where its strokes cross.
                        theme::original_color(t, 0x90939f, 0x8c8f99)
                    };
                    container::Style {
                        border: iced::Border::default().rounded(1),
                        ..container::background(ink)
                    }
                };
                let stroke = |w: f32, h: f32| {
                    container(container(space().width(w).height(h)).style(stroke_style)).center(28)
                };
                button(stack![
                    stroke(9., 1.4),
                    (delta > 0.).then(|| stroke(1.4, 9.))
                ])
                .padding(0)
                .style(|t, status| {
                    let mut style = theme::secondary(t, status);
                    style.border = style.border.rounded(14);
                    style
                })
                .on_press_maybe(enabled.then_some(Action::Change(Edit::Width(delta))))
            };
            props = props
                .push(divider())
                .push(step(-1., ed.width > 1.))
                .push(
                    tooltip(
                        button(
                            container(text(format!("{width:.0} px")).size(13))
                                .center_x(50)
                                .center_y(28),
                        )
                        .padding(0)
                        .style(|t, status| bar_button(t, status, false))
                        .on_press(Action::Change(Edit::Width(DEFAULT_WIDTH - ed.width))),
                        text(l("Reset thickness", "恢复默认粗细")).size(12),
                        tooltip::Position::Top,
                    )
                    .style(theme::card),
                )
                .push(step(1., ed.width < 64.));
        }
        if let Some(m) = ed.selected() {
            props = props
                .push(edit(l("Smaller", "缩小"), Edit::Scale(1. / 1.15)))
                .push(edit(l("Larger", "放大"), Edit::Scale(1.15)))
                .push(edit("↶ 15°", Edit::Rotate(-15.)))
                .push(edit("↷ 15°", Edit::Rotate(15.)));
            if m.tool == Tool::Number || m.tool.is_line() {
                props = props
                    .push(text(l("Curve", "弯曲")).size(12))
                    .push(edit("−", Edit::Bend(-0.15)))
                    .push(edit("+", Edit::Bend(0.15)));
            }
            props = props.push(edit(l("Delete", "删除"), Edit::Delete));
        }
        props
    }

    fn custom_color(&self, lang: Language) -> Bar<'_> {
        let c = color::rgb(self.editor.color);
        bar()
            .push(canvas(color::Spectrum).width(240).height(32))
            .push(
                container(space().width(22).height(22)).style(move |_| container::Style {
                    background: Some(c.into()),
                    border: iced::Border::default().rounded(11),
                    ..Default::default()
                }),
            )
            .push(text("#").size(13))
            .push(
                text_input("RRGGBB", &self.hex)
                    .size(13)
                    .width(86)
                    .on_input(|s| Action::Change(Edit::Hex(s)))
                    .on_submit(Action::Change(Edit::Toggle(Panel::Properties))),
            )
            .push(edit(
                lang.l("Done", "完成"),
                Edit::Toggle(Panel::Properties),
            ))
    }

    fn style_options(&self, lang: Language) -> Bar<'_> {
        let l = |en, zh| lang.l(en, zh);
        let loading = matches!(self.wallpaper_state, WallpaperState::Loading(_));
        let has_wallpaper = self.editor.wallpaper.is_some()
            || loading
            || matches!(self.wallpaper_state, WallpaperState::Available(_));
        let d = self.editor.design.style.available(has_wallpaper);
        let mut style = bar();
        for (bg, name) in [
            (Background::None, l("None", "无")),
            (Background::Twilight, l("Twilight", "暮蓝")),
            (Background::Sunset, l("Sunset", "落日")),
            (Background::Blur, l("Blur", "模糊")),
            (
                Background::Wallpaper,
                if loading {
                    l("Loading…", "载入中…")
                } else {
                    l("Wallpaper", "桌面壁纸")
                },
            ),
        ] {
            if bg == Background::Wallpaper && !has_wallpaper {
                continue;
            }
            style = style.push(bar_option(name, Edit::Background(bg), d.background == bg));
        }
        style = style
            .push(divider())
            .push(text(l("Corners", "圆角")).size(12))
            .push(edit("−", Edit::Radius(-4)))
            .push(text(d.radius()).size(12))
            .push(edit("+", Edit::Radius(4)));
        if d.background != Background::None {
            style = style
                .push(text(l("Outer", "外圈")).size(12))
                .push(edit("−", Edit::OuterRadius(-4)))
                .push(text(d.outer_radius).size(12))
                .push(edit("+", Edit::OuterRadius(4)))
                .push(text(l("Inset", "边距")).size(12))
                .push(edit("−", Edit::Padding(-8)))
                .push(text(d.padding).size(12))
                .push(edit("+", Edit::Padding(8)))
                .push(bar_option(l("Shadow", "阴影"), Edit::Shadow, d.shadow));
        }
        style
    }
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
                .height(Fill),
                canvas(loupe::Loupe::Screen(&o.screen, lang))
                    .width(Fill)
                    .height(Fill)
            ]
            .into();
        }
        if let Some(pin) = self.pins.get(&id) {
            return stack![
                image(pin.clone()).width(Fill).height(Fill),
                canvas(pinned::Pin(id)).width(Fill).height(Fill),
            ]
            .into();
        }
        if self.history == Some(id) {
            return self.recent(lang, dark);
        }
        if let Some(s) = &self.scroll
            && s.owns(id)
        {
            if s.edges.contains(&id) {
                return container(space().width(Fill).height(Fill))
                    .style(|_| container::background(SELECTION_BLUE))
                    .into();
            }
            // Native clipping supplies the outer corners. An inset card
            // or a drawn shadow here would reveal the RGB window backing.
            let surface = |t: &Theme| container::Style {
                background: Some(theme::paper(t).into()),
                text_color: Some(theme::ink(t)),
                ..Default::default()
            };
            if id == s.preview {
                return container(
                    image(s.thumbnail.clone())
                        .width(Fill)
                        .height(Fill)
                        .content_fit(iced::ContentFit::Contain),
                )
                .width(Fill)
                .height(Fill)
                .style(surface)
                .into();
            }
            use scroll::Outcome::*;
            let hint = match s.status {
                Lost => l("Scroll back slowly", "请缓慢回滚以恢复匹配"),
                Limit => l("Capture limit reached", "已达采集上限"),
                Revisited => l("Previous content kept", "已保留之前的内容"),
                _ => l("Scroll inside the frame", "在选区内滚动"),
            };
            let size = format!("{} × {} px", s.region.w, s.height);
            let mut status = column![text(size).size(12)].width(Fill);
            if s.layout.controls.width >= 300. {
                status = status.push(
                    text(self.notice.as_deref().unwrap_or(hint))
                        .size(11)
                        .style(theme::caption)
                        .wrapping(text::Wrapping::None),
                );
            }
            return container(
                row![
                    status,
                    control(l("Cancel", "取消"), Action::Close(id), false),
                    primary(l("Finish", "结束长截图"), Action::Finish)
                ]
                .align_y(Alignment::Center)
                .spacing(4),
            )
            .padding([0, 9])
            .width(Fill)
            .center_y(Fill)
            .style(surface)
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
        dark: bool,
    ) -> Ui<'a> {
        let l = move |en, zh| lang.l(en, zh);
        let ed = &s.editor;
        let d = ed.design.style.available(ed.wallpaper.is_some());
        let pad = if d.background == Background::None {
            0.
        } else {
            d.padding as f32
        };
        let (width, height) = s.dimensions();
        let pixels = Size::new(width as f32 + pad * 2., height as f32 + pad * 2.);
        let selection = s.region.map(|r| r.rect);
        responsive(move |size| {
            let (area, scale) = viewport(size, selection, pixels, s.zoom);
            let writing = s.editing_text().map(|mark| {
                let pos = mark.points[0];
                let font = (mark.width * 6. * scale).clamp(10., 200.);
                let anchor = Point::new((pos.x + pad) * scale, (pos.y + pad) * scale);
                let x = anchor.x.clamp(0., (pixels.width * scale - 48.).max(0.));
                let y = anchor
                    .y
                    .clamp(0., (pixels.height * scale - font * 1.35).max(0.));
                let grip = if x >= 20. {
                    Rectangle {
                        x: x - 19.,
                        y,
                        width: 18.,
                        height: (font * 1.35).max(18.),
                    }
                } else {
                    Rectangle {
                        x,
                        y: if y >= 20. {
                            y - 19.
                        } else {
                            y + font * 1.35 + 1.
                        },
                        width: 18.,
                        height: 18.,
                    }
                };
                let ink = color::rgb(mark.color);
                let backdrop = if ink.r * 0.299 + ink.g * 0.587 + ink.b * 0.114 > 0.53 {
                    Color::BLACK
                } else {
                    Color::WHITE
                };
                let field = text_input(l("Enter text", "输入文字"), &mark.text)
                    .id("capture-text")
                    .padding(0)
                    .size(font)
                    .line_height(iced::widget::text::LineHeight::Relative(1.35))
                    .width((mark.bounds().width * scale + 24.).max(font * 4.5))
                    .style(move |_, _| text_input::Style {
                        background: backdrop.scale_alpha(0.84).into(),
                        border: iced::Border::default().rounded(3),
                        icon: ink,
                        placeholder: ink.scale_alpha(0.7),
                        value: ink,
                        selection: ink.scale_alpha(0.28),
                    })
                    .on_input(|v| Action::Change(Edit::Text(v)))
                    .on_submit(Action::Change(Edit::CommitText));
                (grip, pin(field).x(x).y(y))
            });
            let mut art = stack![
                image(s.render.clone())
                    .content_fit(iced::ContentFit::Fill)
                    .width(Fill)
                    .height(Fill),
                canvas(Drawing {
                    grip: writing.as_ref().map(|(g, _)| *g),
                    scale,
                    pad,
                    ed,
                    zoomed: s.zoom > 1.
                })
                .width(Fill)
                .height(Fill)
            ]
            .width(pixels.width * scale)
            .height(pixels.height * scale);
            if let Some((_, input)) = writing {
                art = art.push(input);
            }
            if s.reader.open && !s.reader.translated {
                art = art.push(reading::lines(&s.reader, s.dimensions(), scale, pad));
            }
            let content = container(art)
                .center_x((pixels.width * scale).max(area.width))
                .center_y((pixels.height * scale).max(area.height));
            let stage = scrollable(content)
                .direction(scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::hidden(),
                    horizontal: scrollable::Scrollbar::hidden(),
                })
                .width(area.width)
                .height(area.height)
                .on_scroll(move |viewport| {
                    let off = viewport.absolute_offset();
                    Action::Pan(s.id, iced::Vector::new(off.x, off.y))
                });
            let background: Ui = if let Some(overlay) = &s.backdrop {
                let screen = image(overlay.handle.clone())
                    .content_fit(iced::ContentFit::Fill)
                    .width(Fill)
                    .height(Fill);
                if s.resizing.is_some() {
                    screen.into()
                } else {
                    stack![
                        screen,
                        container(space().width(Fill).height(Fill))
                            .style(|_| container::background(Color::BLACK.scale_alpha(0.48)))
                    ]
                    .into()
                }
            } else {
                mouse_area(space().width(Fill).height(Fill))
                    .on_press(Action::Drag(s.id))
                    .into()
            };
            // Keep pointer deltas relative to the original viewport. The visible
            // frame follows the centered, padded image, including during a drag.
            let (frame, fit) = if let (Some(rect), Some(overlay)) = (s.resizing, &s.backdrop)
                && !s.plain()
            {
                let region = overlay.screen.crop(rect);
                let live = Size::new(region.w as f32 + 2. * pad, region.h as f32 + 2. * pad);
                let fit = (rect.width / live.width).min(rect.height / live.height);
                (preview_bounds(rect, live, fit), fit)
            } else if pad > 0. && s.zoom == 1. {
                (preview_bounds(area, pixels, scale), scale)
            } else {
                (s.resizing.unwrap_or(area), scale)
            };
            let available = (size.width - GAP * 2.).max(24.);
            let (toolbar, width) = s.toolbar(lang, dark, !p.endpoint.is_empty(), available);
            let mut at = toolbar_position(size, frame, width);
            if selection.is_none() || s.zoom > 1. {
                at.x = ((size.width - width) * 0.5).round();
            }
            let stage: Ui = if s.resizing.is_some() {
                let radius = if d.background == Background::None {
                    d.radius()
                } else {
                    d.outer_radius
                };
                canvas(resize::Preview {
                    area: frame,
                    render: (!s.plain()).then_some(&s.render),
                    radius: radius as f32 * fit,
                })
                .width(Fill)
                .height(Fill)
                .into()
            } else {
                pin(stage).position(area.position()).into()
            };
            let mut layers = stack![background, stage];
            if let (Some(overlay), Some(rect)) = (&s.backdrop, selection)
                && s.zoom == 1.
                && !s.busy
            {
                layers = layers.push(
                    canvas(resize::Handles {
                        screen: &overlay.screen,
                        rect,
                        area: frame,
                        viewport: area.size(),
                        resizing: s.resizing,
                    })
                    .width(Fill)
                    .height(Fill),
                );
            }
            layers = layers.push(pin(toolbar).position(at));
            let area = frame;
            if s.resizing.is_some() && s.panel != Some(Panel::Style) {
                return layers.into();
            }
            if s.reader.open {
                return layers
                    .push(reading::panel(&s.reader, lang, size, area, at))
                    .into();
            }
            let extra: Option<Ui> = if let Some(message) = &self.notice {
                Some(text(message.as_str()).size(13).style(theme::warning).into())
            } else if s.busy {
                Some(text(l("Processing…", "正在处理…")).size(13).into())
            } else {
                s.panel.map(|panel| {
                    let mut options = match panel {
                        Panel::Properties => s.properties(lang),
                        Panel::Style => s.style_options(lang),
                        Panel::Color => s.custom_color(lang),
                    };
                    if panel == Panel::Properties && ed.selected.is_none() {
                        options = options
                            .push(
                                text(format!(
                                    "{} × {}",
                                    pixels.width as u32, pixels.height as u32
                                ))
                                .size(12)
                                .style(theme::caption),
                            )
                            .push(edit("−", Edit::Zoom(0.8)))
                            .push(text(format!("{:.0}%", s.zoom * 100.)).size(12))
                            .push(edit("+", Edit::Zoom(1.25)));
                    }
                    scrollable(options)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::hidden(),
                        ))
                        .into()
                })
            };
            if let Some(extra) = extra {
                let y = if at.y + 2. * (BAR_HEIGHT + GAP) <= size.height && at.y > area.y {
                    at.y + BAR_HEIGHT + GAP
                } else if at.y > area.y && area.y >= BAR_HEIGHT + GAP * 2. {
                    area.y - BAR_HEIGHT - GAP
                } else if at.y >= BAR_HEIGHT + GAP * 2. {
                    at.y - BAR_HEIGHT - GAP
                } else {
                    at.y + BAR_HEIGHT + GAP
                };
                // Keep the style choices visible unless they would cover a handle.
                if s.resizing.is_some() && y < area.y + area.height && y + BAR_HEIGHT > area.y {
                    return layers.into();
                }
                let right = (at.x + width).max(available.min(width.max(810.)) + GAP);
                let padding = if s.panel == Some(Panel::Color) || s.busy || self.notice.is_some() {
                    [5, 12]
                } else {
                    [5, 5]
                };
                let panel = opaque(container(extra).padding(padding).style(bar_material));
                layers = layers.push(pin(container(panel).align_right(right - GAP)).x(GAP).y(y));
            }
            // The read-only loupe stays above both bars without shifting the
            // handles' canvas state when a resize starts.
            if s.resizing.is_none()
                && !s.busy
                && !s.typing
                && s.panel != Some(Panel::Color)
                && ed.tool == Tool::Select
            {
                layers = layers.push(
                    canvas(loupe::Loupe::Image(s, lang, area, scale, pad))
                        .width(Fill)
                        .height(Fill),
                );
            }
            layers.into()
        })
        .into()
    }

    fn recent(&self, lang: Language, dark: bool) -> Ui<'_> {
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
                    let color = loupe::swatch(&i.value).unwrap_or(Color::TRANSPARENT);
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
                    column![
                        image(symbol_image(Symbol::History, dark))
                            .width(38)
                            .height(38)
                            .opacity(0.6_f32),
                        text(if lib.items.is_empty() {
                            l("No captures yet", "暂无截图记录")
                        } else {
                            l("No matching items", "暂无符合条件的记录")
                        })
                        .size(15)
                        .style(theme::caption),
                    ]
                    .spacing(12)
                    .align_x(Alignment::Center),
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
const SELECTION_BLUE: Color = Color::from_rgb8(0, 122, 255);

fn selection_outline(frame: &mut canvas::Frame, rect: Rectangle) {
    // Centre the stroke on the first row of pixels, including at screen edges.
    if rect.width > 1. && rect.height > 1. {
        let outline = rect.shrink(0.5);
        frame.stroke_rectangle(
            outline.position(),
            outline.size(),
            canvas::Stroke::default()
                .with_color(SELECTION_BLUE)
                .with_width(1.),
        );
    }
}

fn dim(frame: &mut canvas::Frame, r: Rectangle, b: Size) {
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
        dim(&mut frame, r, b.size());
        if let Some(p) = pos {
            let region = self.overlay.screen.crop(r);
            if self.picking {
                frame.stroke_rectangle(
                    r.position(),
                    r.size(),
                    canvas::Stroke::default()
                        .with_color(Color::WHITE)
                        .with_width(2.),
                );
            } else {
                selection_outline(&mut frame, r);
            }
            if g.start.is_none() || self.picking {
                return vec![frame.into_geometry()];
            }
            let hint = format!(
                "{} × {}   ·   {}",
                region.w,
                region.h,
                self.lang.l("Release to edit", "松开鼠标开始标注")
            );
            let width = 234.;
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
            frame.with_clip(Rectangle::new(at, Size::new(width, 31.)), |frame| {
                frame.fill_text(canvas::Text {
                    content: hint,
                    position: at + iced::Vector::new(10., 6.),
                    color: Color::WHITE,
                    size: 13.into(),
                    shaping: iced::widget::text::Shaping::Advanced,
                    ..Default::default()
                });
            });
        }
        vec![frame.into_geometry()]
    }
    fn mouse_interaction(&self, _: &Gesture, _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        mouse::Interaction::Crosshair
    }
}

#[derive(Default)]
struct StrokeInput {
    pointer: Option<Point>,
    dragging: bool,
}

struct Drawing<'a> {
    grip: Option<Rectangle>,
    zoomed: bool,
    scale: f32,
    pad: f32,
    ed: &'a Editor,
}
impl canvas::Program<Action, Theme> for Drawing<'_> {
    type State = StrokeInput;
    fn update(
        &self,
        input: &mut StrokeInput,
        event: &iced::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Action>> {
        let iced::Event::Mouse(e) = event else {
            return None;
        };
        let source =
            |p: Point| Point::new(p.x / self.scale - self.pad, p.y / self.scale - self.pad);
        let change = match e {
            mouse::Event::CursorMoved { position } => {
                // In a burst, the shared cursor can already be at mouse-up.
                // Retain the event immediately before the press. A zoomed
                // scrollable supplies translated coordinates via the cursor.
                let sample = if self.zoomed {
                    cursor.land()
                } else {
                    mouse::Cursor::Available(*position)
                };
                input.pointer = sample.position_in(b);
                if !input.dragging {
                    return (self.ed.tool == Tool::Mosaic).then(canvas::Action::request_redraw);
                }
                Edit::Move(source(local(sample, b)?))
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) if cursor.is_over(b) => {
                let p = input
                    .pointer
                    .take()
                    .filter(|_| !self.zoomed)
                    .or_else(|| cursor.position_in(b))?;
                input.dragging = true;
                if self.grip.is_some_and(|r| r.contains(p)) {
                    Edit::GrabText(source(p))
                } else {
                    Edit::Down(source(p), 6. / self.scale)
                }
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if input.dragging => {
                *input = StrokeInput::default();
                Edit::Up
            }
            _ => return None,
        };
        Some(canvas::Action::publish(Action::Change(change)).and_capture())
    }
    fn draw(
        &self,
        _: &StrokeInput,
        renderer: &iced::Renderer,
        _: &Theme,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if let Some(r) = self.grip {
            let mut frame = canvas::Frame::new(renderer, b.size());
            frame.fill(
                &canvas::Path::rounded_rectangle(r.position(), r.size(), 4.into()),
                Color::BLACK.scale_alpha(0.56),
            );
            for x in [-2., 2.] {
                for y in [-4., 0., 4.] {
                    frame.fill(
                        &canvas::Path::circle(r.center() + iced::Vector::new(x, y), 1.15),
                        Color::WHITE,
                    );
                }
            }
            return vec![frame.into_geometry()];
        }
        if self.ed.tool != Tool::Mosaic {
            return vec![];
        }
        let Some(pos) = cursor.position_in(b) else {
            return vec![];
        };
        let mut frame = canvas::Frame::new(renderer, b.size());
        let circle = canvas::Path::circle(pos, document::brush_radius(self.ed.width) * self.scale);
        for (width, color) in [(2., Color::BLACK.scale_alpha(0.5)), (1., Color::WHITE)] {
            frame.stroke(
                &circle,
                canvas::Stroke::default()
                    .with_color(color)
                    .with_width(width),
            );
        }
        vec![frame.into_geometry()]
    }
    fn mouse_interaction(
        &self,
        input: &StrokeInput,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if !cursor.is_over(b) && !input.dragging {
            mouse::Interaction::None
        } else if self
            .grip
            .is_some_and(|r| cursor.position_in(b).is_some_and(|p| r.contains(p)))
        {
            mouse::Interaction::Grab
        } else if input.dragging && self.ed.tool == Tool::Select {
            mouse::Interaction::Grabbing
        } else if self.ed.tool == Tool::Select {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Crosshair
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_mouse_events_preserve_the_start_of_a_brush_stroke() {
        use canvas::Program;
        let mut editor = Editor::new(3.);
        editor.tool = Tool::Mosaic;
        let drawing = Drawing {
            grip: None,
            zoomed: false,
            scale: 0.5,
            pad: 0.,
            ed: &editor,
        };
        let mut state = StrokeInput::default();
        let bounds = Rectangle {
            x: 100.,
            y: 50.,
            width: 300.,
            height: 200.,
        };
        let end = Point::new(310., 110.);
        let mut send = |event| {
            drawing
                .update(
                    &mut state,
                    &iced::Event::Mouse(event),
                    bounds,
                    mouse::Cursor::Available(end),
                )
                .and_then(|action| action.into_inner().0)
        };
        send(mouse::Event::CursorMoved {
            position: Point::new(120., 90.),
        });
        assert!(
            matches!(send(mouse::Event::ButtonPressed(mouse::Button::Left)),Some(Action::Change(Edit::Down(p,_))) if p == Point::new(40.,80.))
        );
        assert!(
            matches!(send(mouse::Event::CursorMoved{position:end}),Some(Action::Change(Edit::Move(p))) if p == Point::new(420.,120.))
        );
        assert!(matches!(
            send(mouse::Event::ButtonReleased(mouse::Button::Left)),
            Some(Action::Change(Edit::Up))
        ));
    }

    #[test]
    fn toolbar_follows_selection_without_covering_the_art() {
        let size = Size::new(1280., 720.);
        for (x, y, w, h) in [
            (150., 120., 800., 400.),
            (50., 640., 50., 60.),
            (0., 0., 1280., 720.),
            (0., 0., 20., 20.),
        ] {
            let rect = Rectangle {
                x,
                y,
                width: w,
                height: h,
            };
            let (art, scale) = viewport(size, Some(rect), Size::new(w * 2., h * 2.), 1.);
            let pos = toolbar_position(size, art, 640.);
            assert!(pos.x >= GAP && pos.x + 640. <= size.width - GAP);
            assert!(pos.y >= GAP && pos.y + BAR_HEIGHT <= size.height - GAP);
            assert!(pos.y >= art.y + art.height + GAP || pos.y + BAR_HEIGHT + GAP <= art.y);
            if h < 720. {
                assert_eq!(rect, art);
                assert_eq!(scale, 0.5);
            }
            if w == 800. {
                assert_eq!(pos, Point::new(x + w - 640., y + h + GAP));
            }
        }
    }
}
