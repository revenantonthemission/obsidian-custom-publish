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
//! # Math is read three times
//!
//! Readers do not agree on `$`, and what Obsidian does is not written down.
//! The parser here follows a strict rule: no space just inside the `$`
//! signs, the first `$` after the opening one closes the math, and math only
//! inside a paragraph. Other readers, and Obsidian as far as its help pages
//! say, also take a line that starts with `$$` as the start of a block of
//! math that runs to the next such line whatever lies between, and some pair
//! any two runs of `$` of the same length. One reading turns the other's
//! code into math or into plain text: a fence line inside a `$$` block opens
//! no code block, and ``$5 and `code` and $10`` is one piece of math to a
//! reader that pairs any two `$`.
//!
//! So a text that holds a `$` is read again, the loose way (`loose_reading`)
//! and the way it is read for the site (`math.rs`, which adds the rule for
//! amounts of money and reads blocks). Each block and span says whether
//! every reading sees it (`agreed`), and code that only the loose reading
//! sees is listed (`loose_only`). A pass that must not be wrong about code,
//! the removal of hidden text above all, trusts only what all of them see.
//!
//! The passes that rewrite a note (`CodeMask`) and the site follow one
//! reading, the one of `math.rs`: `math::for_the_site` writes every formula
//! in the one form the site's renderer takes for math.
//!
//! # Other places where readers part ways
//!
//! - A fence followed by a tab closes its block (CommonMark 0.31). The parser
//!   here lets only spaces follow, so such tabs are given to it as spaces
//!   (`fence_tabs_as_spaces`).
//! - Which backticks pair up depends on where a paragraph starts. The site's
//!   renderer lets a table start in the middle of a paragraph and ends a
//!   list item's paragraph at a line that holds only an HTML tag; the parser
//!   here does neither. A code span is therefore the same for both only when
//!   its line gives that span on its own (`evident_on_its_line`).

use std::borrow::Cow;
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

/// The extensions every reading of a note body in the preprocessor runs
/// with (see the top of this file), so that all of them see the same blocks.
pub(crate) fn parser_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_MATH);
    options.insert(Options::ENABLE_WIKILINKS);
    options
}

/// Find the code in `text`, which is a note body or a part of one (no
/// frontmatter).
pub fn code_map(text: &str) -> CodeMap {
    let options = parser_options();

    let mut map = CodeMap::default();
    let mut open_block: Option<CodeBlock> = None;
    // Images and wikilinks that are open, innermost last.
    let mut captions: Vec<bool> = Vec::new();

    // Same length as `text`: every range below is a range of `text`.
    let parsed = fence_tabs_as_spaces(text);
    for (event, range) in Parser::new_ext(&parsed, options).into_offset_iter() {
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
        compare_with_the_reading_for_the_site(text, &mut map);
    }
    map
}

/// `text` with every tab that follows a code fence to the end of its line
/// turned into a space.
///
/// A closing fence "may be followed only by spaces or tabs" (CommonMark
/// 0.31), and the site's renderer reads it so. The parser here accepts spaces
/// only: after a fence that ends in a tab it would read on to the end of the
/// note as code, and a comment below the block would be kept as code that the
/// site then shows as text. The result has the length of `text`, so a
/// position in one is the same position in the other. Nothing else changes
/// for the parser: white space after an opening fence was never part of its
/// words, and inside a block the line is code either way.
pub(crate) fn fence_tabs_as_spaces(text: &str) -> Cow<'_, str> {
    if !text.contains('\t') {
        return Cow::Borrowed(text);
    }
    let bytes = text.as_bytes();
    let mut changed: Option<Vec<u8>> = None;
    let mut line_start = 0;
    while line_start < bytes.len() {
        // A line ends at `\n`, at `\r\n` or at a `\r` alone.
        let line_end = bytes[line_start..]
            .iter()
            .position(|byte| matches!(byte, b'\n' | b'\r'))
            .map_or(bytes.len(), |offset| line_start + offset);
        let line = &bytes[line_start..line_end];
        let kept = line.len()
            - line
                .iter()
                .rev()
                .take_while(|byte| matches!(byte, b' ' | b'\t'))
                .count();
        if line[kept..].contains(&b'\t') && is_fence_alone(&line[..kept]) {
            let all = changed.get_or_insert_with(|| bytes.to_vec());
            for byte in &mut all[line_start + kept..line_end] {
                *byte = b' ';
            }
        }
        line_start = line_end + 1;
    }
    match changed {
        // Only ASCII tabs became ASCII spaces.
        Some(all) => Cow::Owned(String::from_utf8(all).expect("still UTF-8")),
        None => Cow::Borrowed(text),
    }
}

