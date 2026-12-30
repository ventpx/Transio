use super::*;
use iced::{
    Font, font,
    widget::{rich_text, span},
};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

// Render text only. Links, inline HTML, and images never initiate network requests.
pub(super) fn render(value: &str, size: u8) -> Ui<'static> {
    let mut spans = Vec::new();
    let (mut bold, mut italic, mut heading, mut code) = (false, false, false, false);
    let mut first = true;
    for event in Parser::new(value) {
        let mut mono = code;
        let body = match event {
            Event::Start(Tag::Strong) => {
                bold = true;
                continue;
            }
            Event::End(TagEnd::Strong) => {
                bold = false;
                continue;
            }
            Event::Start(Tag::Emphasis) => {
                italic = true;
                continue;
            }
            Event::End(TagEnd::Emphasis) => {
                italic = false;
                continue;
            }
            Event::Start(Tag::Heading { .. }) => {
                heading = true;
                continue;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                code = true;
                continue;
            }
            Event::End(TagEnd::CodeBlock) => {
                code = false;
                continue;
            }
            Event::End(TagEnd::Heading(_)) => {
                heading = false;
                "\n".to_string()
            }
            Event::Start(Tag::Item) => "•  ".to_owned(),
            Event::Start(Tag::BlockQuote(_)) => "▏ ".to_owned(),
            Event::Text(v) | Event::Html(v) | Event::InlineHtml(v) => v.into_string(),
            Event::Code(v) => {
                mono = true;
                v.into_string()
            }
            Event::End(TagEnd::Paragraph | TagEnd::Item) | Event::SoftBreak | Event::HardBreak => {
                "\n".to_owned()
            }
            Event::Rule => "────────\n".to_owned(),
            _ => continue,
        };
        if first && body.trim().is_empty() {
            continue;
        }
        first = false;
        spans.push(
            span::<(), Font>(body)
                .size(f32::from(size) + if heading { 2. } else { 0. })
                .font(Font {
                    weight: if bold || heading {
                        font::Weight::Bold
                    } else {
                        font::Weight::Normal
                    },
                    style: if italic {
                        font::Style::Italic
                    } else {
                        font::Style::Normal
                    },
                    ..if mono { Font::MONOSPACE } else { Font::DEFAULT }
                }),
        );
    }
    rich_text(spans)
        .line_height(1.45)
        .wrapping(text::Wrapping::WordOrGlyph)
        .into()
}
