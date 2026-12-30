//! App-wide defaults, including controls created internally by iced (picker menus).
use iced::theme::{Base, Mode, Palette, Style};
use iced::widget::{
    button, checkbox, container, overlay::menu, pane_grid, pick_list, progress_bar, rule,
    scrollable, text, text_editor, text_input, toggler,
};
use iced::{Border, Color, Shadow, Vector};

pub const CARD: f32 = 14.;
pub const CONTROL: f32 = 8.;

#[derive(Clone, Debug)]
pub struct Theme {
    base: iced::Theme,
    pub high_contrast: bool,
}

impl Theme {
    pub fn new(base: iced::Theme) -> Self {
        #[cfg(target_os = "macos")]
        let high_contrast = objc2_app_kit::NSWorkspace::sharedWorkspace()
            .accessibilityDisplayShouldIncreaseContrast();
        #[cfg(not(target_os = "macos"))]
        let high_contrast = false;
        Self {
            base,
            high_contrast,
        }
    }
}

impl std::ops::Deref for Theme {
    type Target = iced::Theme;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl Base for Theme {
    fn default(preference: Mode) -> Self {
        Self::new(Base::default(preference))
    }
    fn mode(&self) -> Mode {
        self.base.mode()
    }
    fn base(&self) -> Style {
        self.base.base()
    }
    fn palette(&self) -> Option<Palette> {
        Some(self.base.palette())
    }
    fn name(&self) -> &str {
        self.base.name()
    }
}

pub fn original_color(theme: &Theme, light: u32, dark: u32) -> Color {
    let v = if theme.extended_palette().is_dark {
        dark
    } else {
        light
    };
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn canvas(t: &Theme) -> Color {
    original_color(t, 0xf8f8f8, 0x1d1e21)
}
pub fn paper(t: &Theme) -> Color {
    original_color(t, 0xffffff, 0x292a2e)
}
pub fn ink(t: &Theme) -> Color {
    original_color(t, 0x202126, 0xf2f3f6)
}
pub fn muted(t: &Theme) -> Color {
    if t.high_contrast {
        ink(t)
    } else {
        original_color(t, 0x5c6070, 0xb7bbc6)
    }
}
pub fn link(t: &Theme) -> Color {
    original_color(t, 0x075fc7, 0x82beff)
}
pub fn danger(t: &Theme) -> Color {
    original_color(t, 0xb22530, 0xff9396)
}
pub fn separator(t: &Theme) -> Color {
    if t.high_contrast {
        original_color(t, 0x676b72, 0xa8abb3)
    } else {
        original_color(t, 0xdfe1e7, 0x44454b)
    }
}
fn accent(t: &Theme) -> Color {
    original_color(t, 0x075fc7, 0x1065cb)
}

pub fn caption(t: &Theme) -> text::Style {
    text::Style {
        color: Some(muted(t)),
    }
}
pub fn warning(t: &Theme) -> text::Style {
    text::Style {
        color: Some(danger(t)),
    }
}

pub fn card(t: &Theme) -> container::Style {
    container::Style {
        background: Some(paper(t).into()),
        border: Border::default().rounded(CARD).width(1).color(separator(t)),
        text_color: Some(ink(t)),
        ..Default::default()
    }
}

fn divider(t: &Theme) -> rule::Style {
    rule::Style {
        color: separator(t),
        ..rule::default(t)
    }
}

fn input(t: &Theme, status: text_input::Status) -> text_input::Style {
    let mut style = text_input::default(t, status);
    style.background = paper(t).into();
    style.placeholder = muted(t);
    style.value = ink(t);
    let (width, color) = match status {
        text_input::Status::Focused { .. } => (2., link(t)),
        text_input::Status::Hovered => (1., muted(t)),
        _ if t.high_contrast => (1., separator(t)),
        _ => (1., original_color(t, 0xc5c8d0, 0x606269)),
    };
    style.border = Border::default().rounded(CONTROL).width(width).color(color);
    style
}

pub fn selected(t: &Theme, status: button::Status) -> button::Style {
    let mut style = quiet(t, status);
    // Keep labels readable on the tinted sidebar and translucent annotation bar.
    style.text_color = original_color(t, 0x0756b6, 0x82beff);
    if t.high_contrast {
        style.border = style.border.width(1.5).color(link(t));
    }
    let opacity = match status {
        button::Status::Hovered => 0.11,
        button::Status::Pressed => 0.13,
        _ => 0.085,
    };
    style.with_background(link(t).scale_alpha(opacity))
}

pub fn destructive(t: &Theme, status: button::Status) -> button::Style {
    let mut style = quiet(t, status);
    if status != button::Status::Disabled {
        style.text_color = danger(t);
    }
    style
}

pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Active => accent(theme),
        button::Status::Hovered => original_color(theme, 0x064fa9, 0x126edb),
        button::Status::Pressed => original_color(theme, 0x06438a, 0x0955af),
        button::Status::Disabled => original_color(theme, 0xe8ebf1, 0x3c3e44),
    };
    button::Style {
        background: Some(background.into()),
        text_color: if status == button::Status::Disabled {
            muted(theme)
        } else {
            Color::WHITE
        },
        border: Border::default().rounded(CONTROL),
        ..Default::default()
    }
}

