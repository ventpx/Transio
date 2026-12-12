use super::{
    Audio,
    appearance::{self, Style, Stylesheet},
};
use crate::Message;
use base64::{Engine, engine::general_purpose::STANDARD};
use iced::{
    Color, Element, Fill,
    widget::{Id, column, container, image, mouse_area, rich_text, rule, span, text},
};
use percent_encoding::percent_decode_str;
use scraper::{ElementRef, Html, Node};
use std::{collections::HashMap, sync::Arc};
use transio_mdict::Dictionary;

#[derive(Debug, Clone)]
pub struct Definition {
    pub text: String,
    pub media: Media,
}

#[derive(Clone, Debug, Default)]
pub struct Media {
    title: Option<String>,
    blocks: Arc<[Block]>,
}

#[derive(Clone, Debug)]
enum Link {
    Entry(String),
    Sound(Audio),
    Anchor(Id),
}

impl Link {
    fn message(self) -> Message {
        match self {
            Link::Entry(term) => Message::EntryLink(term),
            Link::Sound(audio) => Message::DictionaryAudio(audio),
            Link::Anchor(id) => Message::DictionaryAnchor(id),
        }
    }
}

#[derive(Debug)]
struct Run {
    text: String,
    style: Style,
    link: Option<Link>,
}

impl Run {
    fn span(&self, dark: bool) -> text::Span<'_, Link> {
        let s = self.style;
        let foreground = if self.link.is_some() {
            Some(if dark {
                Color::from_rgb8(104, 179, 255)
            } else {
                Color::from_rgb8(0, 105, 217)
            })
        } else {
            s.foreground.map(|c| appearance::adapt(c, dark))
        };
        span(self.text.as_str())
            .size(s.size)
            .font(s.font)
            .color_maybe(foreground)
            .background_maybe(s.background.map(|c| appearance::adapt(c, !dark)))
            .underline(s.underline)
            .strikethrough(s.strike)
            .link_maybe(self.link.clone())
    }
}

#[derive(Debug)]
enum Block {
    Line(Vec<Run>),
    Picture(image::Handle, Option<Link>),
    Marker(Id),
    Rule,
}

impl Media {
    /// The original card includes a centered per-dictionary title, followed
    /// by the dictionary's own typography and local, interactive resources.
    pub fn view(&self, dark: bool) -> Option<Element<'_, Message, crate::theme::Theme>> {
        if self.blocks.is_empty() {
            return None;
        }
        let mut result = column![].width(Fill);
        if let Some(title) = self.title.as_deref() {
            result = result
                .push(
                    container(text(title).size(18))
                        .padding([6, 8])
                        .center_x(Fill),
                )
                .push(rule::horizontal(1));
        }
        for block in self.blocks.iter() {
            let element: Element<Message, crate::theme::Theme> = match block {
                Block::Line(runs) => container(
                    rich_text(runs.iter().map(|r| r.span(dark)).collect::<Vec<_>>())
                        .width(Fill)
                        .size(14)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .on_link_click(Link::message),
                )
                .padding([2, 1])
                .into(),
                Block::Picture(handle, link) => {
                    let image = image(handle.clone()).content_fit(iced::ContentFit::ScaleDown);
                    if let Some(link) = link {
                        mouse_area(image)
                            .on_press(link.clone().message())
                            .interaction(iced::mouse::Interaction::Pointer)
                            .into()
                    } else {
                        image.into()
                    }
                }
                // A fixed zero height is removed from iced's Column. A
                // shrinking empty marker has no visual height but stays addressable.
                Block::Marker(id) => container(iced::widget::space())
                    .height(iced::Shrink)
                    .width(1)
                    .id(id.clone())
                    .into(),
                Block::Rule => rule::horizontal(1).into(),
            };
            result = result.push(element);
        }
        Some(result.into())
    }
}

impl Definition {
    pub(super) fn parse(dictionary: &Dictionary, html: String) -> Result<Self, String> {
        if !dictionary.is_html() {
            return Ok(Self {
                text: html,
                media: Media::default(),
            });
        }
        let document = Html::parse_document(&html);
        let root = document.root_element();
        let mut entry = Builder {
            dictionary,
            css: Stylesheet::load(root),
            blocks: vec![],
            line: vec![],
            anchors: HashMap::new(),
            plain: String::new(),
            pending_space: false,
            pixels: 8_000_000,
            pictures: 16,
            media_bytes: 1536 * 1024,
            clips: 96,
        };
        entry.walk(root, Style::default(), None, 0)?;
        entry.finish_line();
        Ok(Self {
            text: entry.plain.trim_end().to_owned(),
            media: Media {
                title: dictionary
                    .title()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                blocks: entry.blocks.into(),
            },
        })
    }
}

