//! Where a note's text is math.
//!
//! Obsidian sets what stands between `$` signs as math, and so does the site.
//! Left to themselves they do not agree on which `$` signs those are, and the
//! passes of `transform.rs` do not know math at all:
//!
//! - A renderer that pairs any two `$` sets `($5) and ($6)` and
//!   `$5 이고 $3` as formulas. Obsidian leaves an amount of money alone.
//! - A pass that reads `[[0, 1]]` as a link or `==` as a highlight rewrites
//!   the inside of a formula.
//!
//! So the preprocessor decides once where the math is, and the site reads no
//! `$` on its own:
//!
//! 1. [`reading`] finds the math and the code of a text.
//! 2. `CodeMask::hide` takes both out while the passes run, so no pass
//!    changes a formula.
//! 3. [`for_the_site`] runs last, over the finished text, and writes every
//!    formula between `$$`. The site's renderer takes only `$$…$$` for math
//!    (`singleDollarTextMath: false` in `site/src/lib/render.ts`). A single
//!    `$` is a character there whatever stands around it: an amount of
//!    money, an address, a shell variable. Display math that shares its line
//!    with words is written between `$$$`, and the site sets such a formula
//!    apart from the words (`site/src/lib/math-apart.ts`).
//!
//! # What is math
//!
//! **A block.** A line that starts with `$$` and holds no other `$` opens a
//! block. The next line that holds only `$$`, of at least that many signs,
//! closes it, and so does the end of the quote or list item the block stands
//! in. Anything stands in a block, blank lines too. This is how Obsidian's
//! help writes a block.
//!
//! Math may share a line with the `$$`. Words after the `$$` that opens a
//! block are the start of its math. And when the first line after it that
//! holds a `$` holds only a `$$` at its end, that line closes the block, and
//! what stands before its `$$` is the end of the math:
//!
//! ```text
//! $$\begin{aligned}
//! a &= b
//! \end{aligned}$$
//! ```
//!
//! Three things about that rule:
//!
//! - A `$` inside braces is not looked at on any of these lines, so the math
//!   may hold `\text{if $x > 0$}`.
//! - Any other `$` on a line between the two ends the search: the block is
//!   then closed by nothing and runs on like one that was left open. The
//!   description of Obsidian's parser lets such a block end at the next
//!   line that ends with `$$`. Math holds a `$` of its own only inside
//!   braces or after a backslash, so only text that was not meant as math
//!   is read differently here.
//! - A line that holds only `$$` behind the marker of a list item, of a
//!   footnote or of a quote that the block does not stand in is the `$$`
//!   line of that item, footnote or quote. It ends no block opened before
//!   it.
//!
//! A `$$` line with nothing after it, up to the end of what it stands in,
//! opens nothing. Its `$$` are two characters.
//!
//! A rule posted on Obsidian's forum names only two forms of a block, `$$`
//! on lines of their own and `$$x$$` on a line of its own. Notes are written
//! in the form above all the same, and a description of Obsidian's parser
//! says that it takes that form for a block.
//!
//! **Inside a paragraph.** `$…$` and `$$…$$`, as the CommonMark parser used
//! for code reads them (`code.rs`):
//!
//! - no white space after the opening `$` and none before the closing one;
//! - the first `$` after the opening one closes the math, or nothing does;
//! - a backslash before a `$` makes it a character;
//! - math stays inside its paragraph or table cell, and of code and math the
//!   one that starts first holds the other.
//!
//! Four rules are laid over the parser's:
//!
//! - **A digit after the closing `$` means it closes nothing**, so `$5~$10`
//!   and `**$5** and **$6**` are amounts of money. This is Pandoc's rule,
//!   and the description of Obsidian's parser gives the same one. The
//!   opening `$` is then a character, and reading goes on from the next one.
//! - **Braces do not matter.** The parser skips a `$` inside `{…}`; neither
//!   Obsidian nor the site's renderer does.
//! - **An address written out in the text holds no math.** The site's
//!   renderer makes `https://example.com/$a/$b` a link as far as it runs, so
//!   a `$` in it opens nothing: of an address and math, too, the one that
//!   starts first holds the other.
//! - **A single `$` between two `$$` is part of their math.**
//!   `$$a \text{ if $b$ } c$$` is one formula. Left to itself the parser
//!   pairs the two single `$` first and leaves each `$$` as text.
//!
//! Obsidian's help states none of this, and none of it was checked in the
//! app. `docs/authoring/obsidian-syntax.md` says what each rule rests on.
//!
//! # How the reading is done
//!
//! The parser has no mode for any of the above, so it reads a copy of the
//! text ([`Copy`]) in which
//!
//! - each `$$` line that can open or close a block is a fence of tildes,
//!   longer than any in the text, so that a block of math behaves like a
//!   fenced block: it holds anything and ends with its container;
//! - a line that closes a block after words is such a fence too, without
//!   its words;
//! - braces are another character;
//! - a `$` that a round found to open nothing is another character, and so
//!   is each single `$` between two `$$` that are display math when no
//!   single `$` counts ([`display_alone`], one more parse of its own).
//!
//! One parse gives a reading. Five findings ask for another round. Of the
//! first three, only the one that stands first in the text is acted on: what
//! follows a line that was read wrongly is read anew, and a finding there may
//! go away with it.
//!
//! - A `$$` line closed a code block fenced with tildes. It is a line of
//!   that code, and stays `$$` in the next copy.
//! - A `$$` line opened a block that holds nothing and that nothing closes.
//!   It stays `$$` in the next copy too.
//! - Two lines that were to open and close one block, with math beside
//!   their `$$`, did not: the parser saw no block that starts at the one and
//!   is closed by the other. Where the opening line itself closed an earlier
//!   block, the other line closes nothing and is text in the next copy.
//!   Where the opening line is no fence to the parser at all, because it
//!   stands in code or in raw HTML, only that line stays as it is written,
//!   and the other is read anew. Otherwise both lines stay as they are
//!   written, and the parser reads the math as part of their paragraph. That
//!   is how a line is read that goes on a quote, a list item or a footnote
//!   without its marker or its indentation.
//! - Display math of the parse without single `$` is none in the real one:
//!   two formulas touch there (`$a$$b$`), or code that a formula frees holds
//!   the `$$`. Its single `$` are read like any other from then on.
//! - A span of math is followed by a digit, or opens inside an address. Its
//!   opening `$` is a character in the next copy. Only the first such span
//!   of each stretch of text is taken in a round, because what follows it
//!   may pair up anew.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd};
use regex::Regex;

use crate::code::{
    GUARD, fence_tabs_as_spaces, flow_start, last_byte, line_of, line_pieces, longest_run,
    parser_options,
};

/// One stretch of math inside a paragraph, its `$` signs included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MathSpan {
    pub range: Range<usize>,
    /// Written with `$$`.
    pub display: bool,
    /// The span stands in the text of a paragraph or of a list item itself:
    /// not in a heading or a table cell, not inside emphasis or a link.
    pub in_paragraph_text: bool,
    /// Inside the text of an image or of a wikilink (`CodeSpan::in_caption`).
    pub in_caption: bool,
    /// Inside the text of a link that finds its definition by that text
    /// (`[text]`, `[text][]`).
    pub in_label: bool,
}

/// Math on the line that opens or closes its block: `$$ words` or
/// `words$$`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BesideFence {
    /// The words, without the white space around them.
    pub words: Range<usize>,
    /// The `$$` of the line: before the words where the line opens the
    /// block, after them where it closes it.
    pub signs: Range<usize>,
}

/// Where a text is code, where it is math, and which `$` are neither.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Code, one piece for each line, sorted: the lines of code blocks
    /// without their fences, and the code spans outside captions.
    pub code: Vec<Range<usize>>,
    /// Math, one piece for each line, sorted: the lines between the `$$`
    /// lines of a block, and the spans outside captions.
    pub math: Vec<Range<usize>>,
    /// Every span of math, in order.
    pub spans: Vec<MathSpan>,
    /// The math that shares a line with the `$$` of its block, in order.
    pub beside_fences: Vec<BesideFence>,
    /// Every `$` that is a character of the running text and can take a
    /// backslash, in order: not math, not code, not inside a tag, a link's
    /// address or an address written out in the text. One that a backslash
    /// already escapes is among them.
    pub plain_dollars: Vec<usize>,
}

/// How many times a text is read before the rest is settled without
/// reading again. A text that needs more has that many amounts of money in
/// one paragraph.
const ROUNDS: usize = 256;

/// What the rounds so far found (see "How the reading is done").
#[derive(Default)]
struct Found {
    /// Lines whose `$$` is no fence and stays as it is written: a line of a
    /// code block fenced with tildes, a line that closes no block, a line
    /// that opens a block with nothing in it, the lines of math that the
    /// parser reads as part of a paragraph.
    as_written: BTreeSet<usize>,
    /// `$` signs that open nothing.
    open_nothing: BTreeSet<usize>,
    /// Where a `$$` stands that opens no display math, though it would if
    /// no single `$` were math: two formulas touch there (`$a$$b$`), or
    /// code that a formula frees holds it.
    no_display: BTreeSet<usize>,
}

/// Read `text`, a note body or a part of one (no frontmatter).
pub(crate) fn reading(text: &str) -> Reading {
    settled(text).0
}

/// A block of the top level of a text: not inside a quote, a list item or
/// a footnote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopBlock {
    /// Its lines, by their index in the text.
    pub lines: Range<usize>,
    /// The block is a paragraph.
    pub paragraph: bool,
}

/// The blocks of the top level of `text`, in order, as the parse saw them
/// that settled the reading.
///
/// A block of math is one block here, with the blank lines it holds, and it
/// ends where the reading says it ends. A parser that reads the text as it
/// is written ends the paragraph of a `$$` at the first blank line. So
/// whoever needs to know which lines a block is asks here.
pub(crate) fn top_level_blocks(text: &str) -> Vec<TopBlock> {
    let (_, copy) = settled(text);
    // Same length as the copy.
    let parsed = fence_tabs_as_spaces(&copy.text);
    let lines_of = |range: &Range<usize>| {
        line_of(&copy.starts, range.start)..line_of(&copy.starts, last_byte(range)) + 1
    };
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    for (event, range) in Parser::new_ext(&parsed, parser_options()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    blocks.push(TopBlock {
                        lines: lines_of(&range),
                        paragraph: matches!(tag, Tag::Paragraph),
                    });
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            // A rule has no start and no end.
            Event::Rule if depth == 0 => blocks.push(TopBlock {
                lines: lines_of(&range),
                paragraph: false,
            }),
            _ => {}
        }
    }
    blocks
}

/// The reading of `text`, and the copy that the last parse read.
fn settled(text: &str) -> (Reading, Copy) {
    let mut found = Found::default();
    let mut rounds = 0;
    loop {
        rounds += 1;
        let display = display_alone(text, &found);
        let copy = Copy::of(text, &found, Singles::Inside(&display));
        let mut round = read_once(text, &copy);
        let again = rounds < ROUNDS;

        // Of the findings about `$$` lines only the one that comes first in
        // the text: what follows a line that was read wrongly is read anew,
        // and a finding there may go away with it.
        let no_fence = [round.fence_in_code, round.opens_nothing]
            .into_iter()
            .flatten()
            .min()
            .filter(|_| again);
        let not_a_block = copy
            .pair_not_read_as_a_block(&round.blocks)
            .filter(|_| again);
        match (no_fence, not_a_block) {
            (Some(line), Some((opener, _))) if line <= opener => {
                found.as_written.insert(line);
                continue;
            }
            (_, Some((_, lines))) => {
                found.as_written.extend(lines);
                continue;
            }
            (Some(line), None) => {
                found.as_written.insert(line);
                continue;
            }
            (None, None) => {}
        }
        // Display math that is none with the single `$` back in play: its
        // own single `$` are read as any other in the next round.
        let spans = &round.reading.spans;
        let not_display = display.iter().find(|range| {
            !spans
                .iter()
                .any(|span| span.display && span.range == **range)
        });
        if let Some(range) = not_display.filter(|_| again) {
            found.no_display.insert(range.start);
            continue;
        }
        if round.not_math.is_empty() {
            return (round.reading, copy);
        }
        if again {
            // The first span of each stretch only: giving up its opening `$`
            // frees its closing one, which may open math with what follows.
            let mut free_from = 0;
            for span in &round.not_math {
                if span.start >= free_from {
                    found.open_nothing.insert(span.start);
                    free_from = next_stretch(text, span.start);
                }
            }
            continue;
        }

        // Past the limit: such a span is not math, and that is all.
        let dropped = std::mem::take(&mut round.not_math);
        let is_dropped = |range: &Range<usize>| {
            dropped
                .binary_search_by_key(&range.start, |span| span.start)
                .is_ok()
        };
        let Reading {
            math,
            spans,
            plain_dollars,
            ..
        } = &mut round.reading;
        for span in spans.iter().filter(|span| is_dropped(&span.range)) {
            let signs = if span.display { 2 } else { 1 };
            plain_dollars.extend(span.range.start..span.range.start + signs);
            plain_dollars.extend(span.range.end - signs..span.range.end);
        }
        plain_dollars.sort_unstable();
        spans.retain(|span| !is_dropped(&span.range));
        math.retain(|piece| {
            !dropped
                .iter()
                .any(|span| span.start <= piece.start && piece.end <= span.end)
        });
        return (round.reading, copy);
    }
}

