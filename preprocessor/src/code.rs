//! Where a note's text is code.
//!
//! Every pass that must leave code alone asks here, so "is this code?" has
//! one answer in the preprocessor. The answer comes from a CommonMark parser
//! (pulldown-cmark), the same family of rules the site's renderer follows:
//! a code block may sit inside a quote or a list item, opens with backticks or
//! tildes of any length, and ends with its container. A line-by-line test of
//! "starts with three backticks" follows none of that.
//!
//! The parser runs with the extensions that move where code is:
//!
//! - tables: a cell boundary splits what would be a code span;
//! - footnotes: an indented continuation of a footnote is not a code block;
//! - math: a backtick inside `$…$` opens no code span;
//! - wikilinks: a backtick inside a link target opens no code span, so
//!   `[[Git#`git rebase` 사용법]]` stays one link.
//!
//! # Math is read twice
//!
//! Readers do not agree on `$`. The parser here follows the strict rule: no
//! space just inside the `$` signs, no digit after the closing one, and math
//! only inside a paragraph. The site's renderer, and Obsidian as far as its
//! help pages say, also take a line that starts with `$$` as the start of a
//! block of math that runs to the next such line whatever lies between, and
//! the site pairs any two runs of `$` of the same length. One reading turns
//! the other's code into math or into plain text: a fence line inside a `$$`
//! block opens no code block, and ``$5 and `code` and $10`` is one piece of
//! math to the site.
//!
//! So a text that holds a `$` is read a second time, the loose way
//! (`loose_reading`). Each block and span says whether both readings see it
//! (`agreed`), and code that only the loose reading sees is listed
//! (`loose_only`). A pass that must not be wrong about code, the removal of
//! hidden text above all, trusts only what both readings see.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

/// One code block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeBlock {
    /// The whole block. A fenced block runs from its opening fence to the end
    /// of its closing fence, or to the end of its last line when its
    /// container ends first. An indented block is its lines.
    pub range: Range<usize>,
    /// Opened by a fence (backticks or tildes), not by indentation.
    pub fenced: bool,
    /// The code itself, in document order, without the quote markers and the
    /// indentation that belong to the block's container. One range may hold
    /// several lines; line endings are included.
    pub text: Vec<Range<usize>>,
    /// The loose reading of math sees this same block. Always true for a
    /// block made by indentation, which the second reading does not compare.
    pub agreed: bool,
}

/// One inline code span, backticks included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSpan {
    pub range: Range<usize>,
    /// Inside the text of an image or of a wikilink: the caption of
    /// `![[figure.png|caption]]`, the alt text of `![alt](figure.png)`, the
    /// alias of `[[Note|alias]]`. The transforms write that text into HTML,
    /// and whether Obsidian reads code inside an alias was not checked, so no
    /// pass treats such a span as code.
    pub in_caption: bool,
    /// The loose reading of math sees this same span.
    pub agreed: bool,
}

/// The code blocks and code spans of one text, each sorted by position.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CodeMap {
    pub blocks: Vec<CodeBlock>,
    pub spans: Vec<CodeSpan>,
    /// Fenced code blocks (as whole lines) and code spans that only the loose
    /// reading of math sees, sorted by position.
    pub loose_only: Vec<Range<usize>>,
}

/// Find the code in `text`, which is a note body or a part of one (no
/// frontmatter).
pub fn code_map(text: &str) -> CodeMap {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_MATH);
    options.insert(Options::ENABLE_WIKILINKS);

    let mut map = CodeMap::default();
    let mut open_block: Option<CodeBlock> = None;
    // Images and wikilinks that are open, innermost last.
    let mut captions: Vec<bool> = Vec::new();

    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                open_block = Some(CodeBlock {
                    range,
                    fenced: matches!(kind, CodeBlockKind::Fenced(_)),
                    text: Vec::new(),
                    agreed: true,
                });
            }
            Event::Text(_) => {
                if let Some(block) = &mut open_block {
                    block.text.push(range);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(block) = open_block.take() {
                    map.blocks.push(block);
                }
            }
            Event::Start(Tag::Image { .. }) => captions.push(true),
            Event::Start(Tag::Link { link_type, .. }) => {
                captions.push(matches!(link_type, LinkType::WikiLink { .. }));
            }
            Event::End(TagEnd::Image | TagEnd::Link) => {
                captions.pop();
            }
            Event::Code(_) => map.spans.push(CodeSpan {
                range,
                in_caption: captions.contains(&true),
                agreed: true,
            }),
            _ => {}
        }
    }

    map.blocks.sort_by_key(|block| block.range.start);
    map.spans.sort_by_key(|span| span.range.start);

    if text.contains('$') {
        compare_with_loose_reading(text, &mut map);
    }
    map
}

