//! Markdown links that name a note.
//!
//! Obsidian writes a link to a note in two ways. `[[Note]]` is found with a
//! pattern (`syntax::WIKILINK_RE`). `[text](Note.md)` is a Markdown link, and
//! where a Markdown link starts and ends is a question for a Markdown parser:
//! the text may hold brackets, an image or a line end, and the destination
//! may be wrapped in `<` `>`, carry escapes or be followed by a title. So the
//! links are read with the parser that tells where code is (`code.rs`), with
//! the same extensions: inside math or a table cell the parser and the site's
//! renderer then see the same links.
//!
//! Only the inline form `[text](destination)` is read. A reference link
//! (`[text][ref]` with `[ref]: Note.md` elsewhere) is left as written.

use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use unicode_normalization::UnicodeNormalization;

/// One inline link, `[text](destination "title")`, as it stands in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InlineLink {
    /// The whole link, from `[` to `)`.
    pub range: Range<usize>,
    /// The link text between `[` and `]`, as written.
    pub text: Range<usize>,
    /// The destination with its backslash escapes and entities read. Percent
    /// signs are as written.
    pub dest: String,
    /// The title, empty when the link has none.
    pub title: String,
}

/// A link that is open while its text is read.
struct Open {
    range: Range<usize>,
    dest: String,
    title: String,
    inline: bool,
    /// Where the last piece of the link text ends. The `]` that closes the
    /// text stands at or after it.
    text_end: usize,
}

/// The inline links of `text`, sorted by position. `text` is a note body or
/// a part of one with its code and its math taken out (`CodeMask::hide`).
/// Images are not links. A link inside the text of another link cannot be
/// (CommonMark), so the links do not overlap.
///
/// Math is not read here. What is math was decided when it was taken out,
/// and a `$` still in the text is a character: `[$5](a.md) and [$6](b.md)`
/// is two links, where the parser's own rule for math would see one formula
/// from the first `$` to the second.
pub(crate) fn inline_links(text: &str) -> Vec<InlineLink> {
    if !text.contains("](") {
        return Vec::new();
    }
    let mut options = crate::code::parser_options();
    options.remove(Options::ENABLE_MATH);
    // Same length as `text`: every range below is a range of `text`.
    let parsed = crate::code::fence_tabs_as_spaces(text);
    let mut open: Vec<Open> = Vec::new();
    let mut links = Vec::new();

    for (event, range) in Parser::new_ext(&parsed, options).into_offset_iter() {
        match event {
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            }) => {
                for outer in &mut open {
                    outer.text_end = outer.text_end.max(range.end);
                }
                open.push(Open {
                    text_end: range.start + 1,
                    range,
                    dest: dest_url.into_string(),
                    title: title.into_string(),
                    inline: link_type == LinkType::Inline,
                });
            }
            Event::End(TagEnd::Link) => {
                let Some(link) = open.pop() else { continue };
                for outer in &mut open {
                    outer.text_end = outer.text_end.max(link.range.end);
                }
                if let Some(link) = inline_link(text, link) {
                    links.push(link);
                }
            }
            _ => {
                for outer in &mut open {
                    outer.text_end = outer.text_end.max(range.end);
                }
            }
        }
    }

    links.sort_by_key(|link| link.range.start);
    links
}

/// The parts of one link that the parser reported, or `None` when the link
/// is not of the inline form or does not stand in `text` the way that form
/// is written.
fn inline_link(text: &str, link: Open) -> Option<InlineLink> {
    if !link.inline {
        return None;
    }
    let whole = text.get(link.range.clone())?;
    if !whole.starts_with('[') || !whole.ends_with(')') {
        return None;
    }
    // The text ends at the first `](` after its last piece. A `](` further on
    // is part of the destination or of the title.
    let from = link.text_end.min(link.range.end);
    let close = from + text.get(from..link.range.end)?.find("](")?;
    Some(InlineLink {
        text: link.range.start + 1..close,
        range: link.range,
        dest: link.dest,
        title: link.title,
    })
}

/// What a link destination names when it does not leave the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Local {
    /// `#fragment`: a place in the note the link is written in.
    Here(String),
    /// A path to a file of the vault, with the fragment after it if any.
    File {
        path: String,
        fragment: Option<String>,
    },
}