/// `line` is a run of three or more backticks or tildes, with nothing before
/// it but white space and quote markers.
fn is_fence_alone(line: &[u8]) -> bool {
    let lead = line
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t' | b'>'))
        .count();
    let run = &line[lead..];
    run.len() >= 3 && matches!(run[0], b'`' | b'~') && run.iter().all(|byte| *byte == run[0])
}

/// Whether the code span at `span`, which lies on one line of `text`, is the
/// same span when that line is read without the lines around it, and when it
/// is read as a row of a table.
///
/// Which backticks pair up depends on where the paragraph starts and on
/// whether a `|` ends a table cell, and readers do not agree on either. The
/// site's renderer lets a table start in the middle of a paragraph, so the
/// line above a row of dashes is cut into cells there, while the parser here
/// reads on in one paragraph. It also ends the paragraph of a list item or a
/// quote at a line that holds only an HTML tag. A span that survives both
/// ways of reading its line is code to every reader that reads the line as
/// text at all.
pub(crate) fn evident_on_its_line(text: &str, span: &Range<usize>) -> bool {
    let line_start = text[..span.start].rfind('\n').map_or(0, |at| at + 1);
    let line_end = text[span.end..]
        .find('\n')
        .map_or(text.len(), |at| span.end + at);
    let line = line_start..line_start + text[line_start..line_end].trim_end_matches('\r').len();

    if !is_span_alone(text, &line, span) {
        return false;
    }
    if !near_a_row_of_dashes(text, &line) {
        return true;
    }
    // A backslash keeps a `|` from ending a cell. Readers differ on a `|`
    // after two backslashes, so both ways of counting must give the span.
    [false, true].into_iter().all(|count_pairs| {
        let cell = cell_around(text, &line, span.start, count_pairs);
        is_span_alone(text, &cell, span)
    })
}

/// Whether `piece`, read as a text of its own, holds the code span `span`.
fn is_span_alone(text: &str, piece: &Range<usize>, span: &Range<usize>) -> bool {
    if span.start < piece.start || piece.end < span.end {
        return false;
    }
    // Leading white space would make the piece an indented code block.
    let content = text[piece.clone()].trim_start_matches([' ', '\t']);
    let start = piece.end - content.len();
    if span.start < start {
        return false;
    }
    let wanted = span.start - start..span.end - start;
    code_map(content)
        .spans
        .iter()
        .any(|found| found.range == wanted && found.agreed && !found.in_caption)
}

/// Whether the lines around `line`, up to the nearest blank line on each
/// side, hold a line made of dashes, colons and bars only: the row under the
/// head of a table, or what one reader may take for it.
fn near_a_row_of_dashes(text: &str, line: &Range<usize>) -> bool {
    let is_blank = |candidate: &str| candidate.trim_matches([' ', '\t', '>', '\r']).is_empty();
    let is_dashes = |candidate: &str| {
        let row = candidate.trim_matches([' ', '\t', '>', '\r']);
        row.contains('-')
            && row
                .chars()
                .all(|ch| matches!(ch, '-' | ':' | '|' | ' ' | '\t'))
    };
    let before = text[..line.start].lines().rev();
    let after = text[line.end..].lines().skip(1);
    before
        .take_while(|candidate| !is_blank(candidate))
        .any(is_dashes)
        || after
            .take_while(|candidate| !is_blank(candidate))
            .any(is_dashes)
}

