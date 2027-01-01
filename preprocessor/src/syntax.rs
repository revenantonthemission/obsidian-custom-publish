//! Shared Obsidian syntax patterns — single source of truth for regexes
//! used across multiple modules (linker, transform, scanner).

use std::sync::LazyLock;

use regex::Regex;

/// Matches `[[target]]`, `[[target#heading]]`, `[[target#heading|alias]]`.
/// Groups: 1=target, 2=heading/block fragment (optional), 3=alias (optional).
///
/// The target may be empty: `[[#heading]]` names a place in the note the
/// link is written in. A match with neither a target nor a fragment
/// (`[[]]`, `[[|alias]]`) is not a link, and the caller leaves it.
///
/// The bar in front of the alias may carry a backslash. In a table a bare
/// bar ends the cell, so Obsidian has the alias of a link in a table written
/// as `[[target\|alias]]`. A note name cannot hold a backslash, so the
/// backslash is never part of the target.
pub static WIKILINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[\[([^\]#|]*?)(?:#([^\]|]+?))?(?:\\?\|([^\]]+?))?\]\]").unwrap()
});

/// The wikilinks of `text`, a note body or a line of one, in order: every
/// match of `WIKILINK_RE` that a backslash does not turn into text.
///
/// `\[[Note]]` is no link. The backslash makes the bracket behind it a
/// character, as it does for every piece of Markdown punctuation, and a link
/// needs two brackets to open. Two backslashes are a backslash, so the link
/// behind `\\[[Note]]` is a link. Where a bracket is a character, the search
/// goes on right behind it: `\[[[Note]]` is a bracket and a link.
///
/// Every reader of wikilinks in a body goes through here (the transform, the
/// link graph, the check for links to notes that are not there), so all of
/// them agree on what is a link.
pub fn wikilinks(text: &str) -> impl Iterator<Item = regex::Captures<'_>> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let caps = WIKILINK_RE.captures_at(text, from)?;
            let whole = caps.get(0)?;
            if is_escaped(text, whole.start()) {
                // `[` is one byte, so the next place is between characters.
                from = whole.start() + 1;
                continue;
            }
            from = whole.end();
            return Some(caps);
        }
    })
}

/// `text` with each of its wikilinks (`wikilinks`) replaced by what
/// `written` makes of it. Everything else stays, a link that a backslash
/// turned into text included.
pub fn replace_wikilinks(
    text: &str,
    mut written: impl FnMut(&regex::Captures<'_>) -> String,
) -> String {
    let mut replaced = String::with_capacity(text.len());
    let mut copied = 0;
    for caps in wikilinks(text) {
        let Some(whole) = caps.get(0) else { continue };
        replaced.push_str(&text[copied..whole.start()]);
        replaced.push_str(&written(&caps));
        copied = whole.end();
    }
    replaced.push_str(&text[copied..]);
    replaced
}

/// Whether an odd number of backslashes stands right before `at`: the last
/// of them makes the character at `at` a character and nothing else.
pub fn is_escaped(text: &str, at: usize) -> bool {
    let backslashes = text.as_bytes()[..at]
        .iter()
        .rev()
        .take_while(|byte| **byte == b'\\')
        .count();
    backslashes % 2 == 1
}

/// Matches `^block-id` annotations at end of lines.
/// Group 1: the block ID (alphanumeric + hyphens).
pub static BLOCK_ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s\^([a-zA-Z0-9-]+)\s*$").unwrap());

/// Matches image embeds: `![[file.png]]`, `![[file.jpg|300]]`,
/// `![[file.png|300x200]]`, or `![[file.png|caption]]`.
/// The extensions are the image formats Obsidian accepts.
/// A `#` after the file name starts a tail that belongs to the image, such
/// as `#invert`: `![[file.png#invert|300]]`.
/// The caption may hold a `]` that does not close the embed, so a caption can
/// carry math such as `$A[r] = 4$`.
/// The bar may carry a backslash, as it must in a table: `![[file.png\|300]]`.
/// Groups: `file`=file name with its extension, `tail`=the `#` and what
/// follows it (optional), `bar`=pipe value (optional).
pub static IMAGE_EMBED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"!\[\[(?P<file>[^\]|]+?\.(?i:avif|bmp|gif|jpeg|jpg|png|svg|webp))",
        r"(?P<tail>#[^\]|\\\n]*)?",
        r"(?:\\?\|(?P<bar>(?:[^\]\n]|\][^\]\n])*\]?))?\]\]",
    ))
    .unwrap()
});