/// Read a destination as a place in the vault.
///
/// `None` for a destination that names something else: an address with a
/// scheme (`https:`, `mailto:`, `obsidian:`), a path from the root of the
/// site (`/about`), a query, an empty destination, and a destination whose
/// percent escapes do not give text.
///
/// The path and the fragment come back as the names they stand for: percent
/// escapes read (`Target%20Note.md` is `Target Note.md`) and composed (NFC),
/// as note names are.
pub(crate) fn local(dest: &str) -> Option<Local> {
    let dest = dest.trim();
    if dest.is_empty() || dest.starts_with('/') || dest.starts_with('?') || has_scheme(dest) {
        return None;
    }
    if let Some(fragment) = dest.strip_prefix('#') {
        return Some(Local::Here(percent_decoded(fragment)?));
    }
    let (path, fragment) = match dest.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment)),
        None => (dest, None),
    };
    let fragment = match fragment {
        Some(fragment) => Some(percent_decoded(fragment)?),
        None => None,
    };
    Some(Local::File {
        path: percent_decoded(path)?,
        fragment: fragment.filter(|fragment| !fragment.is_empty()),
    })
}

/// True when `dest` starts with a URI scheme: a letter, then letters, digits,
/// `+`, `.` or `-`, then `:`.
fn has_scheme(dest: &str) -> bool {
    let Some((scheme, _)) = dest.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// `text` with its percent escapes read as UTF-8, composed (NFC). `None`
/// when the bytes are not text. A `%` that starts no escape stays.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escape = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escape {
            Some(byte) => {
                decoded.push(byte);
                at += 3;
            }
            None => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    let decoded = String::from_utf8(decoded).ok()?;
    Some(decoded.nfc().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(text, destination, title)` of every inline link.
    fn links(text: &str) -> Vec<(&str, String, String)> {
        inline_links(text)
            .into_iter()
            .map(|link| (&text[link.text], link.dest, link.title))
            .collect()
    }

    fn one(text: &str) -> (&str, String) {
        let found = links(text);
        assert_eq!(found.len(), 1, "one link in {text:?}: {found:?}");
        let (shown, dest, _) = found.into_iter().next().unwrap();
        (shown, dest)
    }

    #[test]
    fn a_plain_link() {
        assert_eq!(
            one("앞 [표시 글](Target%20Note.md) 뒤"),
            ("표시 글", "Target%20Note.md".to_string())
        );
        let found = inline_links("앞 [표시 글](Target%20Note.md) 뒤");
        assert_eq!(
            &"앞 [표시 글](Target%20Note.md) 뒤"[found[0].range.clone()],
            "[표시 글](Target%20Note.md)"
        );
    }

    #[test]
    fn a_destination_in_angle_brackets_keeps_its_spaces() {
        assert_eq!(
            one("[표시 글](<Target Note.md>)"),
            ("표시 글", "Target Note.md".to_string())
        );
    }

    #[test]
    fn a_title_is_not_part_of_the_destination() {
        assert_eq!(
            links(r#"[글](Note.md "제목 (괄호)")"#),
            [("글", "Note.md".to_string(), "제목 (괄호)".to_string())]
        );
    }

    #[test]
    fn the_text_may_hold_brackets_an_image_and_a_line_end() {
        assert_eq!(one("[a [b] c](Note.md)").0, "a [b] c");
        assert_eq!(one(r"[a \] c](Note.md)").0, r"a \] c");
        assert_eq!(one("[![그림](a.png)](Note.md)").0, "![그림](a.png)");
        assert_eq!(one("[첫 줄\n둘째 줄](Note.md)").0, "첫 줄\n둘째 줄");
        assert_eq!(one("[**굵게**](Note.md)").0, "**굵게**");
        assert_eq!(one("[](Note.md)").0, "");
    }

    #[test]
    fn a_closing_bracket_and_parenthesis_inside_the_destination() {
        assert_eq!(
            one("[글](<a](b>)"),
            ("글", "a](b".to_string()),
            "the text ends at the first `](`"
        );
        assert_eq!(one("[글](a(b)c.md)").1, "a(b)c.md");
    }

    #[test]
    fn several_links_on_one_line() {
        let found = links("[하나](A.md)와 [둘](B.md#제목)");
        assert_eq!(
            found,
            [
                ("하나", "A.md".to_string(), String::new()),
                ("둘", "B.md#제목".to_string(), String::new()),
            ]
        );
    }

    #[test]
    fn an_image_is_not_a_link() {
        assert!(links("![그림](a.png)").is_empty());
    }

    #[test]
    fn other_kinds_of_link_are_not_read() {
        assert!(links("[글][ref]\n\n[ref]: Note.md").is_empty());
        assert!(links("[ref]\n\n[ref]: Note.md").is_empty());
        assert!(links("<https://example.com/a](b>").is_empty());
        assert!(links("[[Note]] 와 [[Note|이름]]").is_empty());
    }

    #[test]
    fn nothing_is_a_link_inside_code_or_raw_html() {
        assert!(links("`[글](Note.md)`").is_empty());
        assert!(links("```\n[글](Note.md)\n```").is_empty());
        assert!(links("    [글](Note.md)").is_empty());
        assert!(links("<div>\n[글](Note.md)\n</div>").is_empty());
        assert!(links(r"\[글](Note.md)").is_empty());
    }

    #[test]
    fn math_is_taken_out_before_links_are_read() {
        // A `$` still in the text is a character.
        assert_eq!(links("[$5](a.md) and [$6](b.md)").len(), 2);
        assert_eq!(links("$[글](Note.md)$").len(), 1);
        // The mask takes a formula out, and with it what the formula holds.
        let mut mask = crate::code::CodeMask::default();
        assert!(links(&mask.hide("$[글](Note.md)$")).is_empty());
        assert_eq!(links(&mask.hide("[$5](a.md) and [$6](b.md)")).len(), 2);
    }

    #[test]
    fn a_link_in_a_quote_a_list_a_table_or_a_heading() {
        assert_eq!(one("> [글](Note.md)").1, "Note.md");
        assert_eq!(one("- [글](Note.md)").1, "Note.md");
        assert_eq!(one("| 열 |\n| --- |\n| [글](Note.md) |").1, "Note.md");
        assert_eq!(one("## [글](Note.md)").1, "Note.md");
    }

    #[test]
    fn local_destinations() {
        let file = |path: &str, fragment: Option<&str>| {
            Some(Local::File {
                path: path.to_string(),
                fragment: fragment.map(str::to_string),
            })
        };
        assert_eq!(local("Target%20Note.md"), file("Target Note.md", None));
        assert_eq!(local("Target Note.md"), file("Target Note.md", None));
        assert_eq!(
            local("Target%20Note.md#Section%20One"),
            file("Target Note.md", Some("Section One"))
        );
        assert_eq!(
            local("Note.md#^block-id"),
            file("Note.md", Some("^block-id"))
        );
        assert_eq!(local("Note.md#"), file("Note.md", None));
        assert_eq!(local("../Sub/Note.md"), file("../Sub/Note.md", None));
        assert_eq!(local("%ED%95%9C%EA%B8%80.md"), file("한글.md", None));
        assert_eq!(
            local("#Section%20One"),
            Some(Local::Here("Section One".to_string()))
        );
        assert_eq!(local("100%.md"), file("100%.md", None));
    }

    #[test]
    fn a_decomposed_name_is_composed() {
        // "한" written as three jamo, the way macOS stores file names.
        let decomposed = "%E1%84%92%E1%85%A1%E1%86%AB.md";
        assert_eq!(
            local(decomposed),
            Some(Local::File {
                path: "한.md".to_string(),
                fragment: None
            })
        );
    }

    #[test]
    fn destinations_that_leave_the_vault() {
        for dest in [
            "",
            "https://example.com/Note.md",
            "mailto:a@example.com",
            "obsidian://open?vault=v&file=Note",
            "/about",
            "//example.com/Note.md",
            "?q=1",
            "C:/Notes/Note.md",
            "%FF.md",
        ] {
            assert_eq!(local(dest), None, "{dest:?}");
        }
    }
}