/// Where the next stretch of text starts after the line that holds `at`: at
/// a blank line, a heading or a list item. Math does not reach across one.
fn next_stretch(text: &str, at: usize) -> usize {
    let Some(mut start) = text[at..].find('\n').map(|offset| at + offset + 1) else {
        return text.len();
    };
    for line in text[start..].split_inclusive('\n') {
        if line.trim_matches([' ', '\t', '>', '\r', '\n']).is_empty() {
            return start;
        }
        // Indented by four or more, or behind a quote marker, the line may
        // go on with the paragraph above.
        let words = line.trim_start_matches(' ');
        if line.len() - words.len() < 4 && (opens_an_item(words) || opens_a_heading(words)) {
            return start;
        }
        start += line.len();
    }
    text.len()
}

/// A list marker with words after it. A marker alone does not end the
/// paragraph above it.
fn opens_an_item(words: &str) -> bool {
    let bytes = words.as_bytes();
    matches!(bytes.first(), Some(b'-' | b'*' | b'+'))
        && matches!(bytes.get(1), Some(b' ' | b'\t'))
        && !words[1..].trim().is_empty()
}

fn opens_a_heading(words: &str) -> bool {
    let signs = words.bytes().take_while(|byte| *byte == b'#').count();
    (1..=6).contains(&signs)
        && matches!(
            words.as_bytes().get(signs),
            None | Some(b' ' | b'\t' | b'\r' | b'\n')
        )
}

/// A line whose `$$` is a fence in the copy.
struct FenceLine {
    line: usize,
    /// The math that shares the line with the `$$`, without the white space
    /// around it: after the `$$` on a line that opens a block, before it on
    /// a line that closes one. Empty on a line that holds only `$$`.
    words: Range<usize>,
    /// Where the `$$` stands in the text.
    signs: Range<usize>,
    /// The `$$` ends the line, after words.
    closes: bool,
}

impl FenceLine {
    /// Words after the `$$` are no way to end a block, and no line that
    /// starts with words opens one.
    fn can_close(&self) -> bool {
        self.closes || self.words.is_empty()
    }
}

/// Which single `$` signs are another character in a copy.
enum Singles<'a> {
    /// Every one, and each `$$` that was found to open no display math.
    /// Only the other `$$` are math in such a copy.
    All,
    /// Those inside these stretches of display math, which are in order.
    Inside(&'a [Range<usize>]),
}

/// Where `$$…$$` stands in `text` when no single `$` is math. A single `$`
/// between two `$$` is part of their math: `$$a \text{ if $b$ }$$` is one
/// formula. Left to itself the parser pairs the two single `$` first.
fn display_alone(text: &str, found: &Found) -> Vec<Range<usize>> {
    if !display_may_hold_a_dollar(text, found) {
        return Vec::new();
    }
    let copy = Copy::of(text, found, Singles::All);
    let parsed = fence_tabs_as_spaces(&copy.text);
    Parser::new_ext(&parsed, parser_options())
        .into_offset_iter()
        .filter(|(event, _)| matches!(event, Event::DisplayMath(_)))
        .map(|(_, range)| copy.range_in_text(&range))
        .collect()
}

/// Whether a single `$` stands anywhere between two `$$` that are not the
/// `$$` lines of blocks. Where none does, there is nothing to look for.
fn display_may_hold_a_dollar(text: &str, found: &Found) -> bool {
    // 0: no `$$` so far. 1: one. 2: a single `$` after it.
    let mut state = 0;
    for (index, line) in text.lines().enumerate() {
        let own = line[flow_start(line)..].trim_end();
        let a_fence = own.len() >= 2 && own.bytes().all(|byte| byte == b'$');
        if a_fence && !found.as_written.contains(&index) {
            continue;
        }
        let mut at = 0;
        while let Some(offset) = line[at..].find('$') {
            let start = at + offset;
            let run = line[start..]
                .bytes()
                .take_while(|byte| *byte == b'$')
                .count();
            match (state, run) {
                (0, 2..) => state = 1,
                (1, 1) => state = 2,
                (2, 2..) => return true,
                _ => {}
            }
            at = start + run;
        }
    }
    false
}

/// The text as the parser is given it (see "How the reading is done").
struct Copy {
    text: String,
    /// Each stretch of the text that became a fence, in order: where the
    /// fence starts in the copy, how long it is there, where the stretch
    /// starts in the text, how long it is there. Everything else has the
    /// length it has in the text.
    fences: Vec<(usize, usize, usize, usize)>,
    /// Where each line of the copy starts.
    starts: Vec<usize>,
    /// The lines whose `$$` became a fence, in order.
    fence_lines: Vec<FenceLine>,
    /// The pairs of lines that are to open and close one block and hold
    /// math beside their `$$`, in order.
    pairs: Vec<(usize, usize)>,
}

/// How many `$` the block has that `line` opens: the line's own text starts
/// with two or more and holds no other, but for those inside braces.
fn opens_a_block(line: &str) -> Option<usize> {
    let rest = &line[flow_start(line)..];
    let signs = rest.bytes().take_while(|byte| *byte == b'$').count();
    (signs >= 2 && dollar_outside_braces(&rest[signs..]).is_none()).then_some(signs)
}

/// The line that ends the math which line `opener` opens with `signs` `$`,
/// and where its `$$` stands in it: the first line after `opener` that holds
/// a `$`, when that `$` starts a run of `signs` and the run is the last
/// thing on its line. A `$` inside braces is not looked at: math may hold
/// `\text{… $x$ …}`.
///
/// Only that first line is asked. A `$$` line that closes a block is asked
/// here as well, as if it opened one, and the next line with a `$` is then
/// the line that opens the next block: it ends nothing, and the search ends
/// with it. A search that went on past it would take the last line of that
/// next block for the end of a block that was never opened.
///
/// A line that holds only `$$` behind the marker of a list item, of a
/// footnote or of a quote that the block does not stand in ends nothing
/// here: it is the `$$` line of that item, footnote or quote.
fn closing_line(
    lines: &[&str],
    opener: usize,
    signs: usize,
    found: &Found,
) -> Option<(usize, usize)> {
    let (index, line, at) = lines
        .iter()
        .enumerate()
        .skip(opener + 1)
        .find_map(|(index, line)| Some((index, line, dollar_outside_braces(line)?)))?;
    let run = line[at..].bytes().take_while(|byte| *byte == b'$').count();
    let behind_a_new_marker =
        flow_start(line) == at && words_start(line, quotes_of(lines[opener])) < at;
    let closes = run == signs
        && line[at + run..].trim().is_empty()
        && !is_escaped(line, at)
        && !behind_a_new_marker
        && !found.as_written.contains(&index);
    closes.then_some((index, at))
}

/// Where the first `$` of `line` stands that no pair of braces of the line
/// holds. A brace after a backslash is a character of the math.
fn dollar_outside_braces(line: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (at, byte) in line.bytes().enumerate() {
        match byte {
            _ if escaped => {}
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'$' if depth == 0 => return Some(at),
            _ => {}
        }
        escaped = byte == b'\\' && !escaped;
    }
    None
}

/// How many quotes the block stands in that `line` opens.
fn quotes_of(line: &str) -> usize {
    line[..flow_start(line)].matches('>').count()
}

/// Where the words of `line` start when it goes on a block that stands
/// inside `quotes` quotes: after that many quote markers at most and the
/// white space around them. A `>` beyond them is math.
fn words_start(line: &str, quotes: usize) -> usize {
    let bytes = line.as_bytes();
    let mut at = 0;
    let mut markers = 0;
    loop {
        while matches!(bytes.get(at), Some(b' ' | b'\t')) {
            at += 1;
        }
        if markers == quotes || bytes.get(at) != Some(&b'>') {
            return at;
        }
        at += 1;
        markers += 1;
    }
}

impl Copy {
    fn of(text: &str, found: &Found, singles: Singles) -> Self {
        let fence = longest_run(text, b'~').max(2) + 1;
        let lines: Vec<&str> = text.split_inclusive('\n').collect();

        // The `$$` lines that can open a block, and how many `$` each has.
        let opens = |index: usize| {
            opens_a_block(lines[index]).filter(|_| !found.as_written.contains(&index))
        };
        let quotes = |index: usize| quotes_of(lines[index]);

        // The lines that close a block after words: the line, the line that
        // opens the block, and where the closing `$$` stands.
        let mut closers: Vec<(usize, usize, usize)> = Vec::new();
        let mut pairs = Vec::new();
        let mut index = 0;
        while index < lines.len() {
            let pair = opens(index).and_then(|signs| {
                let (closer, at) = closing_line(&lines, index, signs, found)?;
                let after = flow_start(lines[index]) + signs;
                let words_after = !lines[index][after..].trim().is_empty();
                let words_before = words_start(lines[closer], quotes(index)) < at;
                // Two lines of `$$` alone need no pairing: each is a fence.
                (words_after || words_before).then_some((closer, at, words_before))
            });
            let Some((closer, at, words_before)) = pair else {
                index += 1;
                continue;
            };
            pairs.push((index, closer));
            if words_before {
                closers.push((closer, index, at));
            }
            // The closing line is not the start of another pair.
            index = closer + 1;
        }

        let mut copy = Copy {
            text: String::with_capacity(text.len() + 64),
            fences: Vec::new(),
            starts: Vec::new(),
            fence_lines: Vec::new(),
            pairs,
        };
        // Whether the `$` at `at` is a character in this copy.
        let bytes = text.as_bytes();
        let a_character = |at: usize| {
            let single = (at == 0 || bytes[at - 1] != b'$') && bytes.get(at + 1) != Some(&b'$');
            match &singles {
                Singles::All => {
                    let opens_none = found.no_display.contains(&at)
                        || at
                            .checked_sub(1)
                            .is_some_and(|before| found.no_display.contains(&before));
                    single || opens_none
                }
                Singles::Inside(display) => {
                    let before = display.partition_point(|range| range.start <= at);
                    single
                        && before
                            .checked_sub(1)
                            .is_some_and(|index| at < display[index].end)
                }
            }
        };
        // Braces and the `$` signs that open nothing become a character
        // that means nothing to the parser and is as long.
        let plain = |copy: &mut String, from: usize, piece: &str| {
            if !piece.contains(['{', '}', '$']) {
                copy.push_str(piece);
                return;
            }
            for (offset, ch) in piece.char_indices() {
                let at = from + offset;
                copy.push(match ch {
                    '{' | '}' => '%',
                    '$' if found.open_nothing.contains(&at) || a_character(at) => '%',
                    other => other,
                });
            }
        };
        // `piece` without the white space around it, as a range of the text.
        let trimmed = |from: usize, piece: &str| {
            let start = from + piece.len() - piece.trim_start().len();
            start..start + piece.trim().len()
        };

        let mut line_start = 0;
        for (index, line) in lines.iter().enumerate() {
            copy.starts.push(copy.text.len());

            let closer = closers
                .binary_search_by_key(&index, |closer| closer.0)
                .ok()
                .map(|place| closers[place]);
            if let Some((_, opener, at)) = closer {
                // `words$$`: a fence where the words start, as long as the
                // one of the line that opens the block.
                let words = words_start(line, quotes(opener));
                let signs = line[at..].bytes().take_while(|byte| *byte == b'$').count();
                copy.text.push_str(&line[..words]);
                let start = copy.text.len();
                copy.text.extend(std::iter::repeat_n('~', fence + signs));
                copy.fences.push((
                    start,
                    copy.text.len() - start,
                    line_start + words,
                    at + signs - words,
                ));
                copy.fence_lines.push(FenceLine {
                    line: index,
                    words: trimmed(line_start + words, &line[words..at]),
                    signs: line_start + at..line_start + at + signs,
                    closes: true,
                });
                copy.text.push_str(&line[at + signs..]);
                line_start += line.len();
                continue;
            }

            let mut from = 0;
            if let Some(signs) = opens(index) {
                let flow = flow_start(line);
                let after = flow + signs;
                plain(&mut copy.text, line_start, &line[..flow]);
                let start = copy.text.len();
                copy.text.extend(std::iter::repeat_n('~', fence + signs));
                // Tildes right after the `$$` are words on its line. Run
                // together with the fence they would make a longer fence.
                if line[after..].starts_with('~') {
                    copy.text.push(GUARD);
                }
                copy.fences
                    .push((start, copy.text.len() - start, line_start + flow, signs));
                copy.fence_lines.push(FenceLine {
                    line: index,
                    words: trimmed(line_start + after, &line[after..]),
                    signs: line_start + flow..line_start + after,
                    closes: false,
                });
                from = after;
            }
            plain(&mut copy.text, line_start + from, &line[from..]);
            line_start += line.len();
        }
        copy
    }