pub fn quiet(theme: &Theme, status: button::Status) -> button::Style {
    let tint = original_color(theme, 0x122c51, 0xffffff);
    button::Style {
        background: match status {
            button::Status::Hovered => Some(tint.scale_alpha(0.08).into()),
            button::Status::Pressed => Some(tint.scale_alpha(0.15).into()),
            _ => None,
        },
        border: Border::default().rounded(CONTROL),
        text_color: if status == button::Status::Disabled {
            muted(theme).scale_alpha(0.65)
        } else {
            ink(theme)
        },
        ..Default::default()
    }
}

pub fn secondary(theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Active => original_color(theme, 0xe9ebef, 0x46474b),
        button::Status::Hovered => original_color(theme, 0xdfe3e9, 0x505156),
        button::Status::Pressed => original_color(theme, 0xd2d8df, 0x393a3e),
        button::Status::Disabled => original_color(theme, 0xf2f3f5, 0x38393b),
    };
    quiet(theme, status).with_background(background)
}

pub fn menu_shadow() -> Shadow {
    Shadow {
        color: Color::BLACK.scale_alpha(0.13),
        offset: Vector::new(0., 3.),
        blur_radius: 10.,
    }
}

fn toggle(theme: &Theme, status: toggler::Status) -> toggler::Style {
    use toggler::Status::{Active, Disabled, Hovered};
    let background = match status {
        Active { is_toggled: true } => original_color(theme, 0x1876f2, 0x1685fc),
        Hovered { is_toggled: true } => accent(theme),
        Active { is_toggled: false } => original_color(theme, 0xe0e0e2, 0x58585c),
        Hovered { is_toggled: false } => original_color(theme, 0xd1d1d4, 0x67676d),
        Disabled { .. } => return toggler::default(theme, status),
    };
    toggler::Style {
        background: background.into(),
        foreground: Color::WHITE.into(),
        padding_ratio: 0.07,
        ..toggler::default(theme, status)
    }
}

fn popup(theme: &Theme) -> menu::Style {
    let base = menu::default(theme);
    menu::Style {
        background: original_color(theme, 0xffffff, 0x353538).into(),
        border: base.border.rounded(9),
        selected_text_color: Color::WHITE,
        selected_background: accent(theme).into(),
        shadow: menu_shadow(),
        ..base
    }
}

fn scrollbar_free(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Color::TRANSPARENT.into(),
            border: Border::default(),
        },
    };
    scrollable::Style {
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        ..scrollable::default(theme, status)
    }
}

// Keep iced's per-widget .style(...) API, with the same defaults across windows.
macro_rules! catalog {
    ($widget:ident, $style:path $(, $status:ident)? $(; $radius:expr)?) => {
        impl $widget::Catalog for Theme {
            type Class<'a> = $widget::StyleFn<'a, Self>;
            fn default<'a>() -> $widget::StyleFn<'a, Self> {
                Box::new(|theme $(, $status)?| {
                    let style = $style(theme $(, $status)?);
                    $(let style = $widget::Style { border: style.border.rounded($radius), ..style };)?
                    style
                })
            }
            fn style(&self, class: &$widget::StyleFn<'_, Self> $(, $status: $widget::Status)?) -> $widget::Style {
                class(self $(, $status)?)
            }
        }
    };
}

