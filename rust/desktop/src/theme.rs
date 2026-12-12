//! App-wide defaults, including controls created internally by iced (picker menus).
use iced::theme::{Base, Mode, Palette, Style};
use iced::widget::{
    button, checkbox, container, overlay::menu, pane_grid, pick_list, rule, scrollable, text,
    text_editor, text_input, toggler,
};
use iced::{Border, Color, Shadow, Vector};

pub const CARD: f32 = 13.;
pub const CONTROL: f32 = 8.;

#[derive(Clone, Debug)]
pub struct Theme(pub iced::Theme);

impl std::ops::Deref for Theme {
    type Target = iced::Theme;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Base for Theme {
    fn default(preference: Mode) -> Self {
        Self(Base::default(preference))
    }
    fn mode(&self) -> Mode {
        self.0.mode()
    }
    fn base(&self) -> Style {
        self.0.base()
    }
    fn palette(&self) -> Option<Palette> {
        Some(self.0.palette())
    }
    fn name(&self) -> &str {
        self.0.name()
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

fn accent(theme: &Theme) -> Color {
    original_color(theme, 0x126be1, 0x1976eb)
}

pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Active => accent(theme),
        button::Status::Hovered => original_color(theme, 0x095fcf, 0x2883fc),
        button::Status::Pressed => original_color(theme, 0x064fb5, 0x1061ce),
        button::Status::Disabled => accent(theme).scale_alpha(0.42),
    };
    button::Style {
        background: Some(background.into()),
        text_color: Color::WHITE,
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
        ..button::text(theme, status)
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
catalog!(rule, rule::default);
catalog!(container, container::transparent);
catalog!(pane_grid, pane_grid::default);
catalog!(menu, popup);
catalog!(button, primary, status);
catalog!(scrollable, scrollbar_free, status);
catalog!(toggler, toggle, status);
catalog!(checkbox, checkbox::primary, status; 5);
catalog!(text_input, text_input::default, status; CONTROL);
catalog!(text_editor, text_editor::default, status; CONTROL);
catalog!(pick_list, pick_list::default, status; CONTROL);

#[cfg(test)]
mod tests {
    use super::*;
    use scrollable::Status;

    #[test]
    fn pages_and_picker_menus_never_paint_scrollbars() {
        for theme in [Theme(iced::Theme::Light), Theme(iced::Theme::Dark)] {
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
        for theme in [Theme(iced::Theme::Light), Theme(iced::Theme::Dark)] {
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
