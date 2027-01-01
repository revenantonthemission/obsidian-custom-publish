//! Blocks that a line of their own names.
//!
//! Obsidian names a block with `^id` at the end of its last line. A table,
//! a list, a quote, a callout or a code block has no line that can take it,
//! so there the id stands on a line of its own after the block, with a blank
//! line on each side (Obsidian's help, "Link to a block in a note"):
//!
//! ```text
//! | a | b |
//! | - | - |
//! | 1 | 2 |
//!
//! ^table-id
//! ```
//!
//! The id names the block before it. Which lines that block is, only a
//! parser can tell: a list, a code block or a block of math holds blank
//! lines. The blocks are those of `math::top_level_blocks`, so a block of
//! math is one block here too.
//!
//! This is about the top level of a note. A line `^id` inside a quote or a
//! list item is left to `transform::inject_block_anchors`, which puts an
//! anchor where the line stands.
//!
//! The id at the end of a line (`text ^id`) is not read here either
//! (`syntax::BLOCK_ID_RE`).

use std::borrow::Cow;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

/// A line that holds a block id and nothing else: letters, digits and
/// hyphens after the `^`, as at the end of a line.
static ID_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*\^([a-zA-Z0-9-]+)[ \t]*$").unwrap());

/// A block of the top level of a text that a line of its own names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedBlock {
    pub id: String,
    /// The lines of the block, by their index in the text.
    pub lines: Range<usize>,
    /// The line that holds the id.
    pub id_line: usize,
}

/// The lines of `text`, each with its line end.
fn lines_of(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// The blocks of `text` that a line of their own names, in the order of
/// those lines. `text` is a note body as it is written, code and math in
/// place (no frontmatter).
///
/// Such a line is a paragraph of the top level that holds the id and
/// nothing else. It names the block before it. Several such lines after one
/// block all name that block. A line with nothing before it names nothing.
pub(crate) fn named_by_a_line(text: &str) -> Vec<NamedBlock> {
    if !text.contains('^') {
        return Vec::new();
    }
    let lines = lines_of(text);
    let mut named = Vec::new();
    let mut before: Option<Range<usize>> = None;
    for block in crate::math::top_level_blocks(text) {
        let id = (block.paragraph && block.lines.len() == 1)
            .then(|| lines.get(block.lines.start))
            .flatten()
            .and_then(|line| ID_LINE_RE.captures(line.trim_end_matches(['\r', '\n'])))
            .map(|caps| caps[1].to_string());
        match (id, &before) {
            (Some(id), Some(lines)) => named.push(NamedBlock {
                id,
                lines: lines.clone(),
                id_line: block.lines.start,
            }),
            // Nothing stands before the line: it stays as it is written.
            (Some(_), None) => {}
            (None, _) => before = Some(block.lines),
        }
    }
    named
}

/// The text of the block that `named` names, without the line end after its
/// last line.
pub(crate) fn text_of<'a>(text: &'a str, named: &NamedBlock) -> &'a str {
    let lines = lines_of(text);
    let start: usize = lines[..named.lines.start]
        .iter()
        .map(|line| line.len())
        .sum();
    let length: usize = lines[named.lines.clone()]
        .iter()
        .map(|line| line.len())
        .sum();
    text[start..start + length].trim_end_matches(['\r', '\n'])
}