/// Read `text` the loose way and record in `map`, which holds the strict
/// reading, where the two differ.
fn compare_with_loose_reading(text: &str, map: &mut CodeMap) {
    let lines = line_starts(text);
    let loose = loose_reading(text, map);

    let mut strict_fences = Vec::new();
    for block in map.blocks.iter_mut().filter(|block| block.fenced) {
        let span = (
            line_of(&lines, block.range.start),
            line_of(&lines, last_byte(&block.range)),
        );
        block.agreed = loose.fences.binary_search(&span).is_ok();
        strict_fences.push(span);
    }
    for span in &mut map.spans {
        span.agreed = loose
            .spans
            .binary_search_by_key(&(span.range.start, span.range.end), |range| {
                (range.start, range.end)
            })
            .is_ok();
    }

    let fences = loose
        .fences
        .iter()
        .filter(|span| strict_fences.binary_search(span).is_err())
        .map(|&(first, last)| lines[first]..lines.get(last + 1).copied().unwrap_or(text.len()));
    let spans = loose.spans.iter().filter(|range| {
        map.spans
            .binary_search_by_key(&(range.start, range.end), |span| {
                (span.range.start, span.range.end)
            })
            .is_err()
    });
    map.loose_only = fences.chain(spans.cloned()).collect();
    map.loose_only.sort_by_key(|range| range.start);
}

/// The code of a text when its math is read the loose way.
struct Loose {
    /// Fenced code blocks as (first line, last line), sorted. Blocks of math
    /// are not among them.
    fences: Vec<(usize, usize)>,
    /// Code spans as ranges of the text, sorted.
    spans: Vec<Range<usize>>,
}

/// A character put next to a rewritten `$`. It keeps the rewritten run apart
/// from real backticks around it and keeps it from opening a code fence at
/// the start of a line. A noncharacter: plain text to the parser.
const GUARD: char = '\u{FDD2}';