/// Matches an image embed's size suffix: `300` or `300x200`.
/// Groups: 1=width, 2=height (optional).
///
/// The site's renderer reads a size with the same numbers
/// (`site/src/lib/image-size-syntax.ts`). Change the two together: a value
/// that is a size here and not there is published as a caption.
pub static IMAGE_SIZE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d+)(?:x(\d+))?$").unwrap());

/// Matches Markdown images `![alt](src)` with an optional `"title"` or `'title'`.
/// Groups: 1=alt text, 2=source, 3=title with leading whitespace (optional).
pub static MARKDOWN_IMAGE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"!\[([^\]]*)\]\(([^)\s]+)(\s+(?:"[^"]*"|'[^']*'))?\)"#).unwrap());

/// Matches transclusions: `![[Note Name]]`, `![[Note Name#^block-id]]`, or `![[Note Name#Heading]]`.
/// Groups: 1=note name, 2=block ID (optional, with `^` prefix stripped), 3=heading (optional).
pub static TRANSCLUSION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"!\[\[([^\]#]+?)(?:#(?:\^([a-zA-Z0-9-]+)|([^\]]+?)))?\]\]").unwrap()
});

/// Matches an embed of a part of the note it is written in: `![[#Heading]]`
/// or `![[#^block-id]]`. `TRANSCLUSION_RE` takes a name before the `#`.
/// Groups: 1=block ID (optional, with `^` prefix stripped), 2=heading (optional).
pub static OWN_EMBED_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"!\[\[#(?:\^([a-zA-Z0-9-]+)|([^\]]+?))\]\]").unwrap());

/// Matches markdown headings with level and text capture.
/// Groups: 1=hash marks (level), 2=heading text.
pub static HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^(#{1,6})\s+(.+)$").unwrap());

/// Matches HTML tags (opening, closing, and self-closing).
/// Used by preview and search modules for stripping HTML from plain text.
pub static HTML_TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());

/// Matches wikilinks and embeds: `[[target]]`, `[[target|alias]]`, `![[target]]`, `![[target|alias]]`.
/// Groups: 1=target, 2=alias (optional). Used for stripping in preview/search.
pub static EMBED_OR_WIKILINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"!?\[\[([^\]|]+)(?:\|([^\]]+))?\]\]").unwrap());

/// Whether `found`, a match of `EMBED_OR_WIKILINK_RE` in `text`, is a link
/// that a backslash turned into text: `\[[Note]]` (`wikilinks`). An embed is
/// never one: `\![[Note]]` has its backslash before the `!`.
pub fn is_text_by_a_backslash(text: &str, found: &regex::Captures<'_>) -> bool {
    found
        .get(0)
        .is_some_and(|whole| whole.as_str().starts_with('[') && is_escaped(text, whole.start()))
}

/// Matches `^block-id` annotations at end of lines (for stripping, no capture).
pub static BLOCK_REF_STRIP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*\^[\w-]+\s*$").unwrap());