/// The table cell of `line` that holds the byte at `at`: the stretch between
/// the nearest `|` on each side that no backslash turns into text. With
/// `count_pairs`, two backslashes before a `|` cancel out and the `|` ends a
/// cell; without it, any backslash before a `|` keeps it text.
fn cell_around(text: &str, line: &Range<usize>, at: usize, count_pairs: bool) -> Range<usize> {
    let bytes = text.as_bytes();
    let ends_cell = |bar: usize| {
        let backslashes = bytes[line.start..bar]
            .iter()
            .rev()
            .take_while(|byte| **byte == b'\\')
            .count();
        if count_pairs {
            backslashes % 2 == 0
        } else {
            backslashes == 0
        }
    };
    let bars = || (line.start..line.end).filter(|index| bytes[*index] == b'|' && ends_cell(*index));
    let start = bars()
        .take_while(|bar| *bar < at)
        .last()
        .map_or(line.start, |bar| bar + 1);
    let end = bars().find(|bar| *bar >= at).unwrap_or(line.end);
    start..end
}

/// The marks around the number of a piece of code that a [`CodeMask`] took
/// out of a text. Noncharacters: no text a person wrote holds them, and to
/// Markdown and to every pattern in the preprocessor they are plain
/// characters that match nothing.
pub(crate) const MASK_OPEN: char = '\u{FDD0}';
pub(crate) const MASK_CLOSE: char = '\u{FDD1}';

/// Code and math taken out of a text while passes that know neither run
/// over it.
///
/// The passes of `transform.rs` find Obsidian syntax with patterns, line by
/// line. Run over a note as written they find it inside code and inside
/// math too: a link in a code block becomes an `<a>` tag, which the reader
/// then sees as text, and `$a == b$ and $c == d$` gets a highlight from one
/// formula into the next. So code and math leave first (`hide`), each piece
/// replaced by a mark that no pattern matches, and come back when the passes
/// are done (`restore`).
///
/// What leaves: the lines of every code block, fenced or indented; every
/// code span outside a caption (`CodeSpan::in_caption`); the lines between
/// the `$$` lines of a block of math, and the math that shares a line with
/// one of those `$$`; every span of math outside a caption, with its `$`
/// signs. What stays: the fence lines and the `$$` of a block, because a
/// pass reads the language from a fence, and the quote markers and the
/// indentation in front of a line, because a pass tells a quote, a callout
/// or a list item by them. Every line gets a mark of its own, so the text
/// keeps its lines.
///
/// One mask can hide several texts, the note and the notes it embeds, and
/// restores all of them at once.
///
/// Where code and math are is the reading of `math.rs`: what the site will
/// read once `math::for_the_site` has gone over the finished text. It is not
/// `code_map`, which answers a different question for the removal of hidden
/// text: what is code to every reader of the note as it is written.
#[derive(Debug, Default)]
pub struct CodeMask {
    pieces: Vec<String>,
}

impl CodeMask {
    /// Take the code and the math out of `text`, a note body or a part of
    /// one. A mark character that `text` already holds is dropped first, so
    /// every mark in the result is one that this mask wrote.
    pub fn hide(&mut self, text: &str) -> String {
        let text = without_marks(text);
        let reading = crate::math::reading(&text);

        let mut pieces = reading.code;
        pieces.extend(reading.math);
        pieces.sort_by_key(|piece| piece.start);

        let mut hidden = String::with_capacity(text.len());
        let mut at = 0;
        for piece in pieces {
            // Code and math do not overlap. A piece that starts inside the
            // one before it stays in the text.
            if piece.start < at {
                continue;
            }
            hidden.push_str(&text[at..piece.start]);
            hidden.push(MASK_OPEN);
            hidden.push_str(&self.pieces.len().to_string());
            hidden.push(MASK_CLOSE);
            self.pieces.push(text[piece.clone()].to_string());
            at = piece.end;
        }
        hidden.push_str(&text[at..]);
        hidden
    }