/// Read `text` with its math taken the loose way.
///
/// The parser has no such mode, so the text is rewritten into one it reads
/// the same way and parsed again with math turned off:
///
/// - A line that starts with `$$` and holds no other `$` becomes a fence of
///   tildes, longer than any in the text. A block of math then behaves as
///   the site's renderer makes it behave, like a fenced block: it opens and
///   closes on such lines only, holds anything, and ends with its quote or
///   list item.
/// - Every other run of `$` becomes a run of backticks, longer than any in
///   the text. Inline math then pairs like a code span: with the next run of
///   the same length, whatever lies between.
///
/// A backslash before a `$` keeps its meaning, because it now stands before
/// a backtick. A `$$` line inside a code block fenced with tildes stays as it
/// is: as a fence of tildes it would close that block.
fn loose_reading(text: &str, strict: &CodeMap) -> Loose {
    let tilde_fences: Vec<&Range<usize>> = strict
        .blocks
        .iter()
        .filter(|block| block.fenced && text.as_bytes()[block.range.start] == b'~')
        .map(|block| &block.range)
        .collect();
    let in_tilde_fence = |at: usize| {
        tilde_fences
            .partition_point(|range| range.start <= at)
            .checked_sub(1)
            .is_some_and(|index| at < tilde_fences[index].end)
    };

    let longest_backticks = longest_run(text, b'`');
    let math_span = longest_backticks + 1;
    let math_fence = longest_run(text, b'~').max(2) + 1;

    let mut rewritten = String::with_capacity(text.len() + 64);
    // Each stretch copied unchanged: (start in `rewritten`, start in `text`).
    let mut copied: Vec<(usize, usize)> = Vec::new();
    let mut starts = Vec::new();
    let mut math_lines = Vec::new();

    let mut line_start = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        starts.push(rewritten.len());
        let flow = flow_start(line);
        let mut from = 0;
        while let Some(offset) = line[from..].find('$') {
            let start = from + offset;
            let length = line[start..]
                .bytes()
                .take_while(|byte| *byte == b'$')
                .count();
            let end = start + length;

            copied.push((rewritten.len(), line_start + from));
            rewritten.push_str(&line[from..start]);
            let opens_math_block = start == flow
                && length >= 2
                && !line[end..].contains('$')
                && !in_tilde_fence(line_start + start);
            if opens_math_block {
                rewritten.extend(std::iter::repeat_n('~', math_fence + length));
                math_lines.push(index);
            } else {
                // After a backslash the run must follow at once: the
                // backslash then takes one backtick off it, as it took one
                // `$` off the original.
                if !line[..start].ends_with('\\') {
                    rewritten.push(GUARD);
                }
                rewritten.extend(std::iter::repeat_n('`', math_span + length));
                rewritten.push(GUARD);
            }
            from = end;
        }
        copied.push((rewritten.len(), line_start + from));
        rewritten.push_str(&line[from..]);
        line_start += line.len();
    }

    // Where a copied character of `rewritten` sits in `text`.
    let original = |at: usize| {
        let (rewritten_start, text_start) = copied[copied
            .partition_point(|(start, _)| *start <= at)
            .saturating_sub(1)];
        text_start + (at - rewritten_start)
    };

    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_WIKILINKS);

    let mut loose = Loose {
        fences: Vec::new(),
        spans: Vec::new(),
    };
    for (event, range) in Parser::new_ext(&rewritten, options).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) => {
                let first = line_of(&starts, range.start);
                if math_lines.binary_search(&first).is_err() {
                    loose
                        .fences
                        .push((first, line_of(&starts, last_byte(&range))));
                }
            }
            Event::Code(_) => {
                let run = rewritten[range.clone()]
                    .bytes()
                    .take_while(|byte| *byte == b'`')
                    .count();
                // A real span opens and closes with real backticks, which
                // were copied. A longer run is math.
                if run <= longest_backticks {
                    loose
                        .spans
                        .push(original(range.start)..original(last_byte(&range)) + 1);
                }
            }
            _ => {}
        }
    }
    loose.fences.sort_unstable();
    loose.spans.sort_by_key(|range| range.start);
    loose
}

/// Where the content of `line` starts once its quote markers, list markers
/// and footnote label are passed: the place where a block may start.
fn flow_start(line: &str) -> usize {
    let bytes = line.as_bytes();
    let mut at = 0;
    loop {
        while matches!(bytes.get(at), Some(b' ' | b'\t')) {
            at += 1;
        }
        let rest = &bytes[at..];
        let marker = match rest.first() {
            Some(b'>') => 1,
            Some(b'-' | b'*' | b'+') if matches!(rest.get(1), Some(b' ' | b'\t')) => 1,
            Some(b'0'..=b'9') => {
                let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
                let closed = matches!(rest.get(digits), Some(b'.' | b')'));
                let spaced = matches!(rest.get(digits + 1), Some(b' ' | b'\t'));
                if digits > 9 || !closed || !spaced {
                    return at;
                }
                digits + 1
            }
            Some(b'[') if rest.get(1) == Some(&b'^') => {
                let label = rest[2..]
                    .iter()
                    .take_while(|byte| !matches!(byte, b']' | b'[' | b' ' | b'\t' | b'\n'))
                    .count();
                if label == 0 || !rest[2 + label..].starts_with(b"]:") {
                    return at;
                }
                2 + label + 2
            }
            _ => return at,
        };
        at += marker;
    }
}

/// The length of the longest run of `marker` in `text`.
fn longest_run(text: &str, marker: u8) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for byte in text.bytes() {
        current = if byte == marker { current + 1 } else { 0 };
        longest = longest.max(current);
    }
    longest
}

/// Where each line of `text` starts.
fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
    if starts.len() > 1 && starts.last() == Some(&text.len()) {
        starts.pop();
    }
    starts
}

/// The index of the line that holds `at`, given where the lines start.
fn line_of(starts: &[usize], at: usize) -> usize {
    starts
        .partition_point(|start| *start <= at)
        .saturating_sub(1)
}

/// The last byte of a range that is not empty; its start otherwise.
fn last_byte(range: &Range<usize>) -> usize {
    range.end.saturating_sub(1).max(range.start)
}