/// Matches inline markdown syntax for stripping: **, *, __, _, `, ~~, ==.
pub static INLINE_MARKDOWN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\*{1,2}|_{1,2}|`|~~|==)").unwrap());

/// Matches markdown links `[text](url)` for stripping — keeps the text.
pub static MARKDOWN_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").unwrap());

/// Matches runs of whitespace for normalization.
pub static MULTI_SPACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

/// Find the YAML frontmatter byte range in content.
///
/// Returns the range of the YAML text between the opening `---` and closing `\n---`.
/// The body content starts at `range.end + 4` (skipping the `\n---` delimiter).
/// Returns `None` if there is no valid frontmatter.
pub fn frontmatter_range(content: &str) -> Option<std::ops::Range<usize>> {
    if !content.starts_with("---") {
        return None;
    }
    content[3..].find("\n---").map(|end| 3..3 + end)
}

#[cfg(test)]
mod tests {
    use super::{
        IMAGE_EMBED_RE, IMAGE_SIZE_RE, MARKDOWN_IMAGE_RE, WIKILINK_RE, replace_wikilinks, wikilinks,
    };

    /// The targets of the wikilinks of `text` (`wikilinks`).
    fn targets(text: &str) -> Vec<String> {
        wikilinks(text).map(|caps| caps[1].to_string()).collect()
    }

    #[test]
    fn a_backslash_turns_a_wikilink_into_text() {
        assert_eq!(targets(r"앞 \[[Note]] 뒤"), Vec::<String>::new());
        assert_eq!(targets(r"\[[A]] 와 [[B]]"), ["B"]);
        assert_eq!(targets(r"[[A]] 와 \[[B|이름]] 와 [[C#제목]]"), ["A", "C"]);
    }

    #[test]
    fn two_backslashes_are_a_backslash_and_the_link_is_a_link() {
        assert_eq!(targets(r"\\[[Note]]"), ["Note"]);
        assert_eq!(targets(r"\\\[[Note]]"), Vec::<String>::new());
    }

    #[test]
    fn a_backslash_before_a_letter_turns_nothing_into_text() {
        assert_eq!(targets(r"C:\dir [[Note]]"), ["Note"]);
        // Only the backslash right before the brackets counts.
        assert_eq!(targets(r"\ [[Note]]"), ["Note"]);
    }

    #[test]
    fn behind_a_bracket_that_is_a_character_the_search_goes_on() {
        // `\[` is a bracket, and `[[Note]]` behind it is a link.
        assert_eq!(targets(r"\[[[Note]]"), ["Note"]);
    }

    #[test]
    fn replacing_leaves_the_link_that_is_text_as_written() {
        let replaced = replace_wikilinks(r"\[[A]] 와 [[B]] 와 \[[C]]", |caps| {
            format!("<{}>", &caps[1])
        });
        assert_eq!(replaced, r"\[[A]] 와 <B> 와 \[[C]]");
        assert_eq!(
            replace_wikilinks("링크 없음", |_| String::new()),
            "링크 없음"
        );
    }

    /// `(target, fragment, alias)` of the first wikilink in `input`.
    fn wikilink(input: &str) -> Option<(&str, Option<&str>, Option<&str>)> {
        let caps = WIKILINK_RE.captures(input)?;
        Some((
            caps.get(1).map_or("", |m| m.as_str()),
            caps.get(2).map(|m| m.as_str()),
            caps.get(3).map(|m| m.as_str()),
        ))
    }

    #[test]
    fn wikilink_parts() {
        assert_eq!(wikilink("[[Note]]"), Some(("Note", None, None)));
        assert_eq!(
            wikilink("[[Note|이름]]"),
            Some(("Note", None, Some("이름")))
        );
        assert_eq!(
            wikilink("[[Note#제목|이름]]"),
            Some(("Note", Some("제목"), Some("이름")))
        );
        assert_eq!(
            wikilink("[[Note#하나#둘]]"),
            Some(("Note", Some("하나#둘"), None))
        );
    }

    #[test]
    fn wikilink_to_a_place_in_the_same_note_has_no_target() {
        assert_eq!(wikilink("[[#제목]]"), Some(("", Some("제목"), None)));
        assert_eq!(
            wikilink("[[#^block-id]]"),
            Some(("", Some("^block-id"), None))
        );
        assert_eq!(
            wikilink("[[#제목|이름]]"),
            Some(("", Some("제목"), Some("이름")))
        );
        // Matched, and left alone by the callers: no target and no fragment.
        assert_eq!(wikilink("[[]]"), Some(("", None, None)));
        assert_eq!(wikilink("[[|이름]]"), Some(("", None, Some("이름"))));
    }

    #[test]
    fn wikilink_alias_bar_may_carry_a_backslash() {
        assert_eq!(
            wikilink(r"| [[Note\|표 안 이름]] |"),
            Some(("Note", None, Some("표 안 이름")))
        );
        assert_eq!(
            wikilink(r"[[Note#제목\|이름]]"),
            Some(("Note", Some("제목"), Some("이름")))
        );
    }

    #[test]
    fn image_embed_bar_may_carry_a_backslash() {
        let caps = IMAGE_EMBED_RE
            .captures(r"| ![[figure.png\|50]] |")
            .expect("expected image embed");
        assert_eq!(&caps[1], "figure.png");
        assert_eq!(caps.name("bar").map(|m| m.as_str()), Some("50"));
    }

    #[test]
    fn image_embed_extensions_are_case_insensitive() {
        for input in [
            "![[image.png]]",
            "![[image.PNG]]",
            "![[image.JpEg|300]]",
            "![[image.SVG|300x200]]",
            "![[image.WebP]]",
        ] {
            assert!(
                IMAGE_EMBED_RE.is_match(input),
                "expected image embed: {input}"
            );
        }
    }

    #[test]
    fn image_embed_takes_every_image_format_obsidian_accepts() {
        for extension in ["avif", "bmp", "gif", "jpeg", "jpg", "png", "svg", "webp"] {
            let input = format!("![[image.{extension}]]");
            assert!(
                IMAGE_EMBED_RE.is_match(&input),
                "expected image embed: {input}"
            );
        }
        // Not images: a note, and the files a player or a viewer shows.
        for input in ["![[Note]]", "![[sound.mp3]]", "![[paper.pdf]]"] {
            assert!(!IMAGE_EMBED_RE.is_match(input), "not an image: {input}");
        }
    }

    #[test]
    fn image_embed_keeps_a_tail_apart_from_the_file_name() {
        let caps = IMAGE_EMBED_RE
            .captures("![[figure.png#invert]]")
            .expect("expected image embed");
        assert_eq!(&caps["file"], "figure.png");
        assert_eq!(caps.name("tail").map(|m| m.as_str()), Some("#invert"));
        assert!(caps.name("bar").is_none());

        let caps = IMAGE_EMBED_RE
            .captures(r"| ![[figure.png#invert\|300]] |")
            .expect("expected image embed");
        assert_eq!(&caps["file"], "figure.png");
        assert_eq!(caps.name("tail").map(|m| m.as_str()), Some("#invert"));
        assert_eq!(caps.name("bar").map(|m| m.as_str()), Some("300"));

        let caps = IMAGE_EMBED_RE
            .captures("![[figure.png]]")
            .expect("expected image embed");
        assert!(caps.name("tail").is_none());
    }

    #[test]
    fn image_embed_captures_a_non_size_pipe_value() {
        let caps = IMAGE_EMBED_RE
            .captures("![[figure.png|A caption with 300 numbers]]")
            .expect("expected image embed");
        assert_eq!(&caps[1], "figure.png");
        assert_eq!(
            caps.name("bar").map(|m| m.as_str()),
            Some("A caption with 300 numbers")
        );
        assert!(IMAGE_SIZE_RE.captures(&caps["bar"]).is_none());
    }

    #[test]
    fn image_embed_captions_keep_a_bracket_that_is_not_the_closing_pair() {
        let caps = IMAGE_EMBED_RE
            .captures("![[figure.png|그림 7.1: 피벗 $A[r] = 4$를 기준으로 재배치된다.]]")
            .expect("expected image embed");
        assert_eq!(&caps[1], "figure.png");
        assert_eq!(
            caps.name("bar").map(|m| m.as_str()),
            Some("그림 7.1: 피벗 $A[r] = 4$를 기준으로 재배치된다.")
        );
    }

    #[test]
    fn image_embed_captions_keep_a_trailing_bracket() {
        let caps = IMAGE_EMBED_RE
            .captures("![[figure.png|배열 A[r]]]")
            .expect("expected image embed");
        assert_eq!(caps.name("bar").map(|m| m.as_str()), Some("배열 A[r]"));
    }

    #[test]
    fn image_size_matches_number_and_dimensions() {
        let width = IMAGE_SIZE_RE.captures("300").expect("expected width");
        assert_eq!(&width[1], "300");
        assert!(width.get(2).is_none());

        let dimensions = IMAGE_SIZE_RE
            .captures("300x200")
            .expect("expected dimensions");
        assert_eq!(&dimensions[1], "300");
        assert_eq!(dimensions.get(2).map(|m| m.as_str()), Some("200"));

        assert!(IMAGE_SIZE_RE.captures("300px").is_none());
    }

    #[test]
    fn markdown_image_captures_alt_source_and_title() {
        let caps = MARKDOWN_IMAGE_RE
            .captures(r#"![A caption](figure.png "title")"#)
            .expect("expected Markdown image");
        assert_eq!(&caps[1], "A caption");
        assert_eq!(&caps[2], "figure.png");
        assert_eq!(caps.get(3).map(|m| m.as_str()), Some(r#" "title""#));
    }
}