    /// Keep `piece` out of the passes to come: the mark that stands for it.
    /// `restore` writes `piece` where the mark stands, as it is given here.
    /// A pass that writes text of its own uses this for the parts that no
    /// later pass may read: `piece` holds no mark.
    pub fn keep(&mut self, piece: String) -> String {
        let mark = format!("{MASK_OPEN}{}{MASK_CLOSE}", self.pieces.len());
        self.pieces.push(piece);
        mark
    }

    /// Put the code and the math back. A mark that a pass copied comes back
    /// in every copy. A mark character that is not part of a mark of this mask is
    /// dropped.
    pub fn restore(&self, text: &str) -> String {
        let mut restored = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(open) = rest.find([MASK_OPEN, MASK_CLOSE]) {
            restored.push_str(&rest[..open]);
            let mark = rest[open..].chars().next().unwrap_or(MASK_OPEN);
            rest = &rest[open + mark.len_utf8()..];
            if mark == MASK_CLOSE {
                continue;
            }
            let piece = rest.find(MASK_CLOSE).and_then(|close| {
                let number = &rest[..close];
                if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
                    return None;
                }
                let piece = self.pieces.get(number.parse::<usize>().ok()?)?;
                Some((piece, close))
            });
            if let Some((piece, close)) = piece {
                restored.push_str(piece);
                rest = &rest[close + MASK_CLOSE.len_utf8()..];
            }
        }
        restored.push_str(rest);
        restored
    }
}

/// `text` without the characters a mask writes its marks with.
fn without_marks(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains([MASK_OPEN, MASK_CLOSE]) {
        text.replace([MASK_OPEN, MASK_CLOSE], "").into()
    } else {
        text.into()
    }
}