#[cfg(test)]
mod tests {
    use super::{CodeMap, code_map};

    fn blocks(text: &str) -> Vec<(&str, bool)> {
        code_map(text)
            .blocks
            .iter()
            .map(|block| (&text[block.range.clone()], block.fenced))
            .collect()
    }

    fn block_text(text: &str) -> Vec<&str> {
        code_map(text)
            .blocks
            .iter()
            .flat_map(|block| block.text.iter().map(|range| &text[range.clone()]))
            .collect()
    }

    fn spans(text: &str) -> Vec<&str> {
        code_map(text)
            .spans
            .iter()
            .map(|span| &text[span.range.clone()])
            .collect()
    }

    #[test]
    fn text_without_code_has_none() {
        assert_eq!(
            code_map("plain *text* and [[a link]]\n"),
            CodeMap::default()
        );
        assert_eq!(code_map(""), CodeMap::default());
    }

    #[test]
    fn backtick_and_tilde_fences_of_any_length() {
        assert_eq!(blocks("```js\ncode\n```\n"), [("```js\ncode\n```", true)]);
        assert_eq!(blocks("~~~md\n==x==\n~~~\n"), [("~~~md\n==x==\n~~~", true)]);
        // A longer fence holds a shorter one as text.
        let nested = "````md\n```js\ncode\n```\n````\n";
        assert_eq!(blocks(nested), [("````md\n```js\ncode\n```\n````", true)]);
        assert_eq!(block_text(nested), ["```js\ncode\n```\n"]);
    }

    #[test]
    fn a_fence_in_a_quote_ends_with_the_quote() {
        // The fence is never closed, yet the line after the quote is not code.
        let text = "> ```js\n> code\n\nafter\n";
        assert_eq!(blocks(text), [("```js\n> code\n", true)]);
        // The code is reported without the quote marker.
        assert_eq!(block_text(text), ["code\n"]);
    }

    #[test]
    fn a_fence_in_a_list_item_ends_with_the_item() {
        let text = "- item\n\n  ```\n  code\nafter\n";
        assert_eq!(blocks(text), [("```\n  code\n", true)]);
        assert_eq!(block_text(text), ["code\n"]);
    }

    #[test]
    fn a_quoted_fence_line_inside_a_fence_is_text() {
        // An example of a quoted code block, written inside a code block.
        let text = "```md\n> ```js\n> code\n> ```\n```\nafter\n";
        assert_eq!(blocks(text), [("```md\n> ```js\n> code\n> ```\n```", true)]);
    }

    #[test]
    fn indented_blocks_are_not_fenced() {
        assert_eq!(blocks("para\n\n    code\n\nafter\n"), [("code\n", false)]);
    }

    #[test]
    fn a_footnote_continuation_is_not_a_code_block() {
        let text = "text[^1]\n\n[^1]: first\n\n    second `code`\n";
        assert!(blocks(text).is_empty());
        assert_eq!(spans(text), ["`code`"]);
    }

    #[test]
    fn spans_keep_their_backticks() {
        assert_eq!(
            spans("`[[Target]]` and ``a ` b`` done\n"),
            ["`[[Target]]`", "``a ` b``"]
        );
    }

    #[test]
    fn a_span_does_not_cross_into_another_block() {
        // The heading starts a new block, so neither backtick opens a span.
        assert!(spans("text `open\n# Heading `close\n").is_empty());
        assert!(spans("text `open\n\nnext `close\n").is_empty());
        assert!(spans("text `open\n- item `close\n").is_empty());
    }

    #[test]
    fn a_span_may_run_over_the_lines_of_one_paragraph() {
        assert_eq!(spans("a `code\nmore` b\n"), ["`code\nmore`"]);
        assert_eq!(spans("> a `code\n> more` b\n"), ["`code\n> more`"]);
    }

    #[test]
    fn a_lone_or_escaped_backtick_opens_nothing() {
        assert!(spans("5` tall\n").is_empty());
        assert_eq!(spans("a \\` b ` c ` d\n"), ["` c `"]);
    }

    #[test]
    fn a_table_cell_boundary_splits_a_span() {
        let text = "| h1 | h2 |\n| - | - |\n| `a | b` | c |\n| `a \\| b` | d |\n";
        assert_eq!(spans(text), ["`a \\| b`"]);
    }