    /// Where a position of the copy is in the text. Inside a fence, the
    /// start of the stretch it stands for, or its end when `end` is set and
    /// the position is past the fence's first character.
    fn to_text(&self, at: usize, end: bool) -> usize {
        let before = self.fences.partition_point(|fence| fence.0 <= at);
        let Some(&(start, length, text_start, text_length)) =
            before.checked_sub(1).map(|index| &self.fences[index])
        else {
            return at;
        };
        if at >= start + length {
            text_start + text_length + (at - start - length)
        } else if end && at > start {
            text_start + text_length
        } else {
            text_start
        }
    }

    /// The range of the text that a range of the copy stands for.
    fn range_in_text(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.to_text(range.start, false);
        start..self.to_text(range.end, true).max(start)
    }

    /// The line `line` when its `$$` became a fence.
    fn fence_line(&self, line: usize) -> Option<&FenceLine> {
        self.fence_lines
            .binary_search_by_key(&line, |fence| fence.line)
            .ok()
            .map(|index| &self.fence_lines[index])
    }

    /// The first pair of lines that the parse did not read as one block:
    /// its first line, and the lines that are to stay as they are written in
    /// the next copy. `blocks` are the blocks of math of the parse.
    fn pair_not_read_as_a_block(&self, blocks: &[Block]) -> Option<(usize, Vec<usize>)> {
        for &(opener, closer) in &self.pairs {
            // One block from the first line to the second, or an earlier
            // line's block that goes on over the first and ends with the
            // second: either way the second line closed what was open.
            if blocks
                .iter()
                .any(|block| block.first <= opener && block.last == closer && block.closed)
            {
                continue;
            }
            let closed_one = blocks
                .iter()
                .any(|block| block.first < opener && block.last == opener && block.closed);
            let a_fence_to_the_parser = blocks
                .iter()
                .any(|block| block.first <= opener && opener <= block.last);
            let as_written = if closed_one {
                // The first line closed an earlier line's block, so it
                // opens nothing and the second line has nothing to close.
                vec![closer]
            } else if !a_fence_to_the_parser {
                // The first line stands in code or in raw HTML. The second
                // is read anew: it may open a block itself.
                vec![opener]
            } else {
                // The two are left to the parser, which reads math over the
                // lines of a paragraph.
                vec![opener, closer]
            };
            return Some((opener, as_written));
        }
        None
    }
}

/// A block of math of one parse.
struct Block {
    first: usize,
    last: usize,
    /// Its last line is a fence that closed it. Otherwise the block ran to
    /// the end of what holds it, and its last line is a line of math.
    closed: bool,
}

/// What one parse of a copy gives.
struct Round {
    reading: Reading,
    /// The first `$$` line that closed a code block fenced with tildes.
    fence_in_code: Option<usize>,
    /// The first `$$` line that opened a block with nothing in it and
    /// nothing to close it.
    opens_nothing: Option<usize>,
    /// The blocks of math, in order.
    blocks: Vec<Block>,
    /// The spans that are no math after all, in order: a digit follows the
    /// span, or it opens inside an address.
    not_math: Vec<Range<usize>>,
}

fn read_once(text: &str, copy: &Copy) -> Round {
    let mut round = Round {
        reading: Reading::default(),
        fence_in_code: None,
        opens_nothing: None,
        blocks: Vec::new(),
        not_math: Vec::new(),
    };
    let reading = &mut round.reading;

    // The open code block, if any.
    struct Open {
        /// It is a block of math: a `$$` line opened it.
        math: bool,
        /// Tildes fence it, and no `$$` line opened it.
        tildes: bool,
        first: usize,
        last: usize,
        /// The last line that a line of the block's content stands on.
        content: Option<usize>,
        /// The block holds something other than white space.
        holds: bool,
    }
    let mut block: Option<Open> = None;
    // The open images and links, innermost last: whether each is a caption
    // (see `MathSpan::in_caption`), and whether its text is also its address
    // or its label, where the text has to stay as it is written.
    let mut captions: Vec<bool> = Vec::new();
    let mut verbatim: Vec<bool> = Vec::new();
    // The open elements, innermost last: whether each is a paragraph, or a
    // list item, which may hold its text without one.
    let mut of_text: Vec<bool> = Vec::new();
    // The running text read so far, piece by piece: where an address may
    // start. The text of a link or an image is not among it.
    let mut running: Vec<Range<usize>> = Vec::new();
    // The open table cell. An address ends where its cell does.
    let mut cell: Option<Range<usize>> = None;

    // Same length as the copy.
    let parsed = fence_tabs_as_spaces(&copy.text);
    for (event, range) in Parser::new_ext(&parsed, parser_options()).into_offset_iter() {
        match &event {
            Event::Start(tag) => {
                of_text.push(matches!(tag, Tag::Paragraph | Tag::Item));

                match tag {
                    Tag::CodeBlock(kind) => {
                        let fenced = matches!(kind, CodeBlockKind::Fenced(_));
                        let first = line_of(&copy.starts, range.start);
                        let last = line_of(&copy.starts, last_byte(&range));
                        let opener = copy.fence_line(first).filter(|_| fenced);
                        let tildes = fenced && parsed.as_bytes().get(range.start) == Some(&b'~');
                        // The math that shares the line with the `$$`.
                        beside_the_fence(reading, opener);
                        block = Some(Open {
                            math: opener.is_some(),
                            tildes: tildes && opener.is_none(),
                            first,
                            last,
                            content: None,
                            holds: opener.is_some_and(|line| !line.words.is_empty()),
                        });
                    }
                    Tag::Link { link_type, .. } => {
                        captions.push(matches!(link_type, LinkType::WikiLink { .. }));
                        verbatim.push(text_is_address_or_label(link_type));
                    }
                    Tag::Image { link_type, .. } => {
                        captions.push(true);
                        verbatim.push(text_is_address_or_label(link_type));
                    }
                    Tag::TableCell => cell = Some(copy.range_in_text(&range)),
                    _ => {}
                }
            }
            Event::End(end) => {
                of_text.pop();
                match end {
                    TagEnd::CodeBlock => {
                        let Some(open) = block.take() else {
                            continue;
                        };
                        // A fence closed the block when no line of content
                        // stands on its last line.
                        let closed = open.last != open.first
                            && open.content.is_none_or(|line| line < open.last);
                        let closer = copy.fence_line(open.last).filter(|_| closed);
                        if open.math {
                            round.blocks.push(Block {
                                first: open.first,
                                last: open.last,
                                closed,
                            });
                            beside_the_fence(reading, closer.filter(|line| line.closes));
                            if !closed && !open.holds && round.opens_nothing.is_none() {
                                round.opens_nothing = Some(open.first);
                            }
                        } else if open.tildes
                            && closer.is_some_and(FenceLine::can_close)
                            && round.fence_in_code.is_none()
                        {
                            round.fence_in_code = Some(open.last);
                        }
                    }
                    TagEnd::Link | TagEnd::Image => {
                        captions.pop();
                        verbatim.pop();
                    }
                    TagEnd::TableCell => cell = None,
                    _ => {}
                }
            }
            Event::Text(_) => {
                let piece = copy.range_in_text(&range);
                if let Some(open) = &mut block {
                    open.content = Some(line_of(&copy.starts, last_byte(&range)));
                    open.holds |= !text[piece.clone()].trim().is_empty();
                    let into = if open.math {
                        &mut reading.math
                    } else {
                        &mut reading.code
                    };
                    line_pieces(text, piece, false, into);
                    continue;
                }
                let in_a_link = !captions.is_empty();
                if !in_a_link {
                    running.push(piece.clone());
                }
                if verbatim.contains(&true) {
                    continue;
                }
                for (offset, _) in text[piece.clone()].match_indices('$') {
                    let at = piece.start + offset;
                    if in_a_link || !stands_in_an_address(text, at, &running, cell.as_ref()) {
                        reading.plain_dollars.push(at);
                    }
                }
            }
            Event::Code(_) => {
                if !captions.contains(&true) {
                    line_pieces(text, copy.range_in_text(&range), true, &mut reading.code);
                }
            }
            Event::InlineMath(_) | Event::DisplayMath(_) => {
                let display = matches!(event, Event::DisplayMath(_));
                let span = copy.range_in_text(&range);
                // Inside a wikilink the parser may give a range cut at the
                // `|`. Such a span is left alone: its `$` signs stay as they
                // are written, neither math nor characters.
                let signs = if display { "$$" } else { "$" };
                let written = &text[span.clone()];
                if written.len() <= 2 * signs.len()
                    || !written.starts_with(signs)
                    || !written.ends_with(signs)
                {
                    continue;
                }
                let before_a_digit = !display
                    && text
                        .as_bytes()
                        .get(span.end)
                        .is_some_and(u8::is_ascii_digit);
                let in_an_address = captions.is_empty()
                    && stands_in_an_address(text, span.start, &running, cell.as_ref());
                if before_a_digit || in_an_address {
                    round.not_math.push(span.clone());
                }
                let in_caption = captions.contains(&true);
                if !in_caption {
                    line_pieces(text, span.clone(), true, &mut reading.math);
                }
                reading.spans.push(MathSpan {
                    range: span,
                    display,
                    in_paragraph_text: of_text.last() == Some(&true),
                    in_caption,
                    in_label: verbatim.contains(&true),
                });
            }
            _ => {}
        }
    }

    reading.code.sort_by_key(|piece| piece.start);
    reading.math.sort_by_key(|piece| piece.start);
    round
}

/// Take the math that shares a line with the `$$` of its block.
fn beside_the_fence(reading: &mut Reading, line: Option<&FenceLine>) {
    let Some(line) = line.filter(|line| !line.words.is_empty()) else {
        return;
    };
    reading.math.push(line.words.clone());
    reading.beside_fences.push(BesideFence {
        words: line.words.clone(),
        signs: line.signs.clone(),
    });
}

/// Whether the text of a link of this type is read a second time as it is
/// written: as the address itself (`<https://…>`), or as the label that
/// finds the link's definition (`[label]`, `[label][]`). A character added
/// there would end up in the address, or name another label.
fn text_is_address_or_label(link_type: &LinkType) -> bool {
    matches!(
        link_type,
        LinkType::Autolink
            | LinkType::Email
            | LinkType::Collapsed
            | LinkType::CollapsedUnknown
            | LinkType::Shortcut
            | LinkType::ShortcutUnknown
    )
}

/// Whether the `$` at `at` stands in an address written out in the running
/// text (`https://example.com/?$top=5`). `running` is the running text read
/// up to `at`, and `cell` the table cell that is open there.
fn stands_in_an_address(
    text: &str,
    at: usize,
    running: &[Range<usize>],
    cell: Option<&Range<usize>>,
) -> bool {
    let Some(start) = address_start(text, at) else {
        return false;
    };
    if cell.is_some_and(|cell| start < cell.start) {
        return false;
    }
    // The address starts in the running text: not in math, in code, in a
    // tag or in the text of a link, where the renderer makes no address.
    let piece = running.partition_point(|piece| piece.end <= start);
    running.get(piece).is_some_and(|piece| piece.start <= start)
}

/// A character that ends the host of an address, `-`, `.` and `_` aside:
/// punctuation or a symbol, as the site's renderer counts them.
static PUNCTUATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{P}\p{S}]").unwrap());