catalog!(text, text::default);
catalog!(rule, divider);
catalog!(progress_bar, progress_bar::primary; 3);
catalog!(container, container::transparent);
catalog!(pane_grid, pane_grid::default);
catalog!(menu, popup);
catalog!(button, primary, status);
catalog!(scrollable, scrollbar_free, status);
catalog!(toggler, toggle, status);
catalog!(checkbox, checkbox::primary, status; 5);
catalog!(text_input, input, status);
catalog!(text_editor, text_editor::default, status; CONTROL);
catalog!(pick_list, pick_list::default, status; CONTROL);

#[cfg(test)]
mod tests {
    use super::*;
    use scrollable::Status;

    fn variants() -> impl Iterator<Item = Theme> {
        [iced::Theme::Light, iced::Theme::Dark]
            .into_iter()
            .flat_map(|base| {
                [false, true].map(|high_contrast| Theme {
                    base: base.clone(),
                    high_contrast,
                })
            })
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let luminance = |c: Color| {
            let [r, g, b, _] = c.into_linear();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let ratio = luminance(a) / luminance(b);
        ratio.max(ratio.recip())
    }

    #[test]
    fn readable_labels_and_prominent_actions() {
        for t in variants() {
            for background in [canvas(&t), paper(&t)] {
                for label in [ink(&t), muted(&t), link(&t), danger(&t)] {
                    assert!(contrast(label, background) >= 4.5);
                }
            }
            for status in [
                button::Status::Active,
                button::Status::Hovered,
                button::Status::Pressed,
                button::Status::Disabled,
            ] {
                let style = primary(&t, status);
                let Some(iced::Background::Color(bg)) = style.background else {
                    panic!("Expected solid action color")
                };
                assert!(contrast(style.text_color, bg) >= 4.5);
            }
        }
    }

    #[test]
    fn focused_fields_and_increased_contrast_have_distinct_outlines() {
        for t in variants() {
            let normal = input(&t, text_input::Status::Active);
            let focused = input(&t, text_input::Status::Focused { is_hovered: false });
            assert!(focused.border.width > normal.border.width);
            assert!(contrast(focused.border.color, paper(&t)) >= 3.);
            if t.high_contrast {
                assert!(contrast(separator(&t), paper(&t)) >= 3.);
            }
        }
    }

    #[test]
    fn pages_and_picker_menus_never_paint_scrollbars() {
        for theme in variants() {
            for class in [
                <Theme as scrollable::Catalog>::default(),
                <Theme as menu::Catalog>::default_scrollable(),
            ] {
                for status in [
                    Status::Active {
                        is_horizontal_scrollbar_disabled: false,
                        is_vertical_scrollbar_disabled: false,
                    },
                    Status::Hovered {
                        is_horizontal_scrollbar_hovered: true,
                        is_vertical_scrollbar_hovered: true,
                        is_horizontal_scrollbar_disabled: false,
                        is_vertical_scrollbar_disabled: false,
                    },
                    Status::Dragged {
                        is_horizontal_scrollbar_dragged: true,
                        is_vertical_scrollbar_dragged: true,
                        is_horizontal_scrollbar_disabled: false,
                        is_vertical_scrollbar_disabled: false,
                    },
                ] {
                    let style = scrollable::Catalog::style(&theme, &class, status);
                    assert!(style.gap.is_none());
                    for rail in [style.horizontal_rail, style.vertical_rail] {
                        assert!(rail.background.is_none());
                        assert_eq!(rail.border.width, 0.);
                        assert_eq!(rail.scroller.background, Color::TRANSPARENT.into());
                        assert_eq!(rail.scroller.border.width, 0.);
                    }
                }
            }
        }
    }

    #[test]
    fn controls_are_rounded_in_both_appearances() {
        use button::Status::*;
        for theme in variants() {
            for style in [primary, secondary, quiet] {
                for status in [Active, Hovered, Pressed, Disabled] {
                    assert_eq!(style(&theme, status).border.radius, CONTROL.into());
                }
            }
            assert!(popup(&theme).border.radius.top_left > 0.);
            let field = <Theme as text_input::Catalog>::default();
            assert_eq!(
                field(&theme, text_input::Status::Active).border.radius,
                CONTROL.into()
            );
            let picker = <Theme as pick_list::Catalog>::default();
            assert_eq!(
                picker(&theme, pick_list::Status::Hovered).border.radius,
                CONTROL.into()
            );
        }
    }
}