    #[test]
    fn backticks_inside_math_open_nothing() {
        assert!(spans("$a ` b$ and $d ` e$\n").is_empty());
    }

    #[test]
    fn backticks_inside_a_link_target_open_nothing() {
        // The alias is link text, so its code is a span.
        assert_eq!(
            spans("[[Git#`git rebase` 사용법]] and [[Note|the `foo` fn]]\n"),
            ["`foo`"]
        );
    }

    #[test]
    fn spans_inside_a_caption_are_marked() {
        let text = "![[figure.png|Figure `x`]] then `y` and ![alt `z`](a.png)\n";
        let marked: Vec<bool> = code_map(text)
            .spans
            .iter()
            .map(|span| span.in_caption)
            .collect();
        assert_eq!(marked, [true, false, true]);

        // A wikilink's alias is a caption. The text of a Markdown link is
        // Markdown, and so is the text after a link.
        let text = "[[Note|the `a` fn]] and [text `b`](https://example.com) and `c`\n";
        let marked: Vec<bool> = code_map(text)
            .spans
            .iter()
            .map(|span| span.in_caption)
            .collect();
        assert_eq!(marked, [true, false, false]);
    }

    #[test]
    fn raw_html_blocks_hold_no_code() {
        let text = "<div>\n`not a span`\n</div>\n\nafter `span`\n";
        assert_eq!(spans(text), ["`span`"]);
    }

    #[test]
    fn windows_line_endings() {
        let text = "a `b`\r\n```\r\ncode\r\n```\r\n";
        assert_eq!(spans(text), ["`b`"]);
        assert_eq!(blocks(text), [("```\r\ncode\r\n```", true)]);
    }

    /// Each fenced block and span with whether both readings of math see it,
    /// then the code only the loose reading sees.
    fn readings(text: &str) -> (Vec<(&str, bool)>, Vec<&str>) {
        let map = code_map(text);
        let fenced = map
            .blocks
            .iter()
            .filter(|block| block.fenced)
            .map(|block| (&text[block.range.clone()], block.agreed));
        let spans = map
            .spans
            .iter()
            .map(|span| (&text[span.range.clone()], span.agreed));
        let mut seen: Vec<(usize, &str, bool)> = fenced
            .chain(spans)
            .map(|(code, agreed)| (code.as_ptr() as usize, code, agreed))
            .collect();
        seen.sort_by_key(|(at, _, _)| *at);
        (
            seen.into_iter()
                .map(|(_, code, agreed)| (code, agreed))
                .collect(),
            map.loose_only
                .iter()
                .map(|range| &text[range.clone()])
                .collect(),
        )
    }

    #[test]
    fn text_without_a_dollar_is_read_once() {
        let (seen, loose_only) = readings("a `b`\n\n```\ncode\n```\n");
        assert_eq!(seen, [("`b`", true), ("```\ncode\n```", true)]);
        assert!(loose_only.is_empty());
    }

    #[test]
    fn a_closed_block_of_math_changes_nothing_after_it() {
        let text = "$$\nx = 1\n$$\n\n```\ncode\n```\nand `span`\n";
        let (seen, loose_only) = readings(text);
        assert_eq!(seen, [("```\ncode\n```", true), ("`span`", true)]);
        assert!(loose_only.is_empty());
    }

    #[test]
    fn math_on_one_line_changes_nothing_after_it() {
        let text = "$$x = 1$$\n\n```\ncode\n```\n";
        assert_eq!(readings(text).0, [("```\ncode\n```", true)]);
    }

    #[test]
    fn a_fence_line_inside_a_block_of_math() {
        // Strict: the fence opens inside the math and closes at the second
        // fence line. Loose: the math holds the first fence line, and the
        // second one opens the code block that the third closes.
        let text = "$$\n```\n$$\n\ntext\n\n```\ncode\n```\n";
        let (seen, loose_only) = readings(text);
        assert_eq!(seen, [("```\n$$\n\ntext\n\n```", false), ("```\n", false)]);
        assert_eq!(loose_only, ["```\ncode\n```\n"]);
    }