/// Where the address starts that the character at `at` belongs to, as the
/// site's renderer reads an address written out in the text
/// (`micromark-extension-gfm-autolink-literal`): `http://`, `https://` or
/// `www.`, a host, and then anything up to white space or a `<`.
///
/// `at` is a `$`. It is no punctuation that the renderer leaves off the end
/// of an address, so the address holds it whenever it starts before it.
fn address_start(text: &str, at: usize) -> Option<usize> {
    let line_start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let line = &text[line_start..];
    let before = &text[line_start..at];
    let word_start = before
        .char_indices()
        .rev()
        .find(|(_, ch)| ch.is_whitespace() || *ch == '<')
        .map_or(0, |(last, ch)| last + ch.len_utf8());
    let word = &before[word_start..];

    for (offset, first) in word.char_indices() {
        if !matches!(first, 'h' | 'H' | 'w' | 'W') {
            continue;
        }
        let rest = &word[offset..];
        let previous = before[..word_start + offset].chars().next_back();
        let scheme = ["https://", "http://"]
            .iter()
            .find(|scheme| starts_with_ignoring_case(rest, scheme));
        let host = if let Some(scheme) = scheme {
            // Not in the middle of a word.
            if previous.is_some_and(|ch| ch.is_ascii_alphabetic()) {
                continue;
            }
            &rest[scheme.len()..]
        } else if starts_with_ignoring_case(rest, "www.") {
            // At the start of the line's own text, or after one of a few
            // characters.
            let first_of_line = word_start + offset == flow_start(line);
            let allowed = matches!(
                previous,
                None | Some(' ' | '\t' | '(' | '*' | '_' | '[' | ']' | '~' | '|')
            );
            if !first_of_line && !allowed {
                continue;
            }
            rest
        } else {
            continue;
        };
        if is_a_host(host) {
            return Some(line_start + word_start + offset);
        }
    }
    None
}

