//! Typography, spacing and color subset of dictionary CSS. Selectors are
//! matched by Servo's selector engine on the original HTML element tree.
use iced::{Color, Font, font};
use scraper::{ElementRef, Selector};

#[derive(Clone, Copy, Debug)]
pub(super) struct Style {
    pub font: Font,
    pub size: f32,
    pub foreground: Option<Color>,
    pub background: Option<Color>,
    pub underline: bool,
    pub strike: bool,
    pub preserve_space: bool,
    pub block: bool,
    pub hidden: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            size: 14.,
            font: Font::DEFAULT,
            foreground: None,
            background: None,
            underline: false,
            strike: false,
            preserve_space: false,
            block: false,
            hidden: false,
        }
    }
}

#[derive(Default)]
pub(super) struct Stylesheet(Vec<(Selector, String)>);

impl Stylesheet {
    pub fn load(root: ElementRef<'_>) -> Self {
        let mut rules = Vec::new();
        for style in root
            .descendent_elements()
            .filter(|e| e.value().name() == "style")
        {
            let original = style.text().collect::<String>();
            let mut css = String::with_capacity(original.len());
            let mut tail = original.as_str();
            while let Some((before, comment)) = tail.split_once("/*") {
                css.push_str(before);
                tail = comment.split_once("*/").map_or("", |(_, rest)| rest);
            }
            css.push_str(tail);
            for raw in css.split('}') {
                let Some((selector, properties)) = raw.split_once('{') else {
                    continue;
                };
                if selector.trim_start().starts_with('@')
                    || selector.len() > 512
                    || properties.len() > 8192
                {
                    continue;
                }
                for part in selector.split(',') {
                    let Ok(selector) = Selector::parse(part.trim()) else {
                        continue;
                    };
                    let order = (
                        part.matches('#').count(),
                        part.matches(['.', '[', ':']).count(),
                        part.split_ascii_whitespace().count(),
                    );
                    rules.push((order, selector, properties.to_owned()));
                    if rules.len() >= 1024 {
                        break;
                    }
                }
                if rules.len() >= 1024 {
                    break;
                }
            }
            if rules.len() >= 1024 {
                break;
            }
        }
        rules.sort_by_key(|(order, _, _)| *order);
        Self(
            rules
                .into_iter()
                .map(|(_, selector, properties)| (selector, properties))
                .collect(),
        )
    }

    pub fn compute(&self, inherited: Style, element: ElementRef<'_>) -> Style {
        let mut style = inherited;
        let name = element.value().name();
        style.block = matches!(
            name,
            "div"
                | "p"
                | "li"
                | "ol"
                | "ul"
                | "dt"
                | "dd"
                | "dl"
                | "tr"
                | "table"
                | "pre"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "section"
                | "article"
                | "blockquote"
                | "summary"
                | "details"
                | "header"
                | "footer"
        );
        match name {
            "b" | "strong" | "th" | "dt" | "summary" => style.font.weight = font::Weight::Bold,
            "i" | "em" | "dfn" | "cite" | "var" => style.font.style = font::Style::Italic,
            "code" | "pre" | "kbd" | "samp" => {
                style.font.family = font::Family::Monospace;
                style.preserve_space |= name == "pre";
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                style.font.weight = font::Weight::Bold;
                style.size = match name {
                    "h1" => 22.,
                    "h2" => 19.,
                    "h3" => 17.,
                    _ => 15.,
                };
            }
            "small" | "sub" | "sup" | "rt" => style.size = (style.size * 0.82).max(10.),
            "big" => style.size = (style.size * 1.2).min(32.),
            "u" | "ins" => style.underline = true,
            "s" | "del" | "strike" => style.strike = true,
            "mark" => style.background = Some(Color::from_rgb8(255, 237, 145)),
            "font" => {
                if let Some(c) = element.attr("color").and_then(color) {
                    style.foreground = Some(c);
                }
                if let Some(n) = element.attr("size").and_then(|s| s.parse::<usize>().ok()) {
                    style.size = [10., 10., 12., 14., 18., 22., 26., 32.][n.min(7)];
                }
            }
            _ => {}
        }
        for (selector, css) in &self.0 {
            if selector.matches(&element) {
                style.apply(css, inherited.size);
            }
        }
        if let Some(css) = element.attr("style") {
            style.apply(css, inherited.size);
        }
        style
    }
}

impl Style {
    fn apply(&mut self, rules: &str, parent_size: f32) {
        for property in rules.split(';') {
            let Some((key, value)) = property.split_once(':') else {
                continue;
            };
            let value = value.trim().trim_end_matches("!important").trim_end();
            match key.trim() {
                "font-weight" => {
                    self.font.weight = match value {
                        "bold" | "bolder" | "600" | "700" | "800" | "900" => font::Weight::Bold,
                        _ => font::Weight::Normal,
                    }
                }
                "font-style" => {
                    self.font.style = match value {
                        "italic" | "oblique" => font::Style::Italic,
                        _ => font::Style::Normal,
                    }
                }
                "font-family" if value.contains("monospace") => {
                    self.font.family = font::Family::Monospace
                }
                "font-family" if value.ends_with("serif") && !value.ends_with("sans-serif") => {
                    self.font.family = font::Family::Serif
                }
                "font-size" => {
                    for (suffix, scale) in [
                        ("px", 1.),
                        ("pt", 4. / 3.),
                        ("rem", 14.),
                        ("em", parent_size),
                        ("%", parent_size / 100.),
                    ] {
                        if let Some(v) = value
                            .strip_suffix(suffix)
                            .and_then(|s| s.parse::<f32>().ok())
                            .filter(|v| v.is_finite())
                        {
                            self.size = (v * scale).clamp(9., 36.);
                            break;
                        }
                    }
                }
                "color" => self.foreground = color(value).or(self.foreground),
                "background" | "background-color" => {
                    self.background = color(value).or(self.background)
                }
                "text-decoration" | "text-decoration-line" => {
                    self.underline = value.contains("underline");
                    self.strike = value.contains("line-through");
                }
                "white-space" => self.preserve_space = value.starts_with("pre"),
                "display" => {
                    self.hidden = value == "none";
                    self.block =
                        matches!(value, "block" | "flex" | "grid" | "list-item" | "table-row");
                }
                "visibility" => self.hidden = value == "hidden",
                _ => {}
            }
        }
    }
}

fn color(value: &str) -> Option<Color> {
    let c = csscolorparser::parse(value).ok()?;
    Some(Color::from_rgba(c.r, c.g, c.b, c.a))
}

/// Adapt low-contrast CSS to the same foreground/background polarity as
/// the surrounding card, keeping the dictionary's original accent hues.
pub(super) fn adapt(c: Color, dark: bool) -> Color {
    let l = c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722;
    let mix = |v: f32| {
        if dark && l < 0.60 {
            v + (1. - v) * (0.60 - l) / (1. - l)
        } else if !dark && l > 0.62 {
            v * 0.62 / l
        } else {
            v
        }
    };
    Color::from_rgba(mix(c.r), mix(c.g), mix(c.b), c.a)
}