    #[test]
    fn a_block_of_math_that_never_closes() {
        // The loose reading takes the rest of the text as math.
        let text = "$$\nx\n\n```\ncode\n```\n";
        let (seen, loose_only) = readings(text);
        assert_eq!(seen, [("```\ncode\n```", false)]);
        assert!(loose_only.is_empty());
    }

    #[test]
    fn math_with_text_on_its_marker_lines_never_closes() {
        // `+ 2$$` does not start with `$$`, so it closes nothing.
        let text = "$$x = 1\n+ 2$$\n\n```\ncode\n```\n";
        assert_eq!(readings(text).0, [("```\ncode\n```", false)]);
    }

    #[test]
    fn a_block_of_math_in_a_quote_ends_with_the_quote() {
        let text = "> $$\n> x\n\n```\ncode\n```\n";
        assert_eq!(readings(text).0, [("```\ncode\n```", true)]);
    }

    #[test]
    fn a_block_of_math_in_a_list_item_or_a_footnote() {
        // The strict reading's fence is left open and ends with the item;
        // the loose reading has math there. Both see the block after it.
        let item = "- $$\n  ```\n  $$\n\n```\ncode\n```\n";
        assert_eq!(
            readings(item).0,
            [("```\n  $$\n\n", false), ("```\ncode\n```", true)]
        );
        let footnote = "[^1]: $$\n    ```\n    $$\n\n```\ncode\n```\n";
        assert_eq!(
            readings(footnote).0,
            [("```\n    $$\n\n", false), ("```\ncode\n```", true)]
        );
    }

    #[test]
    fn a_dollar_line_inside_a_code_block_is_code() {
        let backticks = "```\n$$\n```\nand `span`\n";
        assert_eq!(
            readings(backticks).0,
            [("```\n$$\n```", true), ("`span`", true)]
        );
        let tildes = "~~~\n$$\n~~~\nand `span`\n";
        assert_eq!(
            readings(tildes).0,
            [("~~~\n$$\n~~~", true), ("`span`", true)]
        );
    }

    #[test]
    fn a_span_inside_a_block_of_math() {
        // A blank line ends the strict reading's math, not the loose one's.
        let text = "$$\nx\n\n`span`\n$$\n";
        assert_eq!(readings(text).0, [("`span`", false)]);
    }

    #[test]
    fn prices_swallow_a_span_in_the_loose_reading() {
        // Strict: no math, because a space stands before the second `$`.
        let text = "cost $5 `a` and $10 `b`\n";
        assert_eq!(readings(text).0, [("`a`", false), ("`b`", true)]);
    }

    #[test]
    fn math_both_readings_agree_on_leaves_spans_alone() {
        let text = "$x$ and `a` and $y$ and $$z$$ `b`\n";
        let (seen, loose_only) = readings(text);
        assert_eq!(seen, [("`a`", true), ("`b`", true)]);
        assert!(loose_only.is_empty());
    }

    #[test]
    fn a_span_only_the_loose_reading_sees() {
        // Strict: the braces keep the second `$` inside one piece of math
        // that runs to the last `$`. Loose: math up to the second `$`, then
        // a span.
        let text = "$x {$ `b` } y$\n";
        let (seen, loose_only) = readings(text);
        assert!(seen.is_empty());
        assert_eq!(loose_only, ["`b`"]);
    }

    #[test]
    fn a_dollar_inside_a_span_is_code_in_both_readings() {
        let text = "`$` and `$HOME` and ``a $ b`` then `c`\n";
        let (seen, loose_only) = readings(text);
        assert_eq!(
            seen,
            [
                ("`$`", true),
                ("`$HOME`", true),
                ("``a $ b``", true),
                ("`c`", true)
            ]
        );
        assert!(loose_only.is_empty());
    }

    #[test]
    fn an_escaped_dollar_opens_no_math() {
        let text = "\\$5 `a` and $10\n";
        assert_eq!(readings(text).0, [("`a`", true)]);
        // The backslash takes one `$` off the run; the other still pairs.
        let text = "\\$$5 `a` and $10\n";
        assert_eq!(readings(text).0, [("`a`", false)]);
    }

    #[test]
    fn a_dollar_at_the_start_of_a_line_opens_no_code_block() {
        let text = "$5 is the price\n\n`span`\n";
        let (seen, loose_only) = readings(text);
        assert_eq!(seen, [("`span`", true)]);
        assert!(loose_only.is_empty());
    }
}
