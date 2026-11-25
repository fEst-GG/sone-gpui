use std::ops::Range;
use std::rc::Rc;

use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

#[derive(Debug, Clone, PartialEq)]
pub struct BioLink {
    pub range: Range<usize>,
    pub artist_id: u64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BioParagraph {
    pub text: String,
    pub links: Vec<BioLink>,
}

fn strip_markup(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(['[', '<']) {
        out.push_str(&rest[..start]);
        let end = if rest[start..].starts_with('[') {
            ']'
        } else {
            '>'
        };
        match rest[start..].find(end) {
            Some(offset) => rest = &rest[start + offset + 1..],
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse_paragraph(paragraph: &str) -> BioParagraph {
    const LINK_OPEN: &str = "[wimpLink artistId=\"";
    let mut result = BioParagraph::default();
    let mut rest = paragraph;
    while let Some(start) = rest.find(LINK_OPEN) {
        result.text.push_str(&strip_markup(&rest[..start]));
        let after_open = &rest[start + LINK_OPEN.len()..];
        let parsed_link = after_open.split_once("\"]").and_then(|(id, tail)| {
            let artist_id = id.parse::<u64>().ok()?;
            let (name, remainder) = tail.split_once("[/wimpLink]")?;
            Some((artist_id, name, remainder))
        });
        let Some((artist_id, name, remainder)) = parsed_link else {
            rest = after_open;
            continue;
        };
        let begin = result.text.len();
        result.text.push_str(name);
        result.links.push(BioLink {
            range: begin..result.text.len(),
            artist_id,
            name: name.to_string(),
        });
        rest = remainder;
    }
    result.text.push_str(&strip_markup(rest));
    result
}

pub fn parse_bio(raw: &str) -> Vec<BioParagraph> {
    let normalized_text = raw
        .replace("<br />", "\n")
        .replace("<br/>", "\n")
        .replace("<br>", "\n");
    normalized_text
        .split('\n')
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        .map(parse_paragraph)
        .filter(|paragraph| !paragraph.text.trim().is_empty())
        .collect()
}

pub fn strip_bio(raw: &str) -> String {
    strip_markup(&raw.replace("[/wimpLink]", ""))
        .trim()
        .to_string()
}

pub fn render_bio(
    paragraphs: &[BioParagraph],
    id_prefix: &'static str,
    theme: &DerivedTheme,
    on_artist: impl Fn(u64, String, &mut Window, &mut App) + 'static,
) -> Div {
    let on_artist = Rc::new(on_artist);
    div()
        .flex()
        .flex_col()
        .gap_4()
        .children(paragraphs.iter().enumerate().map(|(index, paragraph)| {
            let highlights: Vec<(Range<usize>, HighlightStyle)> = paragraph
                .links
                .iter()
                .map(|link| {
                    (
                        link.range.clone(),
                        HighlightStyle {
                            underline: Some(UnderlineStyle {
                                thickness: px(1.),
                                color: Some(theme.text_secondary.into()),
                                wavy: false,
                            }),
                            ..Default::default()
                        },
                    )
                })
                .collect();
            let ranges: Vec<Range<usize>> = paragraph
                .links
                .iter()
                .map(|link| link.range.clone())
                .collect();
            let links = paragraph.links.clone();
            let on_artist = on_artist.clone();
            let text = InteractiveText::new(
                ElementId::NamedInteger(id_prefix.into(), index as u64),
                StyledText::new(paragraph.text.clone()).with_highlights(highlights),
            )
            .on_click(ranges, move |link_index, window, cx| {
                if let Some(link) = links.get(link_index) {
                    on_artist(link.artist_id, link.name.clone(), window, cx);
                }
            });
            div()
                .text_size(px(14.))
                .line_height(px(23.8))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_secondary)
                .child(text)
        }))
}

#[cfg(test)]
mod tests {
    use super::{parse_bio, strip_bio, BioLink};

    #[test]
    fn artist_links_become_clickable_ranges_inside_plain_text() {
        let raw = "Founded by [wimpLink artistId=\"42\"]Thomas[/wimpLink] and Guy.<br/>Second [b]bold[/b] line.";
        let paragraphs = parse_bio(raw);
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(paragraphs[0].text, "Founded by Thomas and Guy.");
        assert_eq!(
            paragraphs[0].links,
            vec![BioLink {
                range: 11..17,
                artist_id: 42,
                name: "Thomas".into()
            }]
        );
        assert_eq!(paragraphs[1].text, "Second bold line.");
    }

    #[test]
    fn the_preview_text_drops_every_tag() {
        assert_eq!(
            strip_bio(" A [wimpLink artistId=\"1\"]B[/wimpLink] <i>c</i> "),
            "A B c"
        );
    }
}