struct Builder<'a> {
    dictionary: &'a Dictionary,
    css: Stylesheet,
    anchors: HashMap<String, Id>,
    blocks: Vec<Block>,
    line: Vec<Run>,
    plain: String,
    pending_space: bool,
    pixels: u64,
    pictures: usize,
    media_bytes: usize,
    clips: usize,
}

impl Builder<'_> {
    fn finish_line(&mut self) {
        if !self.line.is_empty() {
            self.blocks
                .push(Block::Line(std::mem::take(&mut self.line)));
            self.plain.push('\n');
        }
        self.pending_space = false;
    }

    fn append(&mut self, text: &str, style: Style, link: Option<Link>) {
        let mut content = String::new();
        if style.preserve_space {
            content.push_str(text);
        } else {
            for c in text.chars() {
                if c.is_ascii_whitespace() {
                    self.pending_space = true;
                } else {
                    if self.pending_space && (!content.is_empty() || !self.line.is_empty()) {
                        content.push(' ');
                    }
                    self.pending_space = false;
                    content.push(c);
                }
            }
        }
        if !content.is_empty() {
            self.plain.push_str(&content);
            self.line.push(Run {
                text: content,
                style,
                link,
            });
        }
    }

    fn anchor(&mut self, name: &str) -> Id {
        self.anchors
            .entry(name.to_owned())
            .or_insert_with(Id::unique)
            .clone()
    }

    fn walk(
        &mut self,
        element: ElementRef<'_>,
        inherited: Style,
        mut link: Option<Link>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 128 {
            return Err("Excessive nesting in dictionary entry.".into());
        }
        let name = element.value().name();
        if matches!(
            name,
            "head"
                | "style"
                | "script"
                | "template"
                | "iframe"
                | "noscript"
                | "object"
                | "embed"
                | "svg"
                | "video"
                | "canvas"
                | "meta"
                | "link"
        ) || element.attr("hidden").is_some()
        {
            return Ok(());
        }
        let style = self.css.compute(inherited, element);
        if style.hidden {
            return Ok(());
        }
        if style.block || name == "br" || name == "hr" {
            self.finish_line();
        }
        if let Some(anchor) = element
            .attr("id")
            .or_else(|| element.attr("name"))
            .filter(|s| !s.is_empty())
        {
            let id = self.anchor(anchor);
            self.blocks.push(Block::Marker(id));
        }
        if name == "hr" {
            self.blocks.push(Block::Rule);
        }
        if name == "li" {
            let bullet = if element
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|p| p.value().name() == "ol")
            {
                let n = element
                    .prev_siblings()
                    .filter_map(ElementRef::wrap)
                    .filter(|e| e.value().name() == "li")
                    .count();
                format!("{}. ", n + 1)
            } else {
                "• ".to_owned()
            };
            self.append(&bullet, style, None);
        }
        if matches!(name, "td" | "th") && !self.line.is_empty() {
            self.append("\u{2003}", style, None);
        }
        let href = match name {
            "a" => element
                .attr("href")
                .filter(|s| !matches!(*s, "" | "#"))
                .or_else(|| element.attr("onclick")),
            "audio" => element.attr("src").or_else(|| {
                element
                    .child_elements()
                    .find_map(|source| source.attr("src"))
            }),
            "input" | "button" | "span" => element.attr("onclick"),
            _ => None,
        };
        if let Some(href) = href {
            link = self.link(href, name == "audio");
            if let Some(Link::Sound(_)) = &link {
                self.line.push(Run {
                    text: " ▶ ".into(),
                    style,
                    link: link.clone(),
                });
                if name == "audio" {
                    return Ok(());
                }
            }
        }
        if name == "img" && !matches!(link, Some(Link::Sound(_))) {
            let picture = element
                .attr("src")
                .and_then(|src| self.illustration(src))
                .or_else(|| {
                    let set = element.attr("srcset")?;
                    set.split(',')
                        .filter_map(|item| item.split_ascii_whitespace().next())
                        .find_map(|src| self.illustration(&src.replace("%2C", ",")))
                });
            if let Some(handle) = picture {
                self.finish_line();
                self.blocks.push(Block::Picture(handle, link));
            } else if let Some(alt) = element.attr("alt") {
                self.append(alt, style, link);
            }
            return Ok(());
        }
        for child in element.children() {
            if let Some(el) = ElementRef::wrap(child) {
                self.walk(el, style, link.clone(), depth + 1)?;
            } else if let Node::Text(s) = child.value() {
                self.append(s, style, link.clone());
            }
        }
        if style.block {
            self.finish_line();
        }
        Ok(())
    }

    fn link(&mut self, href: &str, audio_tag: bool) -> Option<Link> {
        let href = href.trim();
        // An onclick attribute can contain the same audio constructor as
        // a javascript: href. Read only its literal data, never execute it.
        let (scheme, key) = if href.starts_with("new Audio(") {
            ("javascript", href)
        } else {
            href.split_once(':').unwrap_or(("", href))
        };
        let scheme = scheme.to_ascii_lowercase();
        if matches!(scheme.as_str(), "mdict-entry" | "entry" | "") && !audio_tag {
            let key = key.strip_prefix("//").unwrap_or(key);
            let (word, fragment) = key.split_once('#').unwrap_or((key, ""));
            if (word.is_empty() || scheme.is_empty()) && !fragment.is_empty() {
                return Some(Link::Anchor(
                    self.anchor(&percent_decode_str(fragment).decode_utf8_lossy()),
                ));
            }
            if !scheme.is_empty() && !word.is_empty() {
                // As in EZWordResultView, only a bare fragment scrolls.
                // Other entry links query the complete resource specifier.
                let term = percent_decode_str(key).decode_utf8_lossy();
                return (!term.trim().is_empty()).then(|| Link::Entry(term.trim().to_owned()));
            }
        }
        if self.clips == 0 {
            return None;
        }
        // Parse the literal from the old new Audio('...') form. Never evaluate JS.
        let source = match scheme.as_str() {
            "mdict-sound" | "sound" => key.strip_prefix("//")?,
            "javascript" => {
                let (lit, _) = key.trim().strip_prefix("new Audio(")?.split_once(')')?;
                lit.trim().trim_matches(['"', '\''])
            }
            "data" => href,
            "" if audio_tag => href,
            _ => return None,
        };
        let bytes = self.asset(source, "audio/")?;
        self.clips -= 1;
        Some(Link::Sound(Audio(bytes.into())))
    }

    fn asset(&mut self, src: &str, kind: &str) -> Option<Vec<u8>> {
        if self.media_bytes == 0 || src.is_empty() {
            return None;
        }
        let data = if let Some(uri) = src.strip_prefix("data:") {
            let (header, content) = uri.split_once(',')?;
            if !header.starts_with(kind)
                || !header.ends_with(";base64")
                || content.len() > self.media_bytes.div_ceil(3) * 4
            {
                return None;
            }
            STANDARD.decode(content).ok()?
        } else {
            if src.contains(':') || src.starts_with("//") {
                return None;
            }
            self.dictionary.resource(src).ok()??
        };
        self.media_bytes = self.media_bytes.checked_sub(data.len())?;
        Some(data)
    }

    fn illustration(&mut self, src: &str) -> Option<image::Handle> {
        if self.pictures == 0 || self.pixels == 0 {
            return None;
        }
        let bytes = self.asset(src, "image/")?;
        let mut reader = ::image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = ::image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().ok()?;
        let (width, height) = (image.width(), image.height());
        self.pixels = self
            .pixels
            .checked_sub(u64::from(width) * u64::from(height))?;
        self.pictures -= 1;
        Some(image::Handle::from_rgba(
            width,
            height,
            image.to_rgba8().into_raw(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(html: &str) -> Definition {
        let dict = Dictionary::open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../mdict/tests/fixtures/sample.mdx"),
        )
        .unwrap();
        Definition::parse(&dict, html.into()).unwrap()
    }

    #[test]
    fn embeds_local_mdd_images_and_keeps_internal_links() {
        let html = r#"<p>book</p><img src="img/pixel%20icon.gif"><img src="https://example.invalid/photo.jpg"><a href="entry://word">other</a>"#;
        let entry = parse(html);
        assert_eq!(
            entry
                .media
                .blocks
                .iter()
                .filter(|block| matches!(block, Block::Picture(..)))
                .count(),
            1
        );
        assert!(
            matches!(entry.media.blocks.last(), Some(Block::Line(runs)) if matches!(&runs[0].link, Some(Link::Entry(term)) if term == "word"))
        );
        assert_eq!(entry.text, "book\nother");
    }

    #[test]
    fn matches_css_preserves_anchor_and_audio_but_ignores_active_content() {
        let entry = parse(
            r##"<style>p .pron{color:#123456;font-weight:bold}.skip{display:none}</style>
        <p><span class="pron">word</span> <a href="mdict-entry://#abc">English</a>
        <a href="sound://media/word.wav">UK</a></p><p id="abc">Test &amp; <i>example</i></p>
        <script>alert('never')</script><span class="skip">never</span><audio src="file:///secret.wav"></audio>"##,
        );
        assert_eq!(entry.text, "word English UK\nTest & example");
        let Block::Line(runs) = &entry.media.blocks[0] else {
            panic!()
        };
        assert_eq!(
            runs[0].style.foreground,
            Some(Color::from_rgb8(0x12, 0x34, 0x56))
        );
        assert_eq!(runs[0].style.font.weight, iced::font::Weight::Bold);
        assert!(
            matches!((&runs[1].link, &entry.media.blocks[1]), (Some(Link::Anchor(id)), Block::Marker(target)) if id==target)
        );
        assert!(matches!(runs[2].link, Some(Link::Sound(_))));
    }
}