fn starts_with_ignoring_case(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// Whether `rest`, what follows `http://` or starts with `www.`, begins with
/// a host the renderer accepts: something other than punctuation first, and
/// no `_` in its last two parts. A dot is not asked for.
fn is_a_host(rest: &str) -> bool {
    let ends_host = |ch: char| {
        !matches!(ch, '-' | '.' | '_')
            && (ch.is_control() || PUNCTUATION.is_match(ch.encode_utf8(&mut [0; 4])))
    };
    if rest.chars().next().is_none_or(|first| {
        first.is_control() || PUNCTUATION.is_match(first.encode_utf8(&mut [0; 4]))
    }) {
        return false;
    }
    let host = &rest[..rest.find(ends_host).unwrap_or(rest.len())];
    let mut parts = host.rsplit('.');
    let last_two_have_no_underscore = parts.by_ref().take(2).all(|part| !part.contains('_'));
    last_two_have_no_underscore && host.contains(|ch: char| !matches!(ch, '.' | '_'))
}

/// What goes between two formulas that touch, so that the `$$` that ends one
/// and the `$$` that starts the next stay apart: a word joiner, which shows
/// nothing and allows no line break.
const BETWEEN_FORMULAS: &str = "&#8288;";

/// `text`, a finished note body, with its math written the one way the site
/// reads math: between `$$`.
///
/// - A formula inside a paragraph, `$x$`, is written `$$x$$` on one line.
/// - Display math that shares no line with other text of its paragraph,
///   `$$x$$` on a line of its own or over several, becomes a block: the
///   site sets `$$…$$` inside a line as part of the line, and Obsidian sets
///   it apart.
/// - Display math that shares a line with words of its paragraph,
///   `글 $$x$$ 글`, is written `$$$x$$$` on one line. The site sets what
///   stands between three `$` apart from the words, inside their paragraph
///   (`site/src/lib/math-apart.ts`). In a heading, in a table cell and
///   inside emphasis or a link it is written `$$x$$` and stays part of its
///   line.
/// - A block keeps its lines. Math that shares a line with one of its `$$`
///   moves to a line of its own: the site takes words after the opening
///   `$$` for a label and drops them, and takes no line with words for the
///   end of a block.
/// - A `$` that is not math and stands next to another `$` gets a
///   backslash, so that the two do not look like the start of a formula.
///   Any other `$` stays as it is.
///
/// A formula in the text of an image, of a wikilink or of a link that finds
/// its definition by its text stays as it is written.
///
/// This is not to be run over its own result: there `$$x$$` would be read as
/// display math.
pub(crate) fn for_the_site(text: &str) -> String {
    if !text.contains('$') {
        return text.to_string();
    }
    let reading = reading(text);

    // Where, how much of the text goes, and what comes in its place.
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut last_end = None;
    for span in &reading.spans {
        if span.in_caption || span.in_label {
            continue;
        }
        let apart = span.display && span.in_paragraph_text;
        let written = match apart.then(|| as_a_block(text, &span.range)).flatten() {
            Some(block) => block,
            None => match in_a_line(text, span, apart) {
                // Right after another formula.
                Some(formula) if last_end == Some(span.range.start) => {
                    format!("{BETWEEN_FORMULAS}{formula}")
                }
                Some(formula) => formula,
                None => continue,
            },
        };
        last_end = Some(span.range.end);
        edits.push((span.range.start, span.range.len(), written));
    }
    for beside in &reading.beside_fences {
        let line_start = text[..beside.signs.start]
            .rfind('\n')
            .map_or(0, |end| end + 1);
        let line_end = if text[beside.signs.start..]
            .find('\n')
            .is_some_and(|end| text[..beside.signs.start + end].ends_with('\r'))
        {
            "\r\n"
        } else {
            "\n"
        };
        let (gap, lead) = if beside.signs.end <= beside.words.start {
            // `$$ words`: the words go to the next line, where the lines of
            // the block start.
            let lead = continuation_lead(&text[line_start..beside.signs.start]);
            (beside.signs.end..beside.words.start, lead)
        } else {
            // `words$$`: the `$$` goes to the next line, behind what the
            // words' line starts with.
            let lead = text[line_start..beside.words.start].to_string();
            (beside.words.end..beside.signs.start, lead)
        };
        edits.push((gap.start, gap.len(), format!("{line_end}{lead}")));
    }
    let bytes = text.as_bytes();
    for &at in &reading.plain_dollars {
        let beside_another = at
            .checked_sub(1)
            .is_some_and(|before| bytes[before] == b'$')
            || bytes.get(at + 1) == Some(&b'$');
        if beside_another && !is_escaped(text, at) {
            edits.push((at, 0, "\\".to_string()));
        }
    }
    if edits.is_empty() {
        return text.to_string();
    }
    edits.sort_by_key(|edit| edit.0);

    let mut out = String::with_capacity(text.len() + edits.len() * 4);
    let mut at = 0;
    for (start, length, with) in edits {
        if start < at {
            continue;
        }
        out.push_str(&text[at..start]);
        out.push_str(&with);
        at = start + length;
    }
    out.push_str(&text[at..]);
    out
}

/// Whether an odd number of backslashes stands right before `at`: the last
/// of them makes the character at `at` a character and nothing else.
fn is_escaped(text: &str, at: usize) -> bool {
    let backslashes = text.as_bytes()[..at]
        .iter()
        .rev()
        .take_while(|byte| **byte == b'\\')
        .count();
    backslashes % 2 == 1
}

/// What a formula stands between where it is part of its line.
const IN_THE_LINE: &str = "$$";

/// What a formula stands between where the site is to set it apart from the
/// words of its line. The site's renderer takes three `$` for math as it
/// takes two, and `site/src/lib/math-apart.ts` reads the third. Display math
/// holds no `$$` of its own, so three never stand inside it.
const APART_IN_THE_LINE: &str = "$$$";

/// The span of math at `span`, written on one line: between `$$`, or between
/// `$$$` where it is `apart`. `None` when it holds nothing.
///
/// A span that runs over lines is put on one: a line that starts with `$$`
/// and holds no other `$` would open a block on the site. As TeX reads it,
/// the end of a line is a space, and a `%` takes the rest of its line and the
/// line's end with it.
fn in_a_line(text: &str, span: &MathSpan, apart: bool) -> Option<String> {
    let signs = if span.display { 2 } else { 1 };
    let inside = span.range.start + signs..span.range.end - signs;
    let mut lines = Vec::new();
    line_pieces(text, inside, true, &mut lines);

    let mut math = String::new();
    for (index, line) in lines.iter().enumerate() {
        let line = &text[line.clone()];
        if index + 1 == lines.len() {
            math.push_str(line);
        } else if let Some(comment) = comment_start(line) {
            math.push_str(&line[..comment]);
        } else {
            math.push_str(line.trim_end());
            math.push(' ');
        }
    }
    let math = math.trim();
    if math.is_empty() {
        return None;
    }
    let signs = if apart {
        APART_IN_THE_LINE
    } else {
        IN_THE_LINE
    };
    // A `$` at the end, which a backslash makes a character, would run
    // together with the closing `$$`. With a space on both sides the site
    // takes one off each.
    Some(if math.ends_with('$') {
        format!("{signs} {math} {signs}")
    } else {
        format!("{signs}{math}{signs}")
    })
}

/// Where a TeX comment starts in `line`: at a `%` without a backslash.
fn comment_start(line: &str) -> Option<usize> {
    line.match_indices('%')
        .map(|(at, _)| at)
        .find(|at| !is_escaped(line, *at))
}

/// What the lines of a block start with after its first: `prefix` is what
/// stands before the `$$` on the first line. Quote markers and tabs stay, a
/// list marker becomes as many spaces, and a footnote label becomes four,
/// because that is where a footnote's lines stand whatever its label.
fn continuation_lead(prefix: &str) -> String {
    let mut lead = String::with_capacity(prefix.len());
    let mut rest = prefix;
    while let Some(ch) = rest.chars().next() {
        let label = rest
            .strip_prefix("[^")
            .and_then(|label| label.find("]:"))
            .map(|end| 2 + end + 2);
        if let Some(label) = label {
            lead.push_str("    ");
            rest = rest[label..].trim_start_matches([' ', '\t']);
            continue;
        }
        lead.push(if matches!(ch, '>' | '\t') { ch } else { ' ' });
        rest = &rest[ch.len_utf8()..];
    }
    lead
}

/// The span of display math at `span`, written as a block: `$$`, the lines
/// of the math, `$$`, each on a line of its own behind what the lines of the
/// span's container start with. `None` when something else shares the
/// span's first line or its last.
fn as_a_block(text: &str, span: &Range<usize>) -> Option<String> {
    let line_start = text[..span.start].rfind('\n').map_or(0, |end| end + 1);
    let line_end = text[span.end..]
        .find('\n')
        .map_or(text.len(), |end| span.end + end);
    // Before the span stands only what belongs to its quote or list item,
    // and nothing stands after it.
    let first_line = text[line_start..].lines().next().unwrap_or_default();
    if flow_start(first_line) != span.start - line_start {
        return None;
    }
    let rest = &text[span.end..line_end];
    if !rest.trim().is_empty() {
        return None;
    }
    let lead = continuation_lead(&text[line_start..span.start]);
    let line_end = if rest.ends_with('\r') { "\r\n" } else { "\n" };

    // The lines of the math, without what their container puts before them.
    let mut lines = Vec::new();
    line_pieces(text, span.start + 2..span.end - 2, true, &mut lines);
    let mut block = String::from("$$");
    let mut holds_math = false;
    for line in lines {
        let math = text[line].trim();
        if math.is_empty() {
            continue;
        }
        holds_math = true;
        block.push_str(line_end);
        block.push_str(&lead);
        block.push_str(math);
    }
    if !holds_math {
        return None;
    }
    block.push_str(line_end);
    block.push_str(&lead);
    block.push_str("$$");
    Some(block)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The spans of math in `text`, as written.
    fn spans(text: &str) -> Vec<&str> {
        reading(text)
            .spans
            .iter()
            .map(|span| &text[span.range.clone()])
            .collect()
    }

    /// The pieces of math that leave `text`, as written.
    fn math(text: &str) -> Vec<&str> {
        reading(text)
            .math
            .iter()
            .map(|piece| &text[piece.clone()])
            .collect()
    }

    /// The pieces of code that leave `text`, as written.
    fn code(text: &str) -> Vec<&str> {
        reading(text)
            .code
            .iter()
            .map(|piece| &text[piece.clone()])
            .collect()
    }

    /// Where the `$` signs that are characters stand.
    fn plain(text: &str) -> Vec<usize> {
        reading(text).plain_dollars
    }

    /// Where every `$` of `text` stands.
    fn every_dollar(text: &str) -> Vec<usize> {
        text.match_indices('$').map(|(at, _)| at).collect()
    }

    // ── Inside a paragraph

    #[test]
    fn what_stands_between_two_dollars_is_math() {
        let text = "식 $e^{2i\\pi} = 1$ 끝\n";
        assert_eq!(spans(text), ["$e^{2i\\pi} = 1$"]);
        assert_eq!(math(text), ["$e^{2i\\pi} = 1$"]);
        assert!(plain(text).is_empty());
        assert_eq!(spans("$2^n$ 과 $100\\%$\n"), ["$2^n$", "$100\\%$"]);
        assert_eq!(spans("a$b$c\n"), ["$b$"]);
    }

    #[test]
    fn an_amount_of_money_is_not_math() {
        for text in [
            "가격은 $5 이고 할인가는 $3 예요\n",
            "$5, $6, $7\n",
            "$5와 $6은\n",
            "5$ and 6$\n",
            "$\n",
        ] {
            assert!(spans(text).is_empty(), "{text:?}");
            assert_eq!(plain(text), every_dollar(text), "{text:?}");
        }
    }

    #[test]
    fn white_space_inside_the_dollars_makes_no_math() {
        for text in ["$ x $\n", "$x $\n", "$ x$\n", "$x\n$\n", "$\nx$\n"] {
            assert!(spans(text).is_empty(), "{text:?}");
            assert_eq!(plain(text), every_dollar(text), "{text:?}");
        }
    }

    #[test]
    fn a_digit_after_the_closing_dollar_makes_no_math() {
        for text in [
            "($5) and ($6)\n",
            "**$5** and **$6**\n",
            "$5~$10\n",
            "$5-$10 사이\n",
            "US$5 and US$6\n",
            "\"$5\"와 \"$6\"\n",
            "$5이고$3이다\n",
            "$x$5\n",
        ] {
            assert!(spans(text).is_empty(), "{text:?}");
            assert_eq!(plain(text), every_dollar(text), "{text:?}");
        }
    }

    #[test]
    fn reading_goes_on_after_a_dollar_that_opens_nothing() {
        // `$a$` is followed by a digit. Its closing `$` then opens `$1 b$`.
        assert_eq!(spans("$a$1 b$\n"), ["$1 b$"]);
        assert_eq!(plain("$a$1 b$\n"), [0]);
        // The same twice in one paragraph, and math after an amount.
        assert_eq!(spans("$a$1 b$ 와 $c$2 d$\n"), ["$1 b$", "$2 d$"]);
        assert_eq!(spans("$5~$10 인데 $x$ 는\n"), ["$x$"]);
        // The opening `$` of what a digit follows may itself close math
        // that starts earlier.
        assert_eq!(spans("$a$b$1\n"), ["$a$"]);
    }

    #[test]
    fn a_dollar_inside_braces_is_a_dollar_like_any_other() {
        assert_eq!(spans("${a$b}$\n"), ["${a$"]);
        assert_eq!(spans("$\\text{a $b$ c}$\n"), ["$b$"]);
        assert_eq!(spans("{$a$}\n"), ["$a$"]);
        assert_eq!(spans("$}{$\n"), ["$}{$"]);
    }

    #[test]
    fn a_single_dollar_between_two_double_ones_is_part_of_their_math() {
        for text in [
            "$$a \\text{ if $b$ } c$$\n",
            "글 $$a \\text{ if $b$ } c$$ 글\n",
            "$$a $b$ c$$\n",
            "글 $$a \\text{ if $b$ }\nc$$\n",
            "> 글 $$a \\text{ if $b$ }\nc$$\n",
        ] {
            let spans = spans(text);
            assert_eq!(spans.len(), 1, "{text:?}");
            assert!(
                spans[0].starts_with("$$a") && spans[0].ends_with("c$$"),
                "{text:?}"
            );
            assert!(plain(text).is_empty(), "{text:?}");
        }
        // Outside them it is read as ever.
        assert_eq!(
            spans("$x$ $$a \\text{ $b$ }$$ $y$ `$$` $5\n"),
            ["$x$", "$$a \\text{ $b$ }$$", "$y$"]
        );
        // Two formulas that touch are no `$$`.
        assert_eq!(spans("$a$$b$ $c$\n"), ["$a$", "$b$", "$c$"]);
        assert_eq!(
            spans("$a$$b$ $5 $$c \\text{ $d$ }$$ 글\n"),
            ["$a$", "$b$", "$$c \\text{ $d$ }$$"]
        );
        // Code that starts first holds a `$$`.
        assert_eq!(spans("`$$a` $b$ `c$$`\n"), ["$b$"]);
    }

    #[test]
    fn display_math_that_is_none_once_single_dollars_count() {
        // With `$$` alone, the code is `b$ ` and math runs from `$$c` to
        // the end. With the single `$` too, the first formula holds the
        // first backtick, the code is ` $$c ` and `$x$` is math.
        let text = "$a `b$ ` $$c ` $x$ d$$\n";
        assert_eq!(spans(text), ["$a `b$", "$x$"]);
        assert_eq!(code(text), ["` $$c `"]);
    }

    #[test]
    fn a_block_whose_math_holds_dollars_inside_braces() {
        // In a line of the block.
        let text = "$$\\begin{cases}\n1 & \\text{if $x > 0$} \\\\\n0\n\\end{cases}$$\n\n글 $y$\n";
        assert_eq!(
            math(text),
            [
                "\\begin{cases}",
                "1 & \\text{if $x > 0$} \\\\",
                "0",
                "\\end{cases}",
                "$y$"
            ]
        );
        assert_eq!(spans(text), ["$y$"]);
        // On the line that closes it.
        let text = "$$\na\n\\text{if $x > 0$}$$\n\n글 $y$\n";
        assert_eq!(math(text), ["a", "\\text{if $x > 0$}", "$y$"]);
        assert_eq!(
            for_the_site(text),
            "$$\na\n\\text{if $x > 0$}\n$$\n\n글 $$y$$\n"
        );
        // On the line that opens it.
        let text = "$$ \\text{$x$ is } a\nb\n$$\n\n글 $y$\n";
        assert_eq!(math(text), ["\\text{$x$ is } a", "b", "$y$"]);
        // A brace after a backslash holds nothing.
        assert_eq!(math("$$a\n\\{ $b$ \\}\nc$$\n").len(), 3);
        // Read with its paragraph, such math is one formula as well.
        for text in [
            "$$a\n      \\text{if $x > 0$}\n      $$\n",
            "$$\n      a\n      \\text{if $x > 0$}$$\n",
            "> $$a\n\\text{if $x > 0$}$$\n",
        ] {
            assert_eq!(spans(text).len(), 1, "{text:?}");
            assert!(plain(text).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn a_backslash_makes_a_dollar_a_character() {
        assert_eq!(spans("\\$5 and $x$\n"), ["$x$"]);
        assert_eq!(plain("\\$5 and $x$\n"), [1]);
        assert_eq!(spans("\\$$x$\n"), ["$x$"]);
        // Inside math too: the formula goes on to the next `$`.
        assert_eq!(spans("$a \\$ b$ c\n"), ["$a \\$ b$"]);
        // After two backslashes the `$` is a `$` again.
        assert_eq!(spans("\\\\$x$\n"), ["$x$"]);
    }

    #[test]
    fn math_stays_inside_its_paragraph() {
        assert_eq!(spans("$a\nb$\n"), ["$a\nb$"]);
        assert_eq!(math("> $a\n> b$\n"), ["$a", "b$"]);
        assert!(spans("$a\n\nb$\n").is_empty());
        assert!(spans("| $a | b$ |\n| - | - |\n").is_empty());
        assert_eq!(spans("| $a$ | $b$ |\n| - | - |\n"), ["$a$", "$b$"]);
        assert!(spans("- $a\n- b$\n").is_empty());
    }

    #[test]
    fn display_math_inside_a_line() {
        let reading = reading("글 $$x + y$$ 글\n");
        assert_eq!(reading.spans.len(), 1);
        assert!(reading.spans[0].display);
        assert_eq!(math("글 $$ x $$ 글\n"), ["$$ x $$"]);
        // Neither `$$x$` nor `$x$$` is display math.
        assert_eq!(spans("$$x$\n"), ["$x$"]);
        assert_eq!(spans("$x$$\n"), ["$x$"]);
    }

    #[test]
    fn of_code_and_math_the_one_that_starts_first_holds_the_other() {
        assert_eq!(code("`$5` and $x$\n"), ["`$5`"]);
        assert_eq!(spans("`$5` and $x$\n"), ["$x$"]);
        assert_eq!(spans("$a `b$ c`\n"), ["$a `b$"]);
        assert!(code("$a `b$ c`\n").is_empty());
    }

    #[test]
    fn an_amount_of_money_does_not_swallow_code() {
        // The parser alone reads `$5) `a` ($` as math, and no code.
        assert_eq!(code("($5) `a` ($6)\n"), ["`a`"]);
        assert!(spans("($5) `a` ($6)\n").is_empty());
        assert_eq!(code("$5 `a` $6\n"), ["`a`"]);
    }

    #[test]
    fn math_in_a_caption_stays_in_the_text() {
        let text = "[[Note|$x$ 값]] ![[a.png|$y$]] ![$z$](b.png)\n";
        let reading = reading(text);
        assert_eq!(spans(text), ["$x$", "$y$", "$z$"]);
        assert!(reading.spans.iter().all(|span| span.in_caption));
        assert!(reading.math.is_empty());
        // The text of a Markdown link is no caption.
        assert_eq!(math("[$x$ 정리](Note.md)\n"), ["$x$"]);
    }

    #[test]
    fn a_span_that_a_wikilink_cuts_is_left_alone() {
        // The parser reports `$5|$` as math and gives a range of one `$`.
        let reading = reading("[[$5|$6]] $7\n");
        assert!(reading.spans.is_empty());
        assert!(reading.math.is_empty());
    }

    #[test]
    fn many_amounts_in_one_paragraph_are_settled() {
        // More than `ROUNDS` spans, each followed by a digit, in one
        // stretch of text.
        let text = format!("{}\n", "($5) and ($6) ".repeat(ROUNDS + 40));
        let reading = reading(&text);
        assert!(reading.spans.is_empty());
        assert!(reading.math.is_empty());
        assert_eq!(reading.plain_dollars, every_dollar(&text));
        // In stretches of their own they need one more reading in all.
        let text = "- **$5** and **$6**\n".repeat(ROUNDS + 40);
        let reading = super::reading(&text);
        assert!(reading.spans.is_empty());
        assert_eq!(reading.plain_dollars, every_dollar(&text));
    }

    // ── Blocks

    #[test]
    fn a_block_holds_anything_between_its_dollar_lines() {
        let text = "$$\nx = 1\n\n- y\n# z\n$$\nafter $5 and $6\n";
        assert_eq!(math(text), ["x = 1", "- y", "# z"]);
        assert!(spans(text).is_empty());
        assert_eq!(plain(text).len(), 2);
    }

    #[test]
    fn a_block_in_a_quote_or_a_list_item() {
        assert_eq!(math("> $$\n> x\n>\n> y\n> $$\n"), ["x", "y"]);
        assert_eq!(math("- a\n  $$\n  x\n  $$\n  $y$\n"), ["x", "$y$"]);
        assert_eq!(math("글\n$$\nx\n$$\n글 $y$\n"), ["x", "$y$"]);
    }

    #[test]
    fn a_block_left_open_ends_with_its_container() {
        assert_eq!(math("> $$\n> x\n\nafter $y$\n"), ["x", "$y$"]);
        assert_eq!(spans("> $$\n> x\n\nafter $y$\n"), ["$y$"]);
        // At the top it runs to the end of the text.
        assert_eq!(math("$$\nx\n\nafter $y$\n"), ["x", "after $y$"]);
        assert!(spans("$$\nx\n\nafter $y$\n").is_empty());
    }

    #[test]
    fn a_dollar_line_with_nothing_after_it_opens_nothing() {
        // The stray `$$` at the end of a note, of a quote or of a list item:
        // two characters, each with a backslash for the site.
        for text in [
            "글\n\n$$\n",
            "글\n\n$$\n\n \n",
            "> $$\n\n뒤 $y$\n",
            "- 항목\n  $$\n\n뒤 $y$\n",
            "$$\nx\n$$\n\n$$\n",
        ] {
            let reading = reading(text);
            assert!(reading.beside_fences.is_empty(), "{text:?}");
            let lone = text.rfind("$$").unwrap();
            assert!(
                reading.plain_dollars.contains(&lone)
                    && reading.plain_dollars.contains(&(lone + 1)),
                "{text:?}: {:?}",
                reading.plain_dollars
            );
        }
        assert_eq!(math("$$\nx\n$$\n\n$$\n"), ["x"]);
        assert_eq!(for_the_site("글\n\n$$\n"), "글\n\n\\$\\$\n");
        assert_eq!(
            for_the_site("- 항목\n  $$\n\n뒤 $y$\n"),
            "- 항목\n  \\$\\$\n\n뒤 $$y$$\n"
        );

        // With anything after it, it is a block to the end of what holds it.
        assert_eq!(math("$$\n\n글\n"), ["글"]);
        // And a block that is closed may be empty.
        assert!(reading("$$\n$$\n\n글\n").plain_dollars.is_empty());
        assert_eq!(for_the_site("$$\n$$\n\n글\n"), "$$\n$$\n\n글\n");
    }

    #[test]
    fn words_after_the_dollars_open_a_block_and_close_none() {
        assert_eq!(
            math("$$ a\nx\n$$ b\ny\n$$\nz $w$\n"),
            ["a", "x", "$$ b", "y", "$w$"]
        );
        // A longer run closes, a shorter one does not.
        assert_eq!(math("$$$\nx\n$$\ny\n$$$$\nz\n"), ["x", "$$", "y"]);
    }

    #[test]
    fn math_may_share_a_line_with_the_dollars_of_its_block() {
        // After the `$$` that opens the block.
        assert_eq!(math("$$ a\nb\n$$\n글 $c$\n"), ["a", "b", "$c$"]);
        // Before the `$$` that closes it.
        assert_eq!(math("$$\na\nb$$\n글 $c$\n"), ["a", "b", "$c$"]);
        // Both.
        let text = "$$\\begin{aligned}\na &= b\n\\end{aligned}$$\n\n글 $c$\n";
        assert_eq!(
            math(text),
            ["\\begin{aligned}", "a &= b", "\\end{aligned}", "$c$"]
        );
        assert_eq!(spans(text), ["$c$"]);
        assert!(plain(text).is_empty());
    }

    #[test]
    fn such_a_block_holds_lines_that_look_like_markdown() {
        let text = "$$\\begin{aligned}\n- a\n+ b\n# c\n1. d\n> e\n\\end{aligned}$$\n\n글\n";
        assert_eq!(
            math(text),
            [
                "\\begin{aligned}",
                "- a",
                "+ b",
                "# c",
                "1. d",
                "> e",
                "\\end{aligned}"
            ]
        );
    }

    #[test]
    fn such_a_block_in_a_quote_a_list_item_or_a_footnote() {
        assert_eq!(math("> $$a\n> b$$\n\n글\n"), ["a", "b"]);
        assert_eq!(math("- $$a\n  b$$\n- 글\n"), ["a", "b"]);
        assert_eq!(math("[^1]: $$a\n    b$$\n"), ["a", "b"]);
        // A `>` beyond the quotes that the block stands in is math.
        assert_eq!(math("$$a\n> 0$$\n"), ["a", "> 0"]);
        assert_eq!(math("> $$a\n> > 0$$\n"), ["a", "> 0"]);
    }

    #[test]
    fn such_a_block_holds_blank_lines() {
        let text = "$$a\n\nb\n\n# c\nd$$\n글 $e$\n";
        assert_eq!(math(text), ["a", "b", "# c", "d", "$e$"]);
    }

    #[test]
    fn a_block_after_another_is_a_block_of_its_own() {
        // The second `$$` line closes the first block. Asked what it opens,
        // it finds the line that opens the next block, not the one that
        // closes it.
        let text = "$$\na\n$$\n\n글\n\n$$\\begin{aligned}\nb\n\\end{aligned}$$\n\n글 $y$\n";
        assert_eq!(
            math(text),
            ["a", "\\begin{aligned}", "b", "\\end{aligned}", "$y$"]
        );
        assert_eq!(spans(text), ["$y$"]);
        assert_eq!(
            for_the_site(text),
            "$$\na\n$$\n\n글\n\n$$\n\\begin{aligned}\nb\n\\end{aligned}\n$$\n\n글 $$y$$\n"
        );
        // Two blocks with math beside their `$$`.
        let text = "$$a\nb$$\n\n글\n\n$$c\nd$$\n\n글 $y$\n";
        assert_eq!(math(text), ["a", "b", "c", "d", "$y$"]);
        // After a block, `$$x$$` on a line of its own and at the end of a
        // paragraph.
        let text = "$$\na\n$$\n\n$$x + 1$$\n\n값은 $$z$$\n";
        assert_eq!(math(text), ["a", "$$x + 1$$", "$$z$$"]);
        assert_eq!(spans(text), ["$$x + 1$$", "$$z$$"]);
        // A block left open in a list item ends with the item. The block
        // after it is read on its own.
        let text = "- 항목\n  $$\n  x\n\n글\n\n$$a\nb$$\n\n글 $y$\n";
        assert_eq!(math(text), ["x", "a", "b", "$y$"]);
        assert_eq!(spans(text), ["$y$"]);
    }

    #[test]
    fn what_closes_no_block() {
        // Another `$` before the line that ends with `$$`: the block runs
        // on to the end.
        assert_eq!(math("$$a\nb $c$ d\ne$$\n").len(), 3);
        // A line that ends with `$$` and starts with `$$` as well: the
        // block runs on over it, and the text goes to the site as it is.
        assert_eq!(for_the_site("$$\n$$|$$ \n"), "$$\n$$|$$ \n");
        // More signs, or fewer.
        assert_eq!(math("$$a\nb$$$\n"), ["a", "b$$$"]);
        assert_eq!(math("$$$a\nb$$\n"), ["a", "b$$"]);
        // Words after the `$$`.
        assert_eq!(math("$$a\nb$$ c\n"), ["a", "b$$ c"]);
        // A backslash before it.
        assert_eq!(math("$$a\nb\\$$\n"), ["a", "b\\$$"]);
    }

    #[test]
    fn a_line_that_goes_on_without_its_marker_is_read_with_its_paragraph() {
        // The second line lacks the footnote's indentation, the quote's
        // marker, the list item's indentation. A block does not go on over
        // such a line, a paragraph does.
        for text in [
            "[^1]: $$a \\\\\nb$$\n\n글\n",
            "> $$a\nb$$\n\n글\n",
            "- $$a\nb$$\n\n글\n",
            "[^1]: $$ a\nb\n$$\n\n글\n",
        ] {
            assert_eq!(spans(text).len(), 1, "{text:?}");
            assert_eq!(in_paragraph_text(text), [true], "{text:?}");
            assert!(plain(text).is_empty(), "{text:?}");
        }
        assert_eq!(
            spans("[^1]: $$a \\\\\nb$$\n\n글 $c$\n"),
            ["$$a \\\\\nb$$", "$c$"]
        );
    }

    #[test]
    fn a_dollar_line_that_closes_a_block_opens_none_with_the_next_line() {
        // The `$$` of the third line ends the block. `c$$` after it is text.
        let text = "$$\na\n$$\nc$$\n";
        assert_eq!(math(text), ["a"]);
        assert_eq!(plain(text).len(), 2);
    }

    #[test]
    fn a_dollar_line_behind_a_new_marker_is_not_the_end_of_a_block_before_it() {
        // The first block is closed. The `$$` behind the marker opens one.
        for (text, expected) in [
            ("$$\na\n$$\n\n- $$\n  b\n  $$\n", vec!["a", "b"]),
            ("$$\na\n$$\n1. $$\n   b\n   $$\n", vec!["a", "b"]),
            ("$$\na\n$$\n\n> $$\n> b\n> $$\n", vec!["a", "b"]),
            (
                "$$\na\n$$\n\n[^f]: $$\n    b\n\n    c$$\n",
                vec!["a", "b", "c"],
            ),
            ("> $$\n> a\n> $$\n> > $$\n> > b\n> > $$\n", vec!["a", "b"]),
            ("- $$a\n  b$$\n- $$\n  c\n  $$\n", vec!["a", "b", "c"]),
        ] {
            assert_eq!(math(text), expected, "{text:?}");
            assert!(plain(text).is_empty(), "{text:?}");
        }
        // Inside a block that is open it is a line of the block.
        assert_eq!(math("$$\na\n- $$\nb\n"), ["a", "- $$", "b"]);
    }

    #[test]
    fn a_dollar_line_inside_code_or_html_pairs_with_no_line_after_it() {
        // `$$c` is a line of code, of raw HTML. The `$$` after it opens a
        // block of its own.
        for text in [
            "```\n$$c\n```\n\n$$\na\n$$\n",
            "~~~\n$$c\n~~~\n\n$$\na\nb$$\n",
            "    $$c\n\n$$\na\n$$\n",
            "<div>\n$$c\n</div>\n\n$$\na\n$$\n",
            "~~~\n$$ c\nd$$\n~~~\n\n$$\na\n$$\n",
        ] {
            let math = math(text);
            assert_eq!(math.first(), Some(&"a"), "{text:?}");
            assert!(!math.iter().any(|piece| piece.contains('c')), "{text:?}");
            assert!(plain(text).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn a_wrong_guess_early_in_a_text_spoils_no_line_after_it() {
        // The first two lines are no block: the second lacks the quote's
        // marker. Read as one, they make the `$$$` look like the end of the
        // code block before it.
        let text = "> $$ a\nb\n$$\n\n~~~~\n$$\nc $d$ $5\ne$$\n~~~~\n\n$$$\nf\n$$$\n";
        assert_eq!(math(text), ["$$ a", "b", "$$", "f"]);
        assert_eq!(code(text), ["$$", "c $d$ $5", "e$$"]);
    }

    #[test]
    fn a_closing_line_indented_too_far_is_read_with_its_paragraph() {
        // Four or more spaces in: no fence closes a block from there.
        for text in [
            "$$f = a\n     + b$$\n",
            "$$\nf = a\n     + b$$\n",
            "$$ f = a\n     $$\n",
            "- $$f = a\n         + b$$\n",
        ] {
            assert_eq!(spans(text).len(), 1, "{text:?}");
            assert!(reading(text).beside_fences.is_empty(), "{text:?}");
            assert!(plain(text).is_empty(), "{text:?}");
        }
        assert_eq!(
            for_the_site("$$f = a\n     + b$$\n글\n"),
            "$$\nf = a\n+ b\n$$\n글\n"
        );
    }

    #[test]
    fn inside_a_block_a_line_that_ends_with_dollars_closes_it() {
        // `$$ y` is a line of the block that the first line opened.
        let text = "$$\nx\n\n$$ y\nz$$\n글 $w$\n";
        assert_eq!(math(text), ["x", "$$ y", "z", "$w$"]);
    }

    #[test]
    fn a_line_with_another_dollar_opens_no_block() {
        assert_eq!(spans("$$x$$\n"), ["$$x$$"]);
        assert!(math("$$a$b\nc\n").iter().all(|piece| *piece != "c"));
    }

    #[test]
    fn code_inside_a_block_of_math_is_math() {
        let text = "$$\n```\nx `y`\n```\n$$\n";
        assert_eq!(math(text), ["```", "x `y`", "```"]);
        assert!(code(text).is_empty());
    }

    #[test]
    fn a_dollar_line_inside_code_is_code() {
        assert_eq!(code("```\n$$\nx\n```\n$y$\n"), ["$$", "x"]);
        assert_eq!(math("```\n$$\nx\n```\n$y$\n"), ["$y$"]);
        // Fenced with tildes: as a fence of tildes the `$$` would end the
        // block, so it is read again as a line of it.
        assert_eq!(code("~~~\n$$\nx\n~~~\n$y$\n"), ["$$", "x"]);
        assert_eq!(math("~~~\n$$\nx\n~~~\n$y$\n"), ["$y$"]);
        assert_eq!(
            code("> ~~~\n> $$\n> $$\n> ~~~\n\n$$\nx\n$$\n"),
            ["$$", "$$"]
        );
        assert_eq!(math("> ~~~\n> $$\n> $$\n> ~~~\n\n$$\nx\n$$\n"), ["x"]);
        assert_eq!(code("    $$\n    x\n"), ["$$", "x"]);
    }

    #[test]
    fn tildes_inside_a_block_of_math_are_math() {
        assert_eq!(
            math("$$\n~~~\nx\n~~~~~~~~\n$$\n`c`\n"),
            ["~~~", "x", "~~~~~~~~"]
        );
        assert_eq!(code("$$\n~~~\nx\n~~~~~~~~\n$$\n`c`\n"), ["`c`"]);
        assert_eq!(math("$$~~~\nx\n$$\n"), ["~~~", "x"]);
    }

    #[test]
    fn math_on_dollar_lines_inside_code_is_code() {
        // As fences of tildes the two lines would end the block of code.
        assert_eq!(code("~~~\n$$a\nb$$\n~~~\n$y$\n"), ["$$a", "b$$"]);
        assert_eq!(math("~~~\n$$a\nb$$\n~~~\n$y$\n"), ["$y$"]);
        assert_eq!(code("```\n$$a\nb$$\n```\n$y$\n"), ["$$a", "b$$"]);
        assert_eq!(math("```\n$$a\nb$$\n```\n$y$\n"), ["$y$"]);
    }

    #[test]
    fn line_ends_of_either_kind() {
        assert_eq!(math("$$\r\nx\r\n$$\r\n$y$ 와 $5 $6\r\n"), ["x", "$y$"]);
        assert_eq!(plain("$$\r\nx\r\n$$\r\n$y$ 와 $5 $6\r\n").len(), 2);
    }

    // ── Math in the text of a paragraph

    fn in_paragraph_text(text: &str) -> Vec<bool> {
        reading(text)
            .spans
            .iter()
            .map(|span| span.in_paragraph_text)
            .collect()
    }

    #[test]
    fn a_span_in_the_text_of_a_paragraph_or_a_list_item() {
        for text in [
            "$$x$$\n",
            "- ```\n  c\n  ```\n  $$x$$\n",
            "- 글\n\n  ---\n  $$x$$\n",
            "글\n$$x$$\n글\n",
            "글 $x$ 글\n",
            "- $$x$$\n- 다음\n",
            "- $$x$$\n  - 안쪽\n",
            "- [ ] $$x$$\n",
            "> $$x$$\n",
            "1. $$x$$\n\n   글\n",
            "[^1]: $$x$$\n",
        ] {
            assert_eq!(in_paragraph_text(text), [true], "{text:?}");
        }
    }

    #[test]
    fn a_span_in_a_heading_a_cell_or_inside_other_marks() {
        for text in [
            "# $$x$$\n",
            "$$x$$\n===\n",
            "| $$x$$ |\n| - |\n",
            "**$$x$$**\n",
            "*글\n$$x$$\n글*\n",
            "[$$x$$](https://example.com)\n",
        ] {
            assert_eq!(in_paragraph_text(text), [false], "{text:?}");
        }
    }

    // ── Which `$` are characters

    #[test]
    fn a_dollar_in_a_tag_or_an_address_is_not_running_text() {
        let text = "<span title=\"$5\">$6</span>\n";
        assert_eq!(plain(text), [text.find("$6").unwrap()]);
        let text = "[a](http://x.com/$1 \"t$\") $2\n";
        assert_eq!(plain(text), [text.find("$2").unwrap()]);
        let text = "<http://x.com/$1> $2\n";
        assert_eq!(plain(text), [text.find("$2").unwrap()]);
        let text = "[글 $5](/x) *$6*\n";
        assert_eq!(plain(text), every_dollar(text));
        assert!(plain("<div>\n$5 and $6\n</div>\n").is_empty());
        assert!(plain("```\n$5 $6\n```\n\n    $7\n\n`$8`\n").is_empty());
    }

    #[test]
    fn the_text_of_a_link_that_is_also_its_label_is_not_running_text() {
        assert!(plain("[$a]\n\n[$a]: /x\n").is_empty());
        assert!(plain("[$a][]\n\n[$a]: /x\n").is_empty());
        // With a label of its own the text is text.
        assert_eq!(plain("[$a][b]\n\n[b]: /x\n"), [1]);
    }

    // ── An address written out in the text

    #[test]
    fn where_an_address_starts() {
        let start = |text: &str| address_start(text, text.find('$').unwrap());
        assert_eq!(start("https://example.com/?$top=5"), Some(0));
        assert_eq!(start("글 (http://localhost/a$b)"), Some(5));
        assert_eq!(start("HTTPS://EXAMPLE.COM$x"), Some(0));
        assert_eq!(start("1https://예시.com/$x"), Some(1));
        assert_eq!(start("www.example.com/$x"), Some(0));
        assert_eq!(start("> - Www.example.com/$x"), Some(4));
        assert_eq!(start("(www.example.com/$x)"), Some(1));
        assert_eq!(start("<https://a.b/$x"), Some(1));
        assert_eq!(start("https://a_b.c.d/$x"), Some(0));
        assert_eq!(start("https://a.b/https://c.d/$x"), Some(0));
        // The renderer asks for nothing after `www.` but a character.
        assert_eq!(start("www.$x"), Some(0));
        for text in [
            "$5 https://example.com/a",
            "https://example.com/a b$",
            "https://example.com/a<b$",
            "xhttps://example.com/$x",
            "xwww.example.com/$x",
            "<www.example.com/$x",
            "ftp://example.com/$x",
            "https://$x",
            "https://.a/$x",
            "https://a_b/$x",
            "https://a.b_c.d/$x",
            "http:/a.b/$x",
        ] {
            assert_eq!(start(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_dollar_in_an_address_opens_nothing() {
        for text in [
            "https://example.com/$a/$b 를 보라\n",
            "www.example.com/$a$ 와 (www.example.com/$b$)\n",
            "http://localhost$a$ 와 HTTPS://EXAMPLE.COM/$b$\n",
            "https://example.com/$$x$$ 와 https://example.com/?$top=5&$skip=6\n",
        ] {
            assert!(spans(text).is_empty(), "{text:?}");
            assert!(plain(text).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn of_an_address_and_math_the_one_that_starts_first_holds_the_other() {
        assert_eq!(spans("$x = https://a.b/c$ 끝\n"), ["$x = https://a.b/c$"]);
        let text = "https://a.b/$x 와 $y$ 와 $5\n";
        assert_eq!(spans(text), ["$y$"]);
        assert_eq!(plain(text), [text.rfind('$').unwrap()]);
        // The first `$` opens nothing, since a digit follows `$a$`. The
        // second one then opens math, and the address stands inside it.
        assert_eq!(spans("$a$1 https://a.b/$x y$\n"), ["$1 https://a.b/$"]);
    }

    #[test]
    fn math_after_the_end_of_an_address_is_math() {
        assert_eq!(spans("https://a.b/c $x$\n"), ["$x$"]);
        assert_eq!(spans("https://a.b/c<b>$x$</b>\n"), ["$x$"]);
        assert_eq!(spans("|https://a.b/c|$x$|\n| - | - |\n"), ["$x$"]);
    }

    #[test]
    fn what_only_looks_like_an_address_holds_math() {
        for text in [
            "xhttps://a.b/$x$\n",
            "ftp://a.b/$x$\n",
            "https://$x$\n",
            "https://a_b/$x$\n",
            "xwww.a.b/$x$\n",
            // In the text of a link the renderer makes no address.
            "[https://a.b/$x$](/y)\n",
        ] {
            assert_eq!(spans(text), ["$x$"], "{text:?}");
        }
    }

    // ── For the site

    #[test]
    fn a_formula_is_written_between_two_pairs_of_dollars() {
        assert_eq!(
            for_the_site("식 $e^{2i\\pi} = 1$ 끝\n"),
            "식 $$e^{2i\\pi} = 1$$ 끝\n"
        );
        // Display math beside words goes between three: the site sets it
        // apart from them.
        assert_eq!(for_the_site("$x$ 와 $$y$$ 와\n"), "$$x$$ 와 $$$y$$$ 와\n");
        assert_eq!(for_the_site("글 $$ x $$ 글\n"), "글 $$$x$$$ 글\n");
        assert_eq!(
            for_the_site("| $a$ | $b$ |\n| - | - |\n"),
            "| $$a$$ | $$b$$ |\n| - | - |\n"
        );
        assert_eq!(for_the_site("# $x$ 정리\n"), "# $$x$$ 정리\n");
        assert_eq!(
            for_the_site("[$x$ 정리](/posts/a) **$y$**\n"),
            "[$$x$$ 정리](/posts/a) **$$y$$**\n"
        );
        assert_eq!(
            for_the_site("<a href=\"/posts/a\">$x$ 정리</a>\n"),
            "<a href=\"/posts/a\">$$x$$ 정리</a>\n"
        );
    }

    #[test]
    fn a_dollar_that_is_not_math_stays_as_it_is() {
        for text in [
            "가격은 $5 이고 할인가는 $3 예요\n",
            "($5) and ($6), **$5**~**$6**, $5-$10\n",
            "| $7 | $8 |\n| - | - |\n",
            "# 요금 $5 와 $6\n",
            "\\$5 and \\$6\n",
            "echo $HOME 과 ${PATH}\n",
            "$ x $ 와 5$\n",
        ] {
            assert_eq!(for_the_site(text), text, "{text:?}");
        }
        assert_eq!(for_the_site("$x$ 는 $5~$10\n"), "$$x$$ 는 $5~$10\n");
    }

    #[test]
    fn a_dollar_beside_another_gets_a_backslash() {
        assert_eq!(
            for_the_site("PID 는 $$ 로 읽는다\n"),
            "PID 는 \\$\\$ 로 읽는다\n"
        );
        assert_eq!(for_the_site("a $$$ b\n"), "a \\$\\$\\$ b\n");
        // Beside a formula.
        assert_eq!(for_the_site("$$x$ 와 y\n"), "\\$$$x$$ 와 y\n");
        assert_eq!(for_the_site("x 와 $y$$\n"), "x 와 $$y$$\\$\n");
        // Two `$$` hold what stands between them, single `$` and all.
        assert_eq!(for_the_site("$$x$ 와 $y$$\n"), "$$\nx$ 와 $y\n$$\n");
        // One that has its backslash keeps it.
        assert_eq!(
            for_the_site("\\$$x$ 와 $y$\\$ 와 \\$\\$\n"),
            "\\$$$x$$ 와 $$y$$\\$ 와 \\$\\$\n"
        );
        // In the text of a link the renderer makes no address.
        assert_eq!(
            for_the_site("[see https://a.b/$$x](/y)\n"),
            "[see https://a.b/\\$\\$x](/y)\n"
        );
    }

    #[test]
    fn an_address_written_out_stays_as_it_is() {
        for text in [
            "https://graph.example.com/v1/users?$top=5&$skip=6 을 보세요\n",
            "(www.example.com/a$b) 와 http://localhost/$c$d\n",
            "https://example.com/$a/$b 와 https://example.com/$$x$$\n",
            "<https://example.com/$a$> 와 [a](/x?$b$ \"$c$\")\n",
        ] {
            assert_eq!(for_the_site(text), text, "{text:?}");
        }
        assert_eq!(
            for_the_site("$x$ https://example.com/?$top=5 $y$\n"),
            "$$x$$ https://example.com/?$top=5 $$y$$\n"
        );
        assert_eq!(
            for_the_site("$x = https://a.b/c$ 끝\n"),
            "$$x = https://a.b/c$$ 끝\n"
        );
        assert_eq!(
            for_the_site("[https://a.b/$x$](/y)\n"),
            "[https://a.b/$$x$$](/y)\n"
        );
    }

    #[test]
    fn a_formula_over_lines_is_put_on_one() {
        assert_eq!(for_the_site("$a +\nb$ 는\n"), "$$a + b$$ 는\n");
        assert_eq!(for_the_site("> $a +\n> b$ 는\n"), "> $$a + b$$ 는\n");
        assert_eq!(
            for_the_site("- 글 $a +\n  b +\n  c$ 는\n"),
            "- 글 $$a + b + c$$ 는\n"
        );
        assert_eq!(for_the_site("$a +  \r\nb$\r\n"), "$$a + b$$\r\n");
        assert_eq!(for_the_site("글 $$a +\nb$$ 는\n"), "글 $$$a + b$$$ 는\n");
        // As TeX reads it, a `%` takes the rest of its line.
        assert_eq!(for_the_site("$a % 주석\nb$\n"), "$$a b$$\n");
        assert_eq!(for_the_site("$a \\% 주석\nb$\n"), "$$a \\% 주석 b$$\n");
    }

    #[test]
    fn a_formula_that_ends_with_a_dollar_gets_spaces() {
        assert_eq!(for_the_site("$a \\$$ 끝\n"), "$$ a \\$ $$ 끝\n");
        assert_eq!(
            for_the_site("$\\$a$ 와 $a\\\\$\n"),
            "$$\\$a$$ 와 $$a\\\\$$\n"
        );
    }

    #[test]
    fn formulas_that_touch_are_kept_apart() {
        assert_eq!(for_the_site("$a$$b$ 와\n"), "$$a$$&#8288;$$b$$ 와\n");
    }

    #[test]
    fn a_formula_in_a_caption_or_a_label_stays_as_written() {
        for text in [
            "![$z$ 값](b.png)\n",
            "[$a$]\n\n[$a$]: /x\n",
            "[$a$][]\n\n[$a$]: /x\n",
            "<img alt=\"$5 와 $x$\">\n",
        ] {
            assert_eq!(for_the_site(text), text, "{text:?}");
        }
    }

    #[test]
    fn blocks_code_and_tags_stay_as_written() {
        for text in [
            "$$\n$5 $6\n$$\n",
            "`$5` and `$$` and `$x$`\n\n```\n$6 $7 $$\n```\n\n    $8 $9\n",
            "<div>\n$5 and $$ $x$\n</div>\n",
        ] {
            assert_eq!(for_the_site(text), text, "{text:?}");
        }
    }

    #[test]
    fn display_math_on_a_line_of_its_own_becomes_a_block() {
        assert_eq!(for_the_site("$$a^2 + b^2$$\n"), "$$\na^2 + b^2\n$$\n");
        assert_eq!(
            for_the_site("글\n\n$$ x $$  \n\n글\n"),
            "글\n\n$$\nx\n$$  \n\n글\n"
        );
        assert_eq!(
            for_the_site("- $$x$$\n- 다음\n"),
            "- $$\n  x\n  $$\n- 다음\n"
        );
        assert_eq!(for_the_site("> $$x$$\n"), "> $$\n> x\n> $$\n");
        assert_eq!(for_the_site("> - $$x$$\n"), "> - $$\n>   x\n>   $$\n");
        assert_eq!(
            for_the_site("1. $$x$$\n\n   글\n"),
            "1. $$\n   x\n   $$\n\n   글\n"
        );
        // The lines of a footnote stand four columns in, whatever its label.
        assert_eq!(for_the_site("[^1]: $$x$$\n"), "[^1]: $$\n    x\n    $$\n");
        assert_eq!(
            for_the_site("[^긴-이름]: $$x$$\n"),
            "[^긴-이름]: $$\n    x\n    $$\n"
        );
        assert_eq!(
            for_the_site("> [^1]:  $$x$$\n"),
            "> [^1]:  $$\n>     x\n>     $$\n"
        );
        assert_eq!(for_the_site("$$x$$\r\n"), "$$\r\nx\r\n$$\r\n");
        assert_eq!(for_the_site("$$x$$"), "$$\nx\n$$");
    }

    #[test]
    fn math_beside_the_dollars_of_a_block_gets_a_line_of_its_own() {
        assert_eq!(for_the_site("$$ a\nb\n$$\n"), "$$\na\nb\n$$\n");
        assert_eq!(for_the_site("$$\na\nb$$\n"), "$$\na\nb\n$$\n");
        assert_eq!(
            for_the_site("$$\\begin{aligned}\na &= b\n\\end{aligned}$$\n\n글\n"),
            "$$\n\\begin{aligned}\na &= b\n\\end{aligned}\n$$\n\n글\n"
        );
        assert_eq!(for_the_site("> $$a\n> b$$\n"), "> $$\n> a\n> b\n> $$\n");
        assert_eq!(for_the_site("- $$a\n  b$$\n"), "- $$\n  a\n  b\n  $$\n");
        assert_eq!(
            for_the_site("[^1]: $$a\n    b$$\n"),
            "[^1]: $$\n    a\n    b\n    $$\n"
        );
        assert_eq!(for_the_site("$$a\r\nb$$\r\n"), "$$\r\na\r\nb\r\n$$\r\n");
        // A block that is closed by a line of `$$`, or by nothing.
        assert_eq!(for_the_site("$$ a\nx $y$\n$$\n"), "$$\na\nx $y$\n$$\n");
        assert_eq!(for_the_site("$$ a\nx $y$\n"), "$$\na\nx $y$\n");
    }

    #[test]
    fn display_math_over_the_lines_of_its_paragraph_becomes_a_block() {
        // A footnote whose second line stands at the margin.
        assert_eq!(
            for_the_site("[^긴-이름]: $$\\begin{array}{c} a \\\\\nb \\end{array}$$\n"),
            "[^긴-이름]: $$\n    \\begin{array}{c} a \\\\\n    b \\end{array}\n    $$\n"
        );
        assert_eq!(for_the_site("> $$a\nb$$\n"), "> $$\n> a\n> b\n> $$\n");
        assert_eq!(for_the_site("- $$a\nb$$\n"), "- $$\n  a\n  b\n  $$\n");
        assert_eq!(
            for_the_site("[^1]: $$ a\nb\n$$\n"),
            "[^1]: $$\n    a\n    b\n    $$\n"
        );
    }

    #[test]
    fn display_math_between_the_lines_of_a_paragraph_becomes_a_block() {
        assert_eq!(for_the_site("글\n$$x$$\n글\n"), "글\n$$\nx\n$$\n글\n");
        assert_eq!(
            for_the_site("> 글\n> $$x$$\n> 글\n"),
            "> 글\n> $$\n> x\n> $$\n> 글\n"
        );
        assert_eq!(
            for_the_site("- 글\n  $$x$$\n  글\n"),
            "- 글\n  $$\n  x\n  $$\n  글\n"
        );
        assert_eq!(for_the_site("- $$x$$\n  글\n"), "- $$\n  x\n  $$\n  글\n");
    }

    #[test]
    fn display_math_that_shares_its_line_with_words_is_written_between_three() {
        for (text, written) in [
            ("글 $$x$$ 글\n", "글 $$$x$$$ 글\n"),
            ("$$x$$ 글\n", "$$$x$$$ 글\n"),
            ("글 $$x$$\n", "글 $$$x$$$\n"),
            ("$$x$$ $$y$$\n", "$$$x$$$ $$$y$$$\n"),
            ("- [ ] $$x$$\n", "- [ ] $$$x$$$\n"),
            // In a quote, a list item and a footnote, as in a paragraph.
            ("> 글 $$x$$ 글\n", "> 글 $$$x$$$ 글\n"),
            ("- 글 $$x$$ 글\n", "- 글 $$$x$$$ 글\n"),
            ("[^1]: 글 $$x$$ 글\n", "[^1]: 글 $$$x$$$ 글\n"),
            // Over lines, with words before it: put on one line.
            ("글 $$a\nb$$\n", "글 $$$a b$$$\n"),
            // A `$` of its own, and one at its end.
            (
                "글 $$a \\text{ if $b$ } c$$\n",
                "글 $$$a \\text{ if $b$ } c$$$\n",
            ),
            ("글 $$a \\$$$ 글\n", "글 $$$ a \\$ $$$ 글\n"),
            // Beside a formula of the line.
            ("$a$$$b$$ 글\n", "$$a$$&#8288;$$$b$$$ 글\n"),
        ] {
            assert_eq!(for_the_site(text), written, "{text:?}");
        }
    }

    #[test]
    fn display_math_in_a_heading_a_cell_or_emphasis_stays_part_of_its_line() {
        for text in [
            "# $$x$$\n",
            "## 글 $$x$$ 글\n",
            "$$x$$\n===\n",
            "| $$x$$ |\n| - |\n",
            "| 글 $$x$$ 글 |\n| - |\n",
            "**$$x$$**\n",
            "**글 $$x$$ 글**\n",
            "*글\n$$x$$\n글*\n",
            "[글 $$x$$ 글](https://example.com/)\n",
        ] {
            assert_eq!(for_the_site(text), text, "{text:?}");
        }
    }

    #[test]
    fn a_formula_of_the_line_is_never_written_between_three() {
        for text in ["글 $x$ 글\n", "$x$ 글\n", "- $x$\n", "> $x$ 와 $y$\n"] {
            let written = for_the_site(text);
            assert!(!written.contains("$$$"), "{text:?} -> {written:?}");
        }
    }

    /// Pieces that make math, money, code and containers, in any order.
    fn anything() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            prop_oneof![
                6 => Just("$"),
                2 => Just("$$"),
                3 => Just("5"),
                3 => Just("x"),
                3 => Just(" "),
                4 => Just("\n"),
                1 => Just("\r\n"),
                2 => Just("\\"),
                2 => Just("`"),
                1 => Just("```"),
                1 => Just("~~~"),
                1 => Just("{"),
                1 => Just("}"),
                1 => Just("> "),
                1 => Just("- "),
                1 => Just("1. "),
                1 => Just("    "),
                1 => Just("\t"),
                1 => Just("|"),
                1 => Just("| - | - |"),
                1 => Just("# "),
                1 => Just("[["),
                1 => Just("]]"),
                1 => Just("["),
                1 => Just("](x)"),
                1 => Just("<b>"),
                1 => Just("<div>"),
                1 => Just("https://a.b/"),
                1 => Just("www.a.b/"),
                1 => Just("=="),
                1 => Just("*"),
                1 => Just("("),
                1 => Just(")"),
                1 => Just("글"),
            ],
            0..40,
        )
        .prop_map(|pieces| pieces.concat())
    }

    /// The lines of `text` that open a block of math on the site and cannot
    /// close one: `$$` first, no `$` after it, and words.
    fn lines_that_only_open(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|line| {
                let rest = &line[flow_start(line)..];
                let signs = rest.bytes().take_while(|byte| *byte == b'$').count();
                signs >= 2 && !rest[signs..].contains('$') && !rest[signs..].trim().is_empty()
            })
            .collect()
    }

    /// `text` without what `for_the_site` adds or takes away.
    fn without_the_signs(text: &str) -> String {
        text.replace(BETWEEN_FORMULAS, "")
            .chars()
            .filter(|ch| !matches!(ch, '$' | '\\' | '>') && !ch.is_whitespace())
            .collect()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        /// Whatever the text: every range lies in it, code and math do not
        /// overlap, and a `$` that is a character lies in neither.
        #[test]
        fn a_reading_fits_its_text(text in anything()) {
            let reading = reading(&text);
            let mut pieces: Vec<&Range<usize>> = reading.code.iter().chain(&reading.math).collect();
            pieces.sort_by_key(|piece| piece.start);
            for piece in &pieces {
                prop_assert!(piece.start < piece.end && piece.end <= text.len());
                prop_assert!(text.is_char_boundary(piece.start) && text.is_char_boundary(piece.end));
                prop_assert!(!text[(*piece).clone()].contains('\n'));
            }
            for pair in pieces.windows(2) {
                prop_assert!(pair[0].end <= pair[1].start);
            }
            for span in &reading.spans {
                prop_assert!(text[span.range.clone()].starts_with('$'));
                prop_assert!(text[span.range.clone()].ends_with('$'));
                if !span.display {
                    let after = text.as_bytes().get(span.range.end);
                    prop_assert!(!after.is_some_and(u8::is_ascii_digit));
                }
            }
            for at in &reading.plain_dollars {
                prop_assert_eq!(text.as_bytes()[*at], b'$');
                prop_assert!(!pieces.iter().any(|piece| piece.contains(at)));
                prop_assert!(!reading.spans.iter().any(|span| span.range.contains(at)));
            }
        }

        /// Whatever the text: writing it for the site changes `$` signs,
        /// backslashes and white space, and nothing else.
        #[test]
        fn only_the_signs_change(text in anything()) {
            prop_assert_eq!(without_the_signs(&for_the_site(&text)), without_the_signs(&text));
        }

        /// Whatever the text: no line comes to open a block of math that
        /// opened none before. Such a line would take everything after it.
        #[test]
        fn no_line_comes_to_open_a_block(text in anything()) {
            let written = for_the_site(&text);
            let before = lines_that_only_open(&text);
            for line in lines_that_only_open(&written) {
                prop_assert!(before.contains(&line), "{:?} in {:?}", line, written);
            }
        }
    }
}