/// Split a stretch of code into one piece per line, line ends left out.
///
/// A code span that runs over lines sits in a paragraph. Each of its lines
/// after the first may start with the indentation and the quote markers of
/// the paragraph's container, which are not code and stay outside the piece.
/// The lines of a code block need no such care: the parser reports them
/// without what belongs to the container.
pub(crate) fn line_pieces(
    text: &str,
    range: Range<usize>,
    span: bool,
    pieces: &mut Vec<Range<usize>>,
) {
    let mut start = range.start;
    for (index, line) in text[range].split_inclusive('\n').enumerate() {
        let code = line.trim_end_matches(['\n', '\r']);
        let lead = if span && index > 0 {
            code.len() - code.trim_start_matches([' ', '\t', '>']).len()
        } else {
            0
        };
        if lead < code.len() {
            pieces.push(start + lead..start + code.len());
        }
        start += line.len();
    }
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

/// Read `text` as it is read for the site (`math::reading`) and take the
/// agreement away from the code which that reading sees as math or as plain
/// text.
///
/// The strict reading and the loose one each pair the `$` signs from the
/// first one on. That reading gives up a `$` that a digit follows and pairs
/// the rest anew, so it can see math where the other two see a code span:
/// in ``$a$1 `x` b$`` the math is ``$1 `x` b$``.
fn compare_with_the_reading_for_the_site(text: &str, map: &mut CodeMap) {
    let reading = crate::math::reading(text);
    let is_code = |pieces: &[Range<usize>]| {
        pieces.iter().all(|piece| {
            reading
                .code
                .binary_search_by_key(&piece.start, |code| code.start)
                .is_ok()
        })
    };
    let mut pieces = Vec::new();
    for block in map.blocks.iter_mut().filter(|block| block.fenced) {
        pieces.clear();
        for lines in &block.text {
            line_pieces(text, lines.clone(), false, &mut pieces);
        }
        block.agreed &= is_code(&pieces);
    }
    for span in map.spans.iter_mut().filter(|span| !span.in_caption) {
        pieces.clear();
        line_pieces(text, span.range.clone(), true, &mut pieces);
        span.agreed &= is_code(&pieces);
    }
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
pub(crate) const GUARD: char = '\u{FDD2}';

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
                // Tildes right after the `$$` are words on its line. Run
                // together with the fence they would make a longer fence,
                // one that also closes a block.
                if line[end..].starts_with('~') {
                    rewritten.push(GUARD);
                }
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
    // A block of math also closes on `$$` followed by a tab.
    let rewritten = fence_tabs_as_spaces(&rewritten);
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
pub(crate) fn flow_start(line: &str) -> usize {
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
pub(crate) fn longest_run(text: &str, marker: u8) -> usize {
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
pub(crate) fn line_of(starts: &[usize], at: usize) -> usize {
    starts
        .partition_point(|start| *start <= at)
        .saturating_sub(1)
}

/// The last byte of a range that is not empty; its start otherwise.
pub(crate) fn last_byte(range: &Range<usize>) -> usize {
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
    fn code_that_the_reading_for_the_site_takes_for_math() {
        // A digit follows `$a$`, so its first `$` opens nothing, and the
        // second one opens math that holds the backticks. The strict
        // reading and the loose one stop at `$a$` and see a code span.
        assert_eq!(readings("$a$1 `x` b$\n").0, [("`x`", false)]);
        // Without the digit every reading sees the span.
        assert_eq!(readings("$a$ `x` b$\n").0, [("`x`", true)]);
        assert_eq!(readings("$5 and `x`\n").0, [("`x`", true)]);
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

    #[test]
    fn tildes_right_after_a_math_fence_are_words_not_a_longer_fence() {
        // To the site `$$~~~` opens a block of math, as `$$` does, and never
        // closes one. Here the math runs to the end, over the code block.
        let text = "$$\n$$~~~\n\n~~~\ncode\n~~~\n";
        let (seen, _) = readings(text);
        assert_eq!(seen, [("~~~\ncode\n~~~", false)]);
        // A `$$` alone on its line does close it.
        let closed = "$$\nx\n$$\n\n~~~\ncode\n~~~\n";
        assert_eq!(readings(closed).0, [("~~~\ncode\n~~~", true)]);
    }

    // --- A fence followed by a tab ---

    /// Whether `needle` lies in a code block of `text`.
    fn in_a_block(text: &str, needle: &str) -> bool {
        let at = text.find(needle).expect("the needle is in the text");
        code_map(text)
            .blocks
            .iter()
            .any(|block| block.range.contains(&at))
    }

    #[test]
    fn a_fence_followed_by_a_tab_closes_its_block() {
        let backticks = "```\ncode\n```\t\nafter `b`\n";
        assert_eq!(block_text(backticks), ["code\n"]);
        assert_eq!(spans(backticks), ["`b`"]);

        let tildes = "~~~\ncode\n~~~ \t \nafter\n";
        assert_eq!(block_text(tildes), ["code\n"]);
        assert!(!in_a_block(tildes, "after"));

        let quoted = "> ```\n> code\n> ```\t\n> after\n";
        assert_eq!(block_text(quoted), ["code\n"]);
        assert!(!in_a_block(quoted, "after"));

        let in_a_list = "- item\n\n  ```\n  code\n  ```\t\n  after\n";
        assert_eq!(block_text(in_a_list), ["code\n"]);
        assert!(!in_a_block(in_a_list, "after"));

        let crlf = "```\r\ncode\r\n```\t\r\nafter\r\n";
        assert!(in_a_block(crlf, "code"));
        assert!(!in_a_block(crlf, "after"));
    }

    #[test]
    fn a_tab_after_a_fence_changes_nothing_else() {
        // After an opening fence.
        assert_eq!(block_text("```\t\ncode\n```\n"), ["code\n"]);
        // Inside a longer fence the line is code, tab and all.
        assert_eq!(
            block_text("````\n```\t\nstill code\n````\n"),
            ["```\t\nstill code\n"]
        );
        // A fence too short to close stays code as well.
        assert_eq!(block_text("````\ncode\n```\t\n````\n"), ["code\n```\t\n"]);
    }

    #[test]
    fn only_tabs_after_a_fence_are_given_as_spaces() {
        use super::fence_tabs_as_spaces;
        use std::borrow::Cow;

        assert!(matches!(
            fence_tabs_as_spaces("```\ncode\n``` \n"),
            Cow::Borrowed(_)
        ));
        let text = "a\tb\n```\t\n> ~~~ \t\n\t```\t\n- ```\t\n```js\t\ncode\t\n";
        let given = fence_tabs_as_spaces(text);
        assert_eq!(
            given,
            "a\tb\n``` \n> ~~~  \n\t``` \n- ```\t\n```js\t\ncode\t\n"
        );
        assert_eq!(given.len(), text.len());
    }

    #[test]
    fn a_block_of_math_closes_on_dollars_followed_by_a_tab() {
        // Were the tab not read as the site reads it, the math would run on
        // over the code block and the two readings would part.
        let text = "$$\nx\n$$\t\n\n~~~\ncode\n~~~\n";
        assert_eq!(readings(text).0, [("~~~\ncode\n~~~", true)]);
    }

    // --- A code span that its line gives on its own ---

    /// Whether the span that reads `code` in `text` is evident on its line.
    fn evident(text: &str, code: &str) -> bool {
        let map = code_map(text);
        let span = map
            .spans
            .iter()
            .find(|span| &text[span.range.clone()] == code)
            .unwrap_or_else(|| panic!("no span {code:?} in {:?}", spans(text)));
        super::evident_on_its_line(text, &span.range)
    }

    #[test]
    fn a_span_that_needs_no_other_line_is_evident() {
        assert!(evident("a `%%x%%` b\n", "`%%x%%`"));
        assert!(evident("first `one`\nthen `%%x%%` here\nlast\n", "`%%x%%`"));
        assert!(evident("> a `%%x%%` b\n", "`%%x%%`"));
        assert!(evident("- item\n    more `%%x%%` here\n", "`%%x%%`"));
        assert!(evident("## Use `%%x%%` now\n", "`%%x%%`"));
    }

    #[test]
    fn a_span_that_a_backtick_on_the_line_above_makes_is_not_evident() {
        // The first two backticks pair over the line break. Without the line
        // above, the second and the third pair, and `%%c%%` is plain text.
        let text = "x `y\nA ` b `%%c%%` z\n";
        assert_eq!(spans(text), ["`y\nA `", "`%%c%%`"]);
        assert!(!evident(text, "`%%c%%`"));
    }

    #[test]
    fn a_span_that_a_table_would_cut_is_not_evident() {
        // The site starts a table at the second line and cuts it at the bar.
        // The parser here reads on in one paragraph.
        let text = "intro\na ``|%%x%%`` b\n| - | - |\n";
        assert_eq!(spans(text), ["``|%%x%%``"]);
        assert!(!evident(text, "``|%%x%%``"));
        // Far from any row of dashes a bar is a bar.
        assert!(evident(
            "intro\na ``|%%x%%`` b\n\n| - | - |\n",
            "``|%%x%%``"
        ));
    }

    #[test]
    fn a_span_inside_one_table_cell_is_evident() {
        let text = "| `%%a%%` | b |\n| - | - |\n| c | `%%d%%` |\n";
        assert!(evident(text, "`%%a%%`"));
        assert!(evident(text, "`%%d%%`"));
    }

    #[test]
    fn a_cell_ends_at_a_bar_that_no_backslash_turns_into_text() {
        use super::cell_around;

        let line = "a | b \\| c \\\\| d | e";
        let cell = |at_text: &str, count_pairs: bool| {
            let at = line.find(at_text).unwrap();
            &line[cell_around(line, &(0..line.len()), at, count_pairs)]
        };
        assert_eq!(cell("a", false), "a ");
        // One backslash keeps the bar by either count.
        assert_eq!(cell("b", false), " b \\| c \\\\| d ");
        assert_eq!(cell("b", true), " b \\| c \\\\");
        // Two backslashes cancel out for a reader that counts them.
        assert_eq!(cell("d", true), " d ");
        assert_eq!(cell("e", false), " e");
    }
}

#[cfg(test)]
mod mask_tests {
    use proptest::prelude::*;

    use super::{CodeMask, MASK_CLOSE, MASK_OPEN};

    /// A text with its marks shown as `<n>`.
    fn show(text: &str) -> String {
        text.replace(MASK_OPEN, "<").replace(MASK_CLOSE, ">")
    }

    /// `text` with its code out.
    fn hidden(text: &str) -> String {
        show(&CodeMask::default().hide(text))
    }

    #[test]
    fn text_without_code_stays_as_it_is() {
        let text = "plain [[link]] and ==mark==\n\n> [!note] title\n> body ^id\n";
        assert_eq!(hidden(text), text);
        assert_eq!(hidden(""), "");
    }

    #[test]
    fn a_code_block_gives_up_its_lines_and_keeps_its_fences() {
        assert_eq!(
            hidden("```JS\n[[a]]\n\n  ==b==\n```\nafter [[c]]\n"),
            "```JS\n<0>\n\n<1>\n```\nafter [[c]]\n"
        );
        assert_eq!(hidden("~~~md\n> [!note] x\n~~~\n"), "~~~md\n<0>\n~~~\n");
        // A longer fence holds a shorter one as code.
        assert_eq!(
            hidden("````md\n```js\n[[a]]\n```\n````\n"),
            "````md\n<0>\n<1>\n<2>\n````\n"
        );
        // Left open, the block runs to the end of the text.
        assert_eq!(hidden("text\n\n```\n[[a]]\n"), "text\n\n```\n<0>\n");
    }

    #[test]
    fn code_in_a_quote_or_a_list_item_keeps_what_stands_before_it() {
        assert_eq!(
            hidden("> ```\n> [[a]]\n>\n>   b\n> ```\n"),
            "> ```\n> <0>\n>\n> <1>\n> ```\n"
        );
        assert_eq!(
            hidden("- item\n\n  ```\n  [[a]]\n  ```\n"),
            "- item\n\n  ```\n  <0>\n  ```\n"
        );
    }

    #[test]
    fn an_indented_code_block_gives_up_its_lines() {
        assert_eq!(
            hidden("para\n\n    [[a]]\n\n    b\n      c\n\nafter\n"),
            "para\n\n    <0>\n\n    <1>\n    <2>\n\nafter\n"
        );
    }

    #[test]
    fn a_code_span_leaves_in_one_piece_for_each_of_its_lines() {
        assert_eq!(hidden("see `[[a]]` and ``b ` c``\n"), "see <0> and <1>\n");
        // Over two lines, in a quote and in a list item: the quote marker
        // and the indentation of the second line stay.
        assert_eq!(hidden("> a `b\n> c` d\n"), "> a <0>\n> <1> d\n");
        assert_eq!(hidden("- a `b\n  c` d\n"), "- a <0>\n  <1> d\n");
        assert_eq!(hidden("> - a `b\n>   c` d\n"), "> - a <0>\n>   <1> d\n");
    }

    #[test]
    fn a_code_span_in_a_caption_stays() {
        let text = "[[Note|the `foo` fn]] and ![a `b`](c.png)\n\n![[img.png|Figure `x`]]\n";
        assert_eq!(hidden(text), text);
    }

    #[test]
    fn line_ends_of_either_kind_stay() {
        assert_eq!(
            hidden("```\r\na\r\nb\r\n```\r\nc `d`\r\n"),
            "```\r\n<0>\r\n<1>\r\n```\r\nc <2>\r\n"
        );
    }

    #[test]
    fn restore_puts_the_code_back() {
        for text in [
            "```JS\n[[a]]\n\n  ==b==\n```\nafter [[c]]\n",
            "> ```\n> [[a]]\n>\n>   b\n> ```\n",
            "para\n\n    [[a]]\n\n    b\n      c\n\nafter\n",
            "> - a `b\n>   c` d\n",
            "```\r\na\r\nb\r\n```\r\nc `d`\r\n",
            "no code at all\n",
        ] {
            let mut mask = CodeMask::default();
            let hidden = mask.hide(text);
            assert_eq!(mask.restore(&hidden), text);
        }
    }

    #[test]
    fn one_mask_holds_several_texts() {
        let mut mask = CodeMask::default();
        let first = mask.hide("a `x` b\n");
        let second = mask.hide("c `y` d\n");
        assert_eq!(show(&first), "a <0> b\n");
        assert_eq!(show(&second), "c <1> d\n");
        assert_eq!(
            mask.restore(&format!("{second}{first}")),
            "c `y` d\na `x` b\n"
        );
    }

    #[test]
    fn a_copied_mark_comes_back_in_every_copy() {
        let mut mask = CodeMask::default();
        let hidden = mask.hide("`x`");
        assert_eq!(
            mask.restore(&format!("{hidden} and {hidden}")),
            "`x` and `x`"
        );
    }

    #[test]
    fn a_text_cannot_name_code_that_it_does_not_hold() {
        // The note spells out a mark for piece 0. The characters are dropped
        // when the text is read, so nothing comes back in their place.
        let mut mask = CodeMask::default();
        let text = format!("`secret` and {MASK_OPEN}0{MASK_CLOSE} here\n");
        let hidden = mask.hide(&text);
        assert_eq!(show(&hidden), "<0> and 0 here\n");
        assert_eq!(mask.restore(&hidden), "`secret` and 0 here\n");
    }

    #[test]
    fn restore_drops_a_mark_that_the_mask_did_not_write() {
        let mut mask = CodeMask::default();
        mask.hide("`x`");
        let stray = format!(
            "a {MASK_OPEN}7{MASK_CLOSE} b {MASK_OPEN}x{MASK_CLOSE} c {MASK_OPEN} d {MASK_CLOSE} e"
        );
        assert_eq!(mask.restore(&stray), "a 7 b x c  d  e");
    }

    /// Pieces that make code, containers and the syntax the passes look for,
    /// in any order.
    fn anything() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            prop_oneof![
                3 => Just("`"),
                1 => Just("``"),
                2 => Just("```"),
                1 => Just("~~~"),
                4 => Just("\n"),
                1 => Just("\r\n"),
                1 => Just("> "),
                1 => Just("- "),
                1 => Just("    "),
                1 => Just("\t"),
                1 => Just("|"),
                1 => Just("| - | - |"),
                1 => Just("\\"),
                1 => Just("# "),
                1 => Just("$"),
                1 => Just("$$"),
                1 => Just("[["),
                1 => Just("]]"),
                1 => Just("![["),
                1 => Just("=="),
                1 => Just(" ^id"),
                1 => Just("<div>"),
                1 => Just("\u{FDD0}"),
                1 => Just("\u{FDD1}"),
                1 => Just("0"),
                3 => Just("a"),
                2 => Just(" "),
                1 => Just("글"),
            ],
            0..48,
        )
        .prop_map(|pieces| pieces.concat())
    }

    proptest! {
        /// Whatever the text: hiding keeps its lines, and restoring gives it
        /// back, less the mark characters it had no business holding.
        #[test]
        fn any_text_comes_back(text in anything()) {
            let mut mask = CodeMask::default();
            let hidden = mask.hide(&text);
            prop_assert_eq!(hidden.matches('\n').count(), text.matches('\n').count());
            prop_assert_eq!(mask.restore(&hidden), text.replace([MASK_OPEN, MASK_CLOSE], ""));
        }
    }
}