/// `text` with an anchor before each block that a line of its own names,
/// and without those lines.
///
/// The anchor is an empty element on a line of its own, `<div id="^id">`,
/// with a blank line after it. It takes no room on the page, and a link to
/// `#^id` lands where the block starts. Written where the id stands, after
/// the block, it would put the reader below the table that the link is
/// about.
///
/// This runs over a body before its code and math are taken out
/// (`CodeMask::hide`): which lines a block is has to be read from the text
/// as it is written.
pub(crate) fn with_anchors(text: &str) -> Cow<'_, str> {
    let named = named_by_a_line(text);
    if named.is_empty() {
        return Cow::Borrowed(text);
    }
    let lines = lines_of(text);
    let mut out = String::with_capacity(text.len() + named.len() * 32);
    for (index, line) in lines.iter().enumerate() {
        if named.iter().any(|block| block.id_line == index) {
            continue;
        }
        for block in named.iter().filter(|block| block.lines.start == index) {
            // The line end of the note, so that a note keeps one kind.
            let end = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            out.push_str(&format!(r#"<div id="^{}"></div>{end}{end}"#, block.id));
        }
        out.push_str(line);
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The id and the text of each named block.
    fn named(text: &str) -> Vec<(String, &str)> {
        named_by_a_line(text)
            .iter()
            .map(|block| (block.id.clone(), text_of(text, block)))
            .collect()
    }

    fn one(text: &str) -> (String, &str) {
        let mut all = named(text);
        assert_eq!(all.len(), 1, "{text:?}");
        all.remove(0)
    }

    #[test]
    fn a_line_of_its_own_names_the_block_before_it() {
        let table = "| a | b |\n| - | - |\n| 1 | 2 |";
        assert_eq!(
            one(&format!("앞 글\n\n{table}\n\n^table-id\n\n뒤 글\n")),
            ("table-id".to_string(), table)
        );
        assert_eq!(one("> 인용\n> 둘째 줄\n\n^q\n").1, "> 인용\n> 둘째 줄");
        assert_eq!(
            one("> [!note] 제목\n> 본문\n\n^c\n").1,
            "> [!note] 제목\n> 본문"
        );
        assert_eq!(one("문단 하나\n\n^p\n").1, "문단 하나");
        assert_eq!(one("## 제목\n\n^h\n").1, "## 제목");
    }

    #[test]
    fn a_block_holds_its_blank_lines() {
        // A list whose items stand apart, with a nested list.
        let list = "- 하나\n\n- 둘\n  - 둘의 하나\n\n- 셋";
        assert_eq!(one(&format!("앞 글\n\n{list}\n\n^list\n")).1, list);
        // A code block.
        let code = "```js\na\n\nb\n```";
        assert_eq!(one(&format!("{code}\n\n^code\n")).1, code);
        // A block of math, on lines of its own and beside its `$$`.
        let math = "$$\na\n\nb\n$$";
        assert_eq!(one(&format!("앞 글\n\n{math}\n\n^eq\n")).1, math);
        let math = "$$\\begin{aligned}\na\n\nb\n\\end{aligned}$$";
        assert_eq!(one(&format!("앞 글\n\n{math}\n\n^eq\n")).1, math);
    }

    #[test]
    fn what_is_no_such_line() {
        // Nothing before it.
        assert!(named("^first\n\n글\n").is_empty());
        // The last line of a paragraph, a row of a table, a line of a list
        // item or of a quote that goes on without its marker.
        assert!(named("글\n^id\n").is_empty());
        assert!(named("| a |\n| - |\n^id\n").is_empty());
        assert!(named("- 항목\n^id\n").is_empty());
        assert!(named("> 인용\n^id\n").is_empty());
        // Words beside it, or characters that an id does not have.
        assert!(named("글\n\n^id 그리고\n").is_empty());
        assert!(named("글\n\n^한글\n").is_empty());
        assert!(named("글\n\n^a_b\n").is_empty());
        assert!(named("글\n\n^\n").is_empty());
        // Code.
        assert!(named("글\n\n```\n^id\n```\n").is_empty());
        assert!(named("글\n\n    ^id\n").is_empty());
        assert!(named("글\n\n`^id`\n").is_empty());
        // Inside a quote or a list item: not the top level.
        assert!(named("> 인용\n>\n> ^id\n").is_empty());
        assert!(named("- 항목\n\n  ^id\n").is_empty());
        // Inside a block of math that nothing closes.
        assert!(named("$$ a\n\n^id\n").is_empty());
    }

    #[test]
    fn spaces_around_the_id_and_either_line_end() {
        assert_eq!(one("글\n\n  ^id  \n").0, "id");
        assert_eq!(one("글\r\n\r\n^id\r\n"), ("id".to_string(), "글"));
        // No line end after the last line.
        assert_eq!(one("글\n\n^id"), ("id".to_string(), "글"));
    }

    #[test]
    fn several_lines_after_one_block_name_that_block() {
        assert_eq!(
            named("| a |\n| - |\n\n^one\n\n^two\n\n글\n"),
            [
                ("one".to_string(), "| a |\n| - |"),
                ("two".to_string(), "| a |\n| - |")
            ]
        );
    }

    #[test]
    fn the_anchor_stands_before_the_block_and_the_line_goes() {
        assert_eq!(
            with_anchors("앞 글\n\n| a |\n| - |\n\n^t\n\n뒤 글\n"),
            "앞 글\n\n<div id=\"^t\"></div>\n\n| a |\n| - |\n\n\n뒤 글\n"
        );
        // Right after a line of another block.
        assert_eq!(
            with_anchors("## 제목\n- 하나\n- 둘\n\n^l\n"),
            "## 제목\n<div id=\"^l\"></div>\n\n- 하나\n- 둘\n\n"
        );
        assert_eq!(
            with_anchors("글\r\n\r\n> 인용\r\n\r\n^q\r\n"),
            "글\r\n\r\n<div id=\"^q\"></div>\r\n\r\n> 인용\r\n\r\n"
        );
        // Two names for one block.
        assert_eq!(
            with_anchors("| a |\n| - |\n\n^one\n\n^two\n"),
            "<div id=\"^one\"></div>\n\n<div id=\"^two\"></div>\n\n| a |\n| - |\n\n\n"
        );
    }

    #[test]
    fn a_text_without_such_a_line_stays_as_it_is() {
        for text in ["", "글 ^id\n", "- 항목 ^id\n", "x^2 + y^2\n", "^first\n"] {
            assert!(matches!(with_anchors(text), Cow::Borrowed(_)), "{text:?}");
        }
    }
}
