//! Text the author hid in the vault never reaches a published artifact.
//!
//! Obsidian hides `%%…%%` comments and HTML comments from readers. Every
//! artifact (post bodies, embeds of other notes, the search index, previews,
//! backlinks, the graph) is derived from the note text held in the index, so
//! the scan removes them once, as it reads each note (`scanner::read_note`).
//! Anything derived later cannot bring them back.
//!
//! # What counts as hidden
//!
//! Obsidian's two views do not always end a comment in the same place. The
//! editor dims a comment from its `%%` to the next `%%`, wherever the two
//! sit. Reading view pairs the markers of one line, and reads a `%%` that
//! starts a line as a block comment up to the next `%%`. The author may have
//! looked at either view, so text that either view treats as a comment is
//! hidden here.
//!
//! Where the two views part ways, the note is hidden from that comment to its
//! end and a warning names the line (`Reason`). A note that is cut short gets
//! noticed and fixed. A comment that was published does not come back.
//!
//! The rules, the sources behind them and what was not checked in the app
//! itself are in `docs/authoring/obsidian-syntax.md`.

use std::ops::Range;
use std::path::Path;

use crate::code::{code_map, evident_on_its_line};

const PERCENT: &str = "%%";
const HTML_OPEN: &str = "<!--";
const HTML_CLOSE: &str = "-->";

/// A note body with its hidden text removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stripped {
    pub text: String,
    /// Set when the note was hidden from some line to its end.
    pub notice: Option<Notice>,
}

/// The line from which the rest of a note was hidden, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notice {
    /// Line of the text given to `strip`, counted from 1.
    pub line: usize,
    pub reason: Reason,
}

/// Why the rest of a note was hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// A `%%` that starts its line has no closing `%%`. Obsidian hides the
    /// rest of the note too.
    UnclosedComment,
    /// A `<!--` has no `-->`.
    UnclosedHtmlComment,
    /// A `%%` that does not start its line has no closing `%%`. The editor
    /// dims the rest of the note; reading view may show all of it.
    UnclosedAfterText,
    /// A comment that does not start its line would close at a `%%` that
    /// reading view may read as the start of another comment.
    CloserMayOpen,
    /// A backtick or a code fence inside the comment is still open at the
    /// next `%%`. The editor reads on past that `%%`; reading view stops
    /// there.
    CodeOpenInComment,
    /// The `%%` that would close the comment has a backslash before it.
    EscapedCloser,
    /// The marker sits in inline code that runs over more than one line.
    /// Readers do not always end a paragraph in the same place, so they do
    /// not always see such a span.
    CodeOverLines,
    /// The marker sits in inline code that is code only while its line is
    /// read together with the lines around it: on its own, or as a row of a
    /// table, the line pairs its backticks another way.
    CodeOnlyInContext,
    /// The marker is code by one reading of the `$` signs in the note and
    /// not code by another (`code::code_map`).
    MathOrCode,
    /// With a comment gone, the text before it and the text after it join
    /// into a marker that neither held alone: `%<!-- -->%`.
    JoinedMarker,
    /// Comments and code kept changing each other's reading.
    Unsettled,
}

impl Reason {
    /// The reason as it is printed after `hid the rest of the note:`.
    pub fn message(self) -> &'static str {
        match self {
            Reason::UnclosedComment => "a comment that starts with %% is never closed",
            Reason::UnclosedHtmlComment => "an HTML comment is never closed",
            Reason::UnclosedAfterText => {
                "a %% that does not start its line is never closed; Obsidian's editor reads a comment to the end of the note, its reading view may read none"
            }
            Reason::CloserMayOpen => {
                "a comment does not start its line, and the %% that should close it could open a comment of its own; Obsidian's editor and reading view end it in different places"
            }
            Reason::CodeOpenInComment => {
                "a comment holds a backtick or a code fence that is still open at the next %%; Obsidian's editor and reading view end it in different places"
            }
            Reason::EscapedCloser => "the %% that should close a comment has a backslash before it",
            Reason::CodeOverLines => {
                "a comment marker sits in inline code that runs over more than one line"
            }
            Reason::CodeOnlyInContext => {
                "a comment marker sits in inline code that is not code when its line is read on its own or as a table row"
            }
            Reason::MathOrCode => {
                "a comment marker sits in code that is code by one reading of the $ signs in the note and math or text by another"
            }
            Reason::JoinedMarker => {
                "with a comment removed, the text on its two sides joins into a new comment marker"
            }
            Reason::Unsettled => "its comments could not be told apart from its code",
        }
    }
}

/// The exact warning line for a note whose rest was hidden. `line` is the
/// line in the file.
pub fn hidden_rest_warning(path: &Path, line: usize, reason: Reason) -> String {
    format!(
        "warning: {}:{line}: hid the rest of the note: {}",
        path.display(),
        reason.message()
    )
}

/// Remove Obsidian comments and HTML comments from a note body.
///
/// See `strip` for the rules. This form drops the notice.
pub fn strip_comments(content: &str) -> String {
    strip(content).text
}

/// Remove Obsidian comments and HTML comments from a note body (no
/// frontmatter), and say whether the rest of the note had to be hidden.
///
/// Markers are text in two places only: on the lines of a fenced code block
/// (backticks or tildes, also in a quote or a list item) and inside inline
/// code that stays on one line and is code however that line is read (see
/// below). A `%%` with a backslash before it is text as well. Everywhere
/// else:
///
/// - `<!--` hides up to the next `-->`.
/// - `%%` with another `%%` later on the same line hides that pair.
/// - `%%` at the start of a line (spaces and tabs aside) hides up to the next
///   `%%`, on any line.
/// - `%%` after a quote marker or a list marker hides up to the next `%%`,
///   unless that one starts a line or shares its line with another `%%`.
/// - `%%` after other text hides up to the next `%%` when that one also
///   follows text on its line and is alone on it.
///
/// Any other shape, and any comment whose end the two views of Obsidian place
/// differently, hides the rest of the note (`Reason`).
///
/// A comment inside one line leaves the rest of the line in place. A comment
/// over several lines joins what is left of its first and last line, and
/// leaves no line behind when nothing but spaces is left.
///
/// Where this reads a note differently from Obsidian, or cannot tell how
/// Obsidian reads it, it hides more:
///
/// - Markers inside a code block made by indentation alone, inside math and
///   inside a raw HTML block are still read as comments. So are markers in
///   the words after an opening code fence, and in code inside a wikilink's
///   alias or an image's caption.
/// - A `<!--` that never closes hides the rest of the note even in the middle
///   of a line, where a browser would show it as text. A backslash before a
///   `<!--` does not make it text.
/// - Code that only one reading of the note's `$` signs sees is not trusted
///   (`code::code_map`): a marker inside it hides the rest of the note.
/// - Inline code is trusted only when its line gives the same code without
///   the lines around it, and as one cell of a table when a row of dashes is
///   near (`code::evident_on_its_line`). Inline code that runs over more
///   than one line is not trusted at all. Readers of Markdown do not end
///   paragraphs and table cells in the same places, so such code is code to
///   some of them only. A marker inside it hides the rest of the note.
/// - When removing a comment puts the text on its two sides together into a
///   new marker, the rest of the note is hidden from there.
pub fn strip(content: &str) -> Stripped {
    let markers = content.matches(PERCENT).count() + content.matches(HTML_OPEN).count();
    strip_within(content, 16 + 4 * markers)
}

/// `strip`, giving up after `limit` comments.
///
/// Removing a comment can change what is code before it (a table row that
/// becomes valid splits the code span in its header), which sends the search
/// back. The search cannot go back forever, because each return hides an
/// earlier marker than before; the limit only bounds how long a hostile note
/// can keep it busy. Past the limit the note is hidden from its first
/// comment on.
fn strip_within(content: &str, limit: usize) -> Stripped {
    let lines = line_ranges(content);
    let mut cuts: Vec<Cut> = Vec::new();

    if content.contains(PERCENT) || content.contains(HTML_OPEN) {
        let mut found = 0;
        loop {
            // What the site would be given now, and where its code is.
            let view = emit(content, &lines, &cuts);
            let shield = Shield::of(&view.text);
            let found_opener = first_opener(content, &cuts, &view, &shield)
                .or_else(|| joined_marker(&view, &shield));
            let Some((at, opener)) = found_opener else {
                break;
            };
            found += 1;
            if found > limit {
                let from = cuts.first().map_or(at, |cut| cut.range.start.min(at));
                cuts.clear();
                cuts.push(Cut::rest(from, content, Reason::Unsettled));
                continue;
            }
            // Usually `at` lies after every comment found so far. When it lies
            // before some, they were found with this marker read as code, so
            // they are found again from here.
            cuts.retain(|cut| cut.range.end <= at);
            cuts.push(match opener {
                Opener::Percent => percent_cut(content, &lines, &cuts, at),
                Opener::Html => html_cut(content, at),
                Opener::InCodeOverLines => Cut::rest(at, content, Reason::CodeOverLines),
                Opener::InCodeOnlyInContext => Cut::rest(at, content, Reason::CodeOnlyInContext),
                Opener::InDisputedCode => Cut::rest(at, content, Reason::MathOrCode),
                Opener::Joined => Cut::rest(at, content, Reason::JoinedMarker),
            });
        }
    }

    let notice = cuts.last().and_then(|cut| {
        cut.rest.map(|reason| Notice {
            line: line_index(&lines, cut.range.start) + 1,
            reason,
        })
    });
    Stripped {
        text: emit(content, &lines, &cuts).text,
        notice,
    }
}

/// One hidden stretch of the note.
#[derive(Debug, Clone)]
struct Cut {
    range: Range<usize>,
    /// Set when the stretch runs to the end of the note because its comment
    /// has no agreed end.
    rest: Option<Reason>,
}

impl Cut {
    fn closed(range: Range<usize>) -> Self {
        Cut { range, rest: None }
    }

    fn rest(from: usize, content: &str, reason: Reason) -> Self {
        Cut {
            range: from..content.len(),
            rest: Some(reason),
        }
    }
}

/// A marker that opens hidden text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opener {
    Percent,
    Html,
    /// A marker inside inline code that runs over more than one line.
    InCodeOverLines,
    /// A marker inside inline code that its line alone does not give.
    InCodeOnlyInContext,
    /// A marker inside code that only one reading of the note's math sees.
    InDisputedCode,
    /// A marker made of text from both sides of a removed comment.
    Joined,
}

/// The first marker that is visible, is not code and is not escaped.
fn first_opener(
    content: &str,
    cuts: &[Cut],
    view: &View,
    shield: &Shield,
) -> Option<(usize, Opener)> {
    let mut percent = Finder::new(PERCENT);
    let mut html = Finder::new(HTML_OPEN);
    let mut cut = 0;
    let mut from = 0;

    loop {
        let next_percent = percent.at_or_after(content, from);
        let next_html = html.at_or_after(content, from);
        let (at, is_percent) = match (next_percent, next_html) {
            (Some(percent), Some(html)) if html < percent => (html, false),
            (Some(percent), _) => (percent, true),
            (None, Some(html)) => (html, false),
            (None, None) => return None,
        };

        while cut < cuts.len() && cuts[cut].range.end <= at {
            cut += 1;
        }
        if let Some(hidden) = cuts.get(cut)
            && hidden.range.start <= at
        {
            from = hidden.range.end;
            continue;
        }

        // A visible marker is always on a line that was kept.
        let position = view.position_of(at);
        let cover = position.map_or(Cover::None, |position| shield.cover(position));
        // The backslashes that count are the ones the published text has
        // before the marker: a comment removed just before it may have left
        // one more there.
        let escaped = || position.is_some_and(|position| is_escaped(&view.text, position));
        match (is_percent, cover) {
            (true, Cover::Code) => from = at + PERCENT.len(),
            (false, Cover::Code) => from = at + HTML_OPEN.len(),
            (_, Cover::CodeOverLines) => return Some((at, Opener::InCodeOverLines)),
            // Only the first `%` is escaped: `\%%%` still holds a marker.
            // In code that one reading sees and another does not, the
            // backslash is text by one and an escape by the other, and the
            // `%%` is text by both.
            (true, Cover::None | Cover::Disputed | Cover::CodeOnlyInContext) if escaped() => {
                from = at + 1;
            }
            (_, Cover::Disputed) => return Some((at, Opener::InDisputedCode)),
            (_, Cover::CodeOnlyInContext) => return Some((at, Opener::InCodeOnlyInContext)),
            (true, Cover::None) => return Some((at, Opener::Percent)),
            (false, Cover::None) => return Some((at, Opener::Html)),
        }
    }
}

/// The first marker of the published text that no part of the note holds in
/// one piece: its characters stood on the two sides of a removed comment. A
/// second pass over the published text would take it for a comment, so the
/// note is hidden from where it starts.
fn joined_marker(view: &View, shield: &Shield) -> Option<(usize, Opener)> {
    let text = view.text.as_bytes();
    for pair in view.segments.windows(2) {
        let joint = pair[1].emitted;
        if pair[0].emitted + pair[0].len != joint {
            // A line ending lies between the two pieces.
            continue;
        }
        for marker in [PERCENT, HTML_OPEN] {
            for before in (1..marker.len()).rev() {
                let Some(start) = joint.checked_sub(before) else {
                    continue;
                };
                if !text[start..].starts_with(marker.as_bytes()) {
                    continue;
                }
                let is_text = match shield.cover(start) {
                    Cover::Code => true,
                    Cover::CodeOverLines => false,
                    Cover::None | Cover::Disputed | Cover::CodeOnlyInContext => {
                        marker == PERCENT && is_escaped(&view.text, start)
                    }
                };
                if !is_text && let Some(original) = view.original_of(start) {
                    return Some((original, Opener::Joined));
                }
            }
        }
    }
    None
}

/// Finds one marker, searching again only when asked past its last find.
struct Finder {
    needle: &'static str,
    next: Option<usize>,
    exhausted: bool,
}

impl Finder {
    fn new(needle: &'static str) -> Self {
        Finder {
            needle,
            next: None,
            exhausted: false,
        }
    }

    fn at_or_after(&mut self, content: &str, from: usize) -> Option<usize> {
        if self.exhausted {
            return None;
        }
        if self.next.is_none_or(|at| at < from) {
            self.next = content
                .get(from..)
                .and_then(|rest| rest.find(self.needle))
                .map(|offset| from + offset);
            self.exhausted = self.next.is_none();
        }
        self.next
    }
}

/// Whether the character at `at` has an odd number of backslashes before it.
fn is_escaped(content: &str, at: usize) -> bool {
    let backslashes = content.as_bytes()[..at]
        .iter()
        .rev()
        .take_while(|byte| **byte == b'\\')
        .count();
    backslashes % 2 == 1
}

/// Where a `%%` sits on its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Nothing but spaces and tabs before it.
    LineStart,
    /// Only quote markers and list markers before it.
    AfterContainer,
    /// Other text before it.
    AfterText,
}

/// The stretch hidden by the `%%` at `at`.
fn percent_cut(content: &str, lines: &[Range<usize>], cuts: &[Cut], at: usize) -> Cut {
    let line = &lines[line_index(lines, at)];
    let place = opener_place(content, line, cuts, at);
    let body_start = at + PERCENT.len();

    let Some(close) = content[body_start..]
        .find(PERCENT)
        .map(|offset| body_start + offset)
    else {
        let reason = match place {
            Place::LineStart => Reason::UnclosedComment,
            _ => Reason::UnclosedAfterText,
        };
        return Cut::rest(at, content, reason);
    };
    if is_escaped(content, close) {
        return Cut::rest(at, content, Reason::EscapedCloser);
    }
    if leaves_code_open(&content[body_start..close]) {
        return Cut::rest(at, content, Reason::CodeOpenInComment);
    }

    let end = close + PERCENT.len();
    // Both views hide a pair on one line, and a block comment from the start
    // of a line to the next marker.
    if close < line.end || place == Place::LineStart {
        return Cut::closed(at..end);
    }

    // The editor hides up to `close` whatever comes next. Reading view agrees
    // only if it does not read `close` as an opening marker: one that starts
    // a line opens a block comment, one with a partner on its line hides that
    // pair. After a quote or list marker, reading view may or may not read a
    // block comment, so both the opening and the closing marker count as
    // possible openers there.
    let close_line = &lines[line_index(lines, close)];
    let close_place = place_after(&content[close_line.start..close]);
    let shares_line = content[end..close_line.end].contains(PERCENT);
    let agreed = !shares_line
        && match place {
            Place::AfterContainer => close_place != Place::LineStart,
            _ => close_place == Place::AfterText,
        };
    if agreed {
        Cut::closed(at..end)
    } else {
        Cut::rest(at, content, Reason::CloserMayOpen)
    }
}

/// Where the opening `%%` at `at` sits, going by what is left of its line
/// once the comments before it are gone.
fn opener_place(content: &str, line: &Range<usize>, cuts: &[Cut], at: usize) -> Place {
    if content[line.start..at].trim().is_empty() {
        return Place::LineStart;
    }
    let mut visible = String::new();
    let mut position = line.start;
    for cut in cuts.iter().filter(|cut| cut.range.end > line.start) {
        if cut.range.start > position {
            visible.push_str(&content[position..cut.range.start]);
        }
        position = cut.range.end;
    }
    visible.push_str(&content[position..at]);
    match place_after(&visible) {
        // The line itself starts with a comment that already ended.
        Place::LineStart => Place::AfterContainer,
        place => place,
    }
}

/// Where a `%%` sits when `prefix` is the text before it on its line.
fn place_after(prefix: &str) -> Place {
    if prefix.trim().is_empty() {
        Place::LineStart
    } else if is_container_prefix(prefix) {
        Place::AfterContainer
    } else {
        Place::AfterText
    }
}

/// Whether `prefix` holds nothing but quote markers and list markers.
fn is_container_prefix(prefix: &str) -> bool {
    let mut rest = prefix.trim_start();
    while !rest.is_empty() {
        let after = match rest.strip_prefix('>') {
            Some(after) => after,
            None => match after_list_marker(rest) {
                Some(after) => after,
                None => return false,
            },
        };
        rest = after.trim_start();
    }
    true
}

/// The text after a list marker (`-`, `*`, `+`, `1.`, `1)`) or a task box
/// (`[ ]`, `[x]`) at the start of `text`. Each must be followed by a space.
fn after_list_marker(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let marker_len = match bytes.first()? {
        b'-' | b'*' | b'+' => 1,
        b'[' if bytes.get(2) == Some(&b']') => 3,
        b'0'..=b'9' => {
            let digits = bytes
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if digits > 9 || !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            digits + 1
        }
        _ => return None,
    };
    // `get` also refuses a task box whose middle is not one ASCII character.
    let after = text.get(marker_len..)?;
    after.starts_with([' ', '\t']).then_some(after)
}

/// Whether the body of a comment leaves code open where the comment would
/// close: a code fence without its closing fence, or a run of backticks
/// without its partner. The editor reads such a comment past the next `%%`.
fn leaves_code_open(body: &str) -> bool {
    let mut fence: Option<Fence> = None;
    let mut open_run: Option<usize> = None;

    for (index, line) in body.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        // The first piece continues the line of the opening marker, so no
        // fence can start in it.
        let whole_line = index > 0;
        if let Some(open) = &fence {
            if whole_line && closes_fence(line, open) {
                fence = None;
            }
            continue;
        }
        if whole_line && let Some(open) = opening_fence(line) {
            fence = Some(open);
            continue;
        }

        let bytes = line.as_bytes();
        let mut pos = 0;
        while pos < bytes.len() {
            match bytes[pos] {
                // An escaped backtick opens nothing.
                b'\\' if open_run.is_none() => pos += 2,
                b'`' => {
                    let run = run_length(&line[pos..], b'`');
                    open_run = match open_run {
                        None => Some(run),
                        Some(open) if open == run => None,
                        still_open => still_open,
                    };
                    pos += run;
                }
                _ => pos += 1,
            }
        }
    }

    fence.is_some() || open_run.is_some()
}

/// The stretch hidden by the `<!--` at `at`.
fn html_cut(content: &str, at: usize) -> Cut {
    // `<!-->` and `<!--->` are whole comments, so the closing marker may
    // begin inside the opening one.
    let from = at + 2;
    match content[from..].find(HTML_CLOSE) {
        Some(offset) => Cut::closed(at..from + offset + HTML_CLOSE.len()),
        None => Cut::rest(at, content, Reason::UnclosedHtmlComment),
    }
}

/// Where markers are text.
struct Shield {
    /// Fenced code blocks, from the line after the opening fence. The words
    /// after an opening fence are not code: no view shows them as such.
    fences: Vec<Code>,
    /// Inline code spans, those inside a caption or an alias left out.
    spans: Vec<Code>,
    /// Code that only the loose reading of the note's math sees.
    loose_only: Vec<Range<usize>>,
}

/// One piece of code.
struct Code {
    range: Range<usize>,
    /// Both readings of the note's math see it.
    agreed: bool,
    /// It runs over more than one line.
    over_lines: bool,
    /// Inline code on one line that the line alone gives as well
    /// (`code::evident_on_its_line`). Looked at only for code that holds a
    /// marker; true for everything else.
    evident: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cover {
    None,
    /// In a fenced code block, or in inline code on one line.
    Code,
    /// In inline code that runs over more than one line.
    CodeOverLines,
    /// In inline code on one line that the line alone does not give.
    CodeOnlyInContext,
    /// In code that only one reading of the note's math sees.
    Disputed,
}

impl Shield {
    fn of(text: &str) -> Self {
        let map = code_map(text);
        Shield {
            fences: map
                .blocks
                .into_iter()
                .filter(|block| block.fenced)
                .map(|block| {
                    let first_line = text[block.range.clone()]
                        .find('\n')
                        .map_or(block.range.len(), |newline| newline + 1);
                    Code {
                        range: block.range.start + first_line..block.range.end,
                        agreed: block.agreed,
                        over_lines: true,
                        evident: true,
                    }
                })
                .collect(),
            spans: map
                .spans
                .into_iter()
                .filter(|span| !span.in_caption)
                .map(|span| {
                    let code = &text[span.range.clone()];
                    let over_lines = code.contains('\n');
                    let holds_marker = code.contains(PERCENT) || code.contains(HTML_OPEN);
                    Code {
                        over_lines,
                        evident: over_lines
                            || !holds_marker
                            || evident_on_its_line(text, &span.range),
                        range: span.range,
                        agreed: span.agreed,
                    }
                })
                .collect(),
            loose_only: map.loose_only,
        }
    }

    fn cover(&self, position: usize) -> Cover {
        if let Some(fence) = holder(&self.fences, |code| &code.range, position) {
            return if fence.agreed {
                Cover::Code
            } else {
                Cover::Disputed
            };
        }
        if let Some(span) = holder(&self.spans, |code| &code.range, position) {
            return match (span.agreed, span.over_lines, span.evident) {
                (false, _, _) => Cover::Disputed,
                (true, true, _) => Cover::CodeOverLines,
                (true, false, false) => Cover::CodeOnlyInContext,
                (true, false, true) => Cover::Code,
            };
        }
        if holder(&self.loose_only, |range| range, position).is_some() {
            return Cover::Disputed;
        }
        Cover::None
    }
}

/// The item whose range holds `position`, in a list sorted by range start
/// whose ranges do not overlap.
fn holder<T>(items: &[T], range: impl Fn(&T) -> &Range<usize>, position: usize) -> Option<&T> {
    items
        .partition_point(|item| range(item).start <= position)
        .checked_sub(1)
        .map(|index| &items[index])
        .filter(|item| position < range(item).end)
}

/// The byte range of each line, as `str::lines` splits them.
fn line_ranges(content: &str) -> Vec<Range<usize>> {
    let base = content.as_ptr() as usize;
    content
        .lines()
        .map(|line| {
            let start = line.as_ptr() as usize - base;
            start..start + line.len()
        })
        .collect()
}

/// Index of the line that holds the byte at `at`.
fn line_index(lines: &[Range<usize>], at: usize) -> usize {
    lines
        .partition_point(|line| line.start <= at)
        .saturating_sub(1)
}

/// The note without its hidden stretches.
struct View {
    text: String,
    /// Which stretch of the note each stretch of `text` came from.
    segments: Vec<Segment>,
}

struct Segment {
    original: usize,
    emitted: usize,
    len: usize,
}

impl View {
    /// Where the visible byte at `original` ended up in `text`.
    fn position_of(&self, original: usize) -> Option<usize> {
        let index = self
            .segments
            .partition_point(|segment| segment.original <= original)
            .checked_sub(1)?;
        let segment = &self.segments[index];
        (original < segment.original + segment.len)
            .then(|| segment.emitted + (original - segment.original))
    }

    /// Where the byte at `emitted` in `text` stood in the note. `None` for a
    /// line ending, which the note may not have had there.
    fn original_of(&self, emitted: usize) -> Option<usize> {
        let index = self
            .segments
            .partition_point(|segment| segment.emitted <= emitted)
            .checked_sub(1)?;
        let segment = &self.segments[index];
        (emitted < segment.emitted + segment.len)
            .then(|| segment.original + (emitted - segment.emitted))
    }
}

/// Write the note without `cuts`, which are sorted and do not overlap.
fn emit(content: &str, lines: &[Range<usize>], cuts: &[Cut]) -> View {
    let mut out = Output::with_capacity(content.len());
    // What was visible on the lines where a still-open comment began or
    // resumed. It is held until the comment closes, so the text around a
    // comment ends up on one line.
    let mut pending: Option<Vec<Range<usize>>> = None;
    let mut first_cut = 0;

    for line in lines {
        while first_cut < cuts.len() && cuts[first_cut].range.end <= line.start {
            first_cut += 1;
        }

        let mut visible: Vec<Range<usize>> = Vec::new();
        let mut position = line.start;
        // Whether a comment runs past the end of this line.
        let mut open = false;
        for (index, cut) in cuts.iter().enumerate().skip(first_cut) {
            if cut.range.start >= line.end && !(line.is_empty() && cut.range.start < line.start) {
                break;
            }
            if cut.range.start > position {
                visible.push(position..cut.range.start);
            }
            let runs_to_the_end = cut.rest.is_some() && index + 1 == cuts.len();
            if cut.range.end > line.end || runs_to_the_end {
                open = true;
                break;
            }
            position = cut.range.end;
        }
        if !open && position < line.end {
            visible.push(position..line.end);
        }

        if open {
            pending.get_or_insert_with(Vec::new).extend(visible);
        } else if let Some(mut joined) = pending.take() {
            joined.extend(visible);
            // A comment that took whole lines leaves no empty line behind.
            if !is_blank(content, &joined) {
                out.push_line(content, &joined, false);
            }
        } else {
            out.push_line(content, &visible, line.is_empty());
        }
    }

    if let Some(joined) = pending
        && !is_blank(content, &joined)
    {
        out.push_line(content, &joined, false);
    }

    out.finish(content.ends_with('\n'))
}

/// Whether the pieces hold nothing but white space.
fn is_blank(content: &str, pieces: &[Range<usize>]) -> bool {
    pieces
        .iter()
        .all(|piece| content[piece.clone()].trim().is_empty())
}

/// The kept lines, and what the ending rule needs to know about them.
struct Output {
    text: String,
    segments: Vec<Segment>,
    lines: usize,
    /// Whether the last kept line was an empty line in the note itself.
    last_was_blank: bool,
}

impl Output {
    fn with_capacity(capacity: usize) -> Self {
        Output {
            text: String::with_capacity(capacity),
            segments: Vec::new(),
            lines: 0,
            last_was_blank: false,
        }
    }

    fn push_line(&mut self, content: &str, pieces: &[Range<usize>], blank_in_note: bool) {
        for piece in pieces.iter().filter(|piece| !piece.is_empty()) {
            self.segments.push(Segment {
                original: piece.start,
                emitted: self.text.len(),
                len: piece.len(),
            });
            self.text.push_str(&content[piece.clone()]);
        }
        self.text.push('\n');
        self.lines += 1;
        self.last_was_blank = blank_in_note;
    }

    /// Empty lines at the end collapse to at most one newline. The note keeps
    /// its final newline if it had one. Without one it ends in a newline only
    /// when a comment took the last lines and left an empty line last. This
    /// is the earlier implementation's rule, kept so that posts published
    /// before come out byte for byte the same.
    fn finish(mut self, note_ended_with_newline: bool) -> View {
        self.text.truncate(self.text.trim_end_matches('\n').len());
        let final_newline = if note_ended_with_newline {
            self.lines > 0
        } else {
            self.lines >= 2 && self.last_was_blank
        };
        if final_newline {
            self.text.push('\n');
        }
        View {
            text: self.text,
            segments: self.segments,
        }
    }
}

/// A fenced code block's opening marker.
struct Fence {
    marker: u8,
    length: usize,
}

/// Length of the run of `marker` bytes at the start of `text`.
fn run_length(text: &str, marker: u8) -> usize {
    text.bytes().take_while(|byte| *byte == marker).count()
}

/// The line without its indentation and quote markers (`>`), which may sit
/// in front of a code fence in a quote, a callout or a list item.
fn without_container_prefix(line: &str) -> &str {
    let mut rest = line.trim_start();
    while let Some(after) = rest.strip_prefix('>') {
        rest = after.trim_start();
    }
    rest
}

/// The fence this line opens, if it opens one: three or more backticks or
/// tildes. A backtick fence cannot carry a backtick in its info string, which
/// is what tells it from inline code.
fn opening_fence(line: &str) -> Option<Fence> {
    let rest = without_container_prefix(line);
    let marker = match rest.as_bytes().first() {
        Some(b'`') => b'`',
        Some(b'~') => b'~',
        _ => return None,
    };
    let length = run_length(rest, marker);
    if length < 3 {
        return None;
    }
    if marker == b'`' && rest[length..].contains('`') {
        return None;
    }
    Some(Fence { marker, length })
}

/// Whether this line closes `open`: at least as many of the same marker and
/// nothing after them.
fn closes_fence(line: &str, open: &Fence) -> bool {
    let rest = without_container_prefix(line);
    let length = run_length(rest, open.marker);
    length >= open.length && rest[length..].trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::{Reason, strip, strip_comments, strip_within};

    /// The line and reason of the notice, if the rest of the note was hidden.
    fn notice(note: &str) -> Option<(usize, Reason)> {
        strip(note)
            .notice
            .map(|notice| (notice.line, notice.reason))
    }

    // --- Comments both views of Obsidian end in the same place ---

    #[test]
    fn inline_comment_leaves_the_rest_of_the_line() {
        assert_eq!(
            strip_comments("Visible %%hidden%% more.\n"),
            "Visible  more.\n"
        );
        assert_eq!(notice("Visible %%hidden%% more.\n"), None);
    }

    #[test]
    fn several_inline_comments_on_one_line() {
        assert_eq!(strip_comments("a %%x%% b %%y%% c"), "a  b  c");
    }

    #[test]
    fn text_after_an_inline_comment_at_the_line_start_stays() {
        assert_eq!(strip_comments("%%hidden%% _seen_\n"), " _seen_\n");
    }

    #[test]
    fn an_empty_comment_goes() {
        assert_eq!(strip_comments("a %%%% b\n"), "a  b\n");
    }

    #[test]
    fn block_comment_takes_its_lines() {
        assert_eq!(
            strip_comments("before\n\n%%\nhidden one\n\nhidden two\n%%\n\nafter\n"),
            "before\n\n\nafter\n"
        );
    }

    #[test]
    fn block_comment_with_text_on_its_marker_lines() {
        assert_eq!(
            strip_comments("%% hidden first\nhidden second %%\n\nseen\n"),
            "\nseen\n"
        );
        // What follows the closing marker stays.
        assert_eq!(
            strip_comments("%%\nhidden\n%% seen\nnext\n"),
            " seen\nnext\n"
        );
    }

    #[test]
    fn indented_block_comment() {
        assert_eq!(
            strip_comments("seen\n  %%\nhidden\n%%  \nafter\n"),
            "seen\nafter\n"
        );
        assert_eq!(notice("seen\n  %%\nhidden\n%%  \nafter\n"), None);
    }

    #[test]
    fn block_comment_inside_a_quote() {
        let note = "> seen\n> %%\n> hidden\n> %%\n> seen again\n";
        assert_eq!(strip_comments(note), "> seen\n> \n> seen again\n");
        assert_eq!(notice(note), None);
    }

    #[test]
    fn block_comment_inside_a_list_item() {
        // On the item's continuation lines, each marker starts its line.
        let note = "- item\n  %%\n  hidden\n  %%\n- next\n";
        assert_eq!(strip_comments(note), "- item\n- next\n");
        assert_eq!(notice(note), None);
    }

    #[test]
    fn comment_between_two_list_markers() {
        let note = "- [ ] %%a\n- [x] %% b\n1. next\n";
        assert_eq!(strip_comments(note), "- [ ]  b\n1. next\n");
        assert_eq!(notice(note), None);
        let numbered = "1. %%a\n2) %% b\n";
        assert_eq!(strip_comments(numbered), "1.  b\n");
        // A dash without a space is not a list marker.
        assert_eq!(notice("-%%a\n- %% b\n"), Some((1, Reason::CloserMayOpen)));
    }

    #[test]
    fn comment_from_mid_line_to_the_middle_of_a_later_line() {
        let note = "seen %%hidden start\nhidden end%% seen again\nnext\n";
        assert_eq!(strip_comments(note), "seen  seen again\nnext\n");
        assert_eq!(notice(note), None);
        // Blocks in between do not end it: the editor dims all of it.
        let over_blocks = "a %%b\n\n# Hidden heading\n\nc%% d\n";
        assert_eq!(strip_comments(over_blocks), "a  d\n");
        assert_eq!(notice(over_blocks), None);
    }

    #[test]
    fn code_inside_a_comment_that_closes_before_the_comment_does() {
        assert_eq!(
            strip_comments("%%see `foo` and ``a ` b`` here%% after\n"),
            " after\n"
        );
        assert_eq!(
            strip_comments("%%\n```js\ncode\n```\n~~~\nmore\n~~~\n%%\nafter\n"),
            "after\n"
        );
        assert_eq!(
            strip_comments("%%an escaped \\` tick%% after\n"),
            " after\n"
        );
    }

    #[test]
    fn unclosed_block_comment_hides_the_rest() {
        let note = "seen\n\n%%\nhidden\nmore hidden\n";
        assert_eq!(strip_comments(note), "seen\n");
        assert_eq!(notice(note), Some((3, Reason::UnclosedComment)));
    }

    // --- Markers that are text ---

    #[test]
    fn markers_in_a_backtick_fence_are_text() {
        let note =
            "```mermaid\n%%{init: {'theme': 'dark'}}%%\ngraph TD\n%% a mermaid comment\n```\n";
        assert_eq!(strip_comments(note), note);
        assert_eq!(notice(note), None);
    }

    #[test]
    fn markers_in_a_tilde_fence_are_text() {
        let note = "~~~text\n%%kept%% and <!-- kept -->\n~~~\n";
        assert_eq!(strip_comments(note), note);
    }

    #[test]
    fn markers_in_a_longer_fence_are_text() {
        let note = "````md\n```\n%%kept%%\n```\n````\n";
        assert_eq!(strip_comments(note), note);
    }

    #[test]
    fn markers_in_an_indented_or_quoted_fence_are_text() {
        let list = "- item\n\n  ```c\n  printf(\"%%d%%\");\n  ```\n";
        assert_eq!(strip_comments(list), list);
        let quote = "> ```c\n> printf(\"%%d%%\");\n> ```\n";
        assert_eq!(strip_comments(quote), quote);
    }

    #[test]
    fn a_fence_left_open_in_a_quote_ends_with_the_quote() {
        // The code block ends where the quote ends, so the comment after it
        // is a comment.
        assert_eq!(
            strip_comments("> ```js\n> code %%kept%%\n\n%%hidden%%\nafter\n"),
            "> ```js\n> code %%kept%%\n\n\nafter\n"
        );
    }

    #[test]
    fn a_fence_left_open_in_a_list_item_ends_with_the_item() {
        assert_eq!(
            strip_comments("- item\n\n  ```\n  code %%kept%%\nafter %%hidden%% end\n"),
            "- item\n\n  ```\n  code %%kept%%\nafter  end\n"
        );
    }

    #[test]
    fn a_quoted_fence_line_inside_a_fence_does_not_close_it() {
        // An example of a quoted code block, written inside a code block.
        let note = "```md\n> ```js\n> %%kept%%\n> ```\n```\nafter %%hidden%% end\n";
        assert_eq!(
            strip_comments(note),
            "```md\n> ```js\n> %%kept%%\n> ```\n```\nafter  end\n"
        );
    }

    #[test]
    fn markers_in_inline_code_are_text() {
        assert_eq!(
            strip_comments("write `%%note%%` to hide, %%hidden%% done\n"),
            "write `%%note%%` to hide,  done\n"
        );
        assert_eq!(strip_comments("``a ` %%kept%% ``\n"), "``a ` %%kept%% ``\n");
        assert_eq!(strip_comments("`<!-- kept -->`\n"), "`<!-- kept -->`\n");
    }

    #[test]
    fn inline_code_does_not_reach_into_another_block() {
        // The heading, the list item and the quote each start a new block, so
        // the backtick before them opens no code.
        assert_eq!(
            strip_comments("text `open\n# Heading %%hidden%% `close\n"),
            "text `open\n# Heading  `close\n"
        );
        assert_eq!(
            strip_comments("text `open\n- item %%hidden%% `close\n"),
            "text `open\n- item  `close\n"
        );
        assert_eq!(
            strip_comments("text `open\n> quote %%hidden%% `close\n"),
            "text `open\n> quote  `close\n"
        );
    }

    #[test]
    fn a_lone_backtick_is_text() {
        assert_eq!(
            strip_comments("5` tall %%hidden%%\n\n`later`\n"),
            "5` tall \n\n`later`\n"
        );
        assert_eq!(strip_comments("\\`%%hidden%%\\`\n"), "\\`\\`\n");
    }

    #[test]
    fn a_marker_with_a_backslash_is_text() {
        let note = "write \\%%like this\\%% to show the marks\n";
        assert_eq!(strip_comments(note), note);
        assert_eq!(notice(note), None);
        // Two backslashes are a backslash, not an escape.
        assert_eq!(strip_comments("a \\\\%%hidden%% b\n"), "a \\\\ b\n");
        // Only the first `%` is escaped.
        assert_eq!(strip_comments("100\\%%%hidden%% left\n"), "100\\% left\n");
    }

    // --- Where this hides more than Obsidian ---

    #[test]
    fn markers_in_a_block_made_by_indentation_are_still_comments() {
        assert_eq!(
            strip_comments("para\n\n    code %%hidden%% more\n\nafter\n"),
            "para\n\n    code  more\n\nafter\n"
        );
    }

    #[test]
    fn markers_in_math_are_still_comments() {
        assert_eq!(strip_comments("$a %%hidden%% c$\n"), "$a  c$\n");
    }

    #[test]
    fn markers_in_a_raw_html_block_are_still_comments() {
        assert_eq!(
            strip_comments("<div>\n`%%hidden%%`\n</div>\n"),
            "<div>\n``\n</div>\n"
        );
    }

    #[test]
    fn markers_in_code_inside_an_alias_or_a_caption_are_still_comments() {
        assert_eq!(
            strip_comments("[[Note|the `%%hidden%%` fn]] and ![[a.png|fig `%%hidden%%`]]\n"),
            "[[Note|the `` fn]] and ![[a.png|fig ``]]\n"
        );
        // The text of a Markdown link is Markdown: its code is code.
        let note = "[the `%%text%%` fn](https://example.com)\n";
        assert_eq!(strip_comments(note), note);
    }

    #[test]
    fn markers_after_an_opening_fence_are_not_code() {
        // The words after the fence name a language. They are not shown as
        // code, so a marker among them is read like any other.
        assert_eq!(
            strip_comments("```js %%hidden%%\n%%text%%\n```\n"),
            "```js \n%%text%%\n```\n"
        );
        let note = "~~~<!--\ncode\n~~~\nafter\n";
        assert_eq!(strip_comments(note), "~~~\n");
        assert_eq!(notice(note), Some((1, Reason::UnclosedHtmlComment)));
    }

    // --- Code that only one reading of the note's math sees ---

    #[test]
    fn a_code_block_after_a_closed_block_of_math_keeps_its_markers() {
        let note = "$$\nx = 1\n$$\n\n```\n%%text%% <!-- text -->\n```\nand `%%text%%`\n";
        assert_eq!(strip_comments(note), note);
        assert_eq!(notice(note), None);
    }

    #[test]
    fn a_fence_line_inside_a_block_of_math() {
        // One reading has a code block from the fence line to the end. The
        // other has math up to the second `$$` and a comment after it.
        let note = "$$\n```\n$$\n\n%%hidden%%\nafter\n";
        assert_eq!(strip_comments(note), "$$\n```\n$$\n");
        assert_eq!(notice(note), Some((5, Reason::MathOrCode)));
    }

    #[test]
    fn a_code_block_after_a_block_of_math_that_never_closes() {
        let note = "$$\nx\n\n```\n%%text%%\n```\nafter\n";
        assert_eq!(strip_comments(note), "$$\nx\n\n```\n");
        assert_eq!(notice(note), Some((5, Reason::MathOrCode)));
    }

    #[test]
    fn a_code_block_only_the_loose_reading_sees() {
        // Strict: the first fence line opens a block that the second closes,
        // and `a %%b%% c` is a paragraph. Loose: the math holds the first
        // fence line, and `a %%b%% c` is code.
        let note = "$$\n```\n$$\n\n```\na %%b%% c\n```\n";
        assert_eq!(strip_comments(note), "$$\n```\n$$\n\n```\na \n");
        assert_eq!(notice(note), Some((6, Reason::MathOrCode)));
    }

    #[test]
    fn inline_code_between_two_prices() {
        // The strict reading has no math here. The loose one reads math from
        // the first `$` to the second, around the code.
        let note = "cost $5 `%%text%%` and $10\nafter\n";
        assert_eq!(strip_comments(note), "cost $5 `\n");
        assert_eq!(notice(note), Some((1, Reason::MathOrCode)));
    }

    #[test]
    fn inline_code_beside_math_that_both_readings_see() {
        let note = "$x$ and `%%text%%` and $y$, `$%%text%%` too\n";
        assert_eq!(strip_comments(note), note);
        assert_eq!(notice(note), None);
    }

    #[test]
    fn an_html_comment_in_disputed_code() {
        let note = "$$\n```\n$$\n\n<!-- hidden -->\nafter\n";
        assert_eq!(strip_comments(note), "$$\n```\n$$\n");
        assert_eq!(notice(note), Some((5, Reason::MathOrCode)));
    }

    #[test]
    fn an_escaped_marker_in_disputed_code_is_text() {
        // Text by both readings: code in one, escaped in the other.
        let note = "cost $5 `\\%%` and $10\n";
        assert_eq!(strip_comments(note), note);
        assert_eq!(notice(note), None);
    }

    // --- Code that only one way of reading a line sees ---

    #[test]
    fn a_comment_below_a_fence_that_ends_in_a_tab() {
        // The tab does not keep the fence from closing its block.
        let note = "```\n%%text%%\n```\t\n%%hidden%%\nseen\n";
        assert_eq!(strip_comments(note), "```\n%%text%%\n```\t\n\nseen\n");
        assert_eq!(notice(note), None);
    }

    #[test]
    fn a_code_block_under_math_that_tildes_do_not_close() {
        // `$$~~~` closes no block of math for the site, which then reads the
        // code block as math. Here the block is code.
        let note = "$$\n$$~~~\n\n~~~\n%%text%%\n~~~\nafter\n";
        assert_eq!(strip_comments(note), "$$\n$$~~~\n\n~~~\n");
        assert_eq!(notice(note), Some((5, Reason::MathOrCode)));
    }

    #[test]
    fn a_marker_in_code_that_the_line_above_makes() {
        // With the line above, `%%c%%` is code. Alone, the line pairs its
        // first two backticks and `%%c%%` is a comment.
        let note = "x `y\nA ` b `%%c%%` z\nlast\n";
        assert_eq!(strip_comments(note), "x `y\nA ` b `\n");
        assert_eq!(notice(note), Some((2, Reason::CodeOnlyInContext)));
    }

    #[test]
    fn a_marker_in_code_that_a_table_would_cut() {
        let note = "intro\na ``|%%x%%`` b\n| - | - |\nlast\n";
        assert_eq!(strip_comments(note), "intro\na ``|\n");
        assert_eq!(notice(note), Some((2, Reason::CodeOnlyInContext)));
        // The same line with no row of dashes near it is one paragraph to
        // every reader.
        let plain = "intro\na ``|%%x%%`` b\nlast\n";
        assert_eq!(strip_comments(plain), plain);
        assert_eq!(notice(plain), None);
    }

    #[test]
    fn an_html_marker_in_code_that_a_table_would_cut() {
        let note = "intro\na ``|<!-- x`` b\n| - | - |\nlast\n";
        assert_eq!(strip_comments(note), "intro\na ``|\n");
        assert_eq!(notice(note), Some((2, Reason::CodeOnlyInContext)));
    }

    #[test]
    fn an_escaped_marker_in_such_code_is_text() {
        // Text by both readings: code in one, escaped in the other.
        let note = "intro\na ``|\\%%x`` b\n| - | - |\n";
        assert_eq!(strip_comments(note), note);
        assert_eq!(notice(note), None);
    }

    #[test]
    fn code_in_a_table_cell_keeps_its_markers() {
        let note = "| `%%text%%` | b |\n| - | - |\n| c | `<!-- text -->` |\n";
        assert_eq!(strip_comments(note), note);
        assert_eq!(notice(note), None);
    }

    // --- What removing a comment does to the text around it ---

    #[test]
    fn a_backslash_left_before_an_escaped_marker() {
        // In the note the marker has one backslash. With the HTML comment
        // gone it has two, which escape each other and not the marker.
        let note = "a \\<!-- x -->\\%% b\nafter\n";
        assert_eq!(strip_comments(note), "a \\\\\n");
        assert_eq!(notice(note), Some((1, Reason::UnclosedAfterText)));
    }

    #[test]
    fn two_percent_signs_joined_by_a_removed_comment() {
        let note = "a %<!-- x -->% b\nafter\n";
        assert_eq!(strip_comments(note), "a \n");
        assert_eq!(notice(note), Some((1, Reason::JoinedMarker)));
    }

    #[test]
    fn an_html_comment_opener_joined_by_a_removed_comment() {
        let note = "a <%%x%%!-- b -->\nafter\n";
        assert_eq!(strip_comments(note), "a \n");
        assert_eq!(notice(note), Some((1, Reason::JoinedMarker)));
    }

    // --- Comments the two views end in different places ---

    #[test]
    fn a_marker_after_text_that_never_closes() {
        // The editor dims everything after it. Reading view shows three
        // ordinary blocks.
        let note = "a %%open\n\n# Heading\n\ntext\n";
        assert_eq!(strip_comments(note), "a \n");
        assert_eq!(notice(note), Some((1, Reason::UnclosedAfterText)));
        let quoted = "> %%open\n> more\n";
        assert_eq!(strip_comments(quoted), "> \n");
        assert_eq!(notice(quoted), Some((1, Reason::UnclosedAfterText)));
    }

    #[test]
    fn a_closing_marker_that_starts_a_line() {
        // The editor ends the comment at the second marker. Reading view
        // shows the first as text and starts a block comment at the second.
        let note = "text %% inline\n%%\nafter\n\n# Heading\n";
        assert_eq!(strip_comments(note), "text \n");
        assert_eq!(notice(note), Some((1, Reason::CloserMayOpen)));
    }

    #[test]
    fn a_closing_marker_that_shares_its_line() {
        let note = "a %%b\nc %%d%% e\nafter\n";
        assert_eq!(strip_comments(note), "a \n");
        assert_eq!(notice(note), Some((1, Reason::CloserMayOpen)));
    }

    #[test]
    fn a_comment_after_text_that_closes_after_a_quote_marker() {
        let note = "a %%b\n> %% c\nafter\n";
        assert_eq!(strip_comments(note), "a \n");
        assert_eq!(notice(note), Some((1, Reason::CloserMayOpen)));
    }

    #[test]
    fn a_quoted_comment_that_closes_outside_the_quote() {
        let note = "> seen\n> %%\n> hidden\n%%\nafter\n";
        assert_eq!(strip_comments(note), "> seen\n> \n");
        assert_eq!(notice(note), Some((2, Reason::CloserMayOpen)));
    }

    #[test]
    fn a_list_item_that_opens_with_a_comment_closed_at_a_line_start() {
        // Reading view may show the first marker as text and start a block
        // comment at the second, which starts its line.
        let note = "- %%\n  hidden\n  %%\n- next\n";
        assert_eq!(strip_comments(note), "- \n");
        assert_eq!(notice(note), Some((1, Reason::CloserMayOpen)));
    }

    #[test]
    fn a_marker_after_a_comment_that_started_the_line() {
        // What is left before the second comment is only a space, yet the
        // line does not start with it.
        let note = "%%a%% %%b\nc\n%%\nafter\n";
        assert_eq!(strip_comments(note), "");
        assert_eq!(notice(note), Some((1, Reason::CloserMayOpen)));
    }

    #[test]
    fn a_backtick_left_open_inside_a_comment() {
        // Reading view ends the comment at the second marker. The editor
        // reads the backtick as code and goes on to the third.
        let note = "%%hello `world%%` comment continues? %% goodbye\n";
        assert_eq!(strip_comments(note), "");
        assert_eq!(notice(note), Some((1, Reason::CodeOpenInComment)));
        let lone = "seen %%costs 5` each%% after\n";
        assert_eq!(strip_comments(lone), "seen \n");
        assert_eq!(notice(lone), Some((1, Reason::CodeOpenInComment)));
    }

    #[test]
    fn a_code_fence_with_markers_inside_a_comment() {
        let note = "seen\n\n%%\nhidden\n```mermaid\n%%{init: {}}%%\ngraph TD\n```\nstill hidden\n%%\n\nafter\n";
        assert_eq!(strip_comments(note), "seen\n");
        assert_eq!(notice(note), Some((3, Reason::CodeOpenInComment)));
        let tildes = "%%\n~~~\n%%\n~~~\n%%\nafter\n";
        assert_eq!(strip_comments(tildes), "");
        assert_eq!(notice(tildes), Some((1, Reason::CodeOpenInComment)));
    }

    #[test]
    fn a_closing_marker_with_a_backslash() {
        let note = "seen %%a \\%% b%% c\n";
        assert_eq!(strip_comments(note), "seen \n");
        assert_eq!(notice(note), Some((1, Reason::EscapedCloser)));
    }

    #[test]
    fn a_marker_in_inline_code_that_runs_over_lines() {
        let note = "first\na `code %%kept\nstill%% code` b\n";
        assert_eq!(strip_comments(note), "first\na `code \n");
        assert_eq!(notice(note), Some((2, Reason::CodeOverLines)));
        // Inline code over lines without a marker is left alone.
        assert_eq!(
            strip_comments("a `code\nmore` %%hidden%% b\n"),
            "a `code\nmore`  b\n"
        );
    }

    #[test]
    fn an_html_marker_in_inline_code_that_runs_over_lines() {
        // Readers do not always end a paragraph in the same place, so the
        // span is not code to all of them.
        let note = "first\na `code <!--kept\nstill` b\nlast\n";
        assert_eq!(strip_comments(note), "first\na `code \n");
        assert_eq!(notice(note), Some((2, Reason::CodeOverLines)));
    }

    // --- HTML comments ---

    #[test]
    fn html_comment_on_one_line() {
        assert_eq!(strip_comments("seen <!-- hidden --> end\n"), "seen  end\n");
        assert_eq!(strip_comments("a <!--> b <!---> c\n"), "a  b  c\n");
    }

    #[test]
    fn html_comment_over_several_lines() {
        assert_eq!(
            strip_comments("seen\n<!--\nhidden\n-->\nafter\n"),
            "seen\nafter\n"
        );
        assert_eq!(
            strip_comments("seen <!-- hidden\nmore --> end\n"),
            "seen  end\n"
        );
    }

    #[test]
    fn unclosed_html_comment_hides_the_rest() {
        assert_eq!(strip_comments("seen\n<!-- hidden\nmore\n"), "seen\n");
        assert_eq!(
            notice("seen\n<!-- hidden\nmore\n"),
            Some((2, Reason::UnclosedHtmlComment))
        );
        // Also when it opens in the middle of a line.
        assert_eq!(strip_comments("seen <!-- hidden\nmore\n"), "seen \n");
    }

    #[test]
    fn one_kind_of_comment_inside_the_other() {
        assert_eq!(
            strip_comments("a <!-- %%x --> b %%y <!-- %% c\n"),
            "a  b  c\n"
        );
    }

    // --- Output rules ---

    #[test]
    fn line_endings_and_the_last_newline() {
        assert_eq!(strip_comments("a\r\nb %%x%%\r\n"), "a\nb \n");
        assert_eq!(strip_comments("a\n\n\n"), "a\n");
        assert_eq!(strip_comments("a"), "a");
        assert_eq!(strip_comments(""), "");
        assert_eq!(strip_comments("%%\nall hidden\n%%\n"), "");
        assert_eq!(strip_comments("seen %%hidden\nmore hidden"), "seen ");
    }

    #[test]
    fn korean_text_around_comments() {
        assert_eq!(
            strip_comments("보이는 앞 %%숨긴 시작\n숨긴 계속%% 보이는 뒤\n"),
            "보이는 앞  보이는 뒤\n"
        );
    }

    #[test]
    fn running_it_twice_changes_nothing() {
        for note in [
            "seen %%a\nb%% again\n\n> %%\n> c\n> %%\n\n`%%d%%`\n<!-- e -->\n",
            "a %%open\n\n# Heading\n",
            "first\na `code %%kept\nstill%% code` b\n",
            "write \\%%like this\\%%\n",
            "```\n%%kept%%\n",
        ] {
            let once = strip(note);
            let twice = strip(&once.text);
            assert_eq!(twice.text, once.text, "{note:?}");
            assert_eq!(twice.notice, None, "{note:?}");
        }
    }

    // --- A comment that changes what is code before it ---

    #[test]
    fn a_marker_that_stops_being_code_once_a_later_comment_is_gone() {
        // With the comment in its second line, the first two lines are a
        // paragraph and the backticks hold code. Without it they are a
        // table, whose cell boundary splits that code.
        let note = "| `a %%first%% | b` |\n| - | - | %%second%%\n";
        assert_eq!(strip_comments(note), "| `a  | b` |\n| - | - | \n");
        assert_eq!(notice(note), None);
    }

    #[test]
    fn the_search_gives_up_by_hiding_from_the_first_comment() {
        let note = "seen\na %%b%% c %%d%% e %%f%% g\nafter\n";
        let stripped = strip_within(note, 2);
        assert_eq!(stripped.text, "seen\na \n");
        assert_eq!(
            stripped.notice.map(|notice| (notice.line, notice.reason)),
            Some((2, Reason::Unsettled))
        );
        // The limit `strip` sets is never reached by a note like this one.
        assert_eq!(strip_comments(note), "seen\na  c  e  g\nafter\n");
    }
}

/// The comment forms the earlier implementation handled keep their exact
/// output, so posts that already published correctly do not change.
#[cfg(test)]
mod same_as_before {
    use std::path::Path;
    use std::sync::LazyLock;

    use proptest::prelude::*;
    use regex::Regex;

    use super::{strip, strip_comments};
    use crate::transform::{strip_frontmatter, transform_outside_fences};

    static INLINE_COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"%%(.+?)%%").unwrap());

    /// The implementation `strip_comments` replaced, kept only as an oracle:
    /// a `%%` line toggled a block comment, and `%%…%%` within one line was
    /// removed, both outside three-backtick fences.
    fn earlier_strip_comments(content: &str) -> String {
        let mut result = String::with_capacity(content.len());
        let mut in_block_comment = false;
        let mut in_fence = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("```") {
                in_fence = !in_fence;
                result.push_str(line);
                result.push('\n');
                continue;
            }
            if in_fence {
                result.push_str(line);
                result.push('\n');
                continue;
            }
            if trimmed == "%%" {
                in_block_comment = !in_block_comment;
                continue;
            }
            if in_block_comment {
                continue;
            }
            result.push_str(line);
            result.push('\n');
        }

        if !content.ends_with('\n') && result.ends_with('\n') {
            result.pop();
        }

        transform_outside_fences(&result, |line| {
            INLINE_COMMENT_RE.replace_all(line, "").to_string()
        })
    }

    /// Text with no comment marker, code marker or angle bracket in it.
    fn plain_text() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            prop_oneof![
                proptest::char::range('가', '힣'),
                proptest::char::range('a', 'z'),
                proptest::char::range('0', '9'),
                Just(' '),
                Just(' '),
                Just('.'),
                Just('#'),
                Just('*'),
                Just('-'),
                Just('['),
                Just(']'),
                Just('%'),
            ],
            0..16,
        )
        .prop_map(|chars| chars.into_iter().collect::<String>())
        // A single `%` is text. Two in a row would be a marker.
        .prop_filter("no comment marker", |text| !text.contains("%%"))
        // Next to a marker, a `%` at either end would make three in a row.
        .prop_map(|text| text.trim_matches('%').to_string())
    }

    /// One block of a note, in a form the earlier implementation handled.
    fn block() -> impl Strategy<Value = Vec<String>> {
        let inline_comment = (plain_text(), plain_text(), plain_text())
            .prop_filter("a comment has a body", |(_, body, _)| !body.is_empty())
            .prop_map(|(before, body, after)| vec![format!("{before}%%{body}%%{after}")]);
        let two_inline_comments = (plain_text(), plain_text(), plain_text(), plain_text())
            .prop_filter("comments have bodies", |(_, first, _, second)| {
                !first.is_empty() && !second.is_empty()
            })
            .prop_map(|(before, first, between, second)| {
                vec![format!("{before}%%{first}%% {between} %%{second}%%")]
            });
        let block_comment = (
            proptest::collection::vec(plain_text(), 0..4),
            prop_oneof![Just(""), Just("  "), Just("\t")],
        )
            .prop_map(|(body, pad)| {
                let mut lines = vec![format!("{pad}%%")];
                lines.extend(body);
                lines.push(format!("%%{pad}"));
                lines
            });
        // Lower-case languages only: the earlier pass also lower-cased the
        // fence language, which every later transform still does.
        let fence = (
            prop_oneof![Just(""), Just("js"), Just("mermaid"), Just("text")],
            proptest::collection::vec(
                prop_oneof![
                    plain_text(),
                    Just("%%".to_string()),
                    Just("%%{init: {}}%%".to_string()),
                    Just("printf(\"%%d%%\");".to_string()),
                ],
                0..4,
            ),
        )
            .prop_map(|(language, body)| {
                let mut lines = vec![format!("```{language}")];
                lines.extend(body);
                lines.push("```".to_string());
                lines
            });
        prop_oneof![
            3 => plain_text().prop_map(|text| vec![text]),
            2 => Just(vec![String::new()]),
            2 => inline_comment,
            1 => two_inline_comments,
            2 => block_comment,
            2 => fence,
        ]
    }

    fn note() -> impl Strategy<Value = String> {
        (
            proptest::collection::vec(block(), 0..8),
            // Whether a block comment is left open at the end.
            proptest::option::of(proptest::collection::vec(plain_text(), 0..3)),
            prop_oneof![Just(""), Just("\n"), Just("\n\n")],
        )
            .prop_map(|(blocks, unclosed, ending)| {
                let mut lines: Vec<String> = blocks.into_iter().flatten().collect();
                if let Some(body) = unclosed {
                    lines.push("%%".to_string());
                    lines.extend(body);
                }
                format!("{}{ending}", lines.join("\n"))
            })
    }

    /// Pieces that make comments, code and containers, in any order.
    fn anything() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            prop_oneof![
                4 => Just("%%"),
                1 => Just("<!--"),
                1 => Just("-->"),
                2 => Just("`"),
                1 => Just("``"),
                1 => Just("```"),
                1 => Just("~~~"),
                4 => Just("\n"),
                1 => Just("\r\n"),
                1 => Just("> "),
                1 => Just("- "),
                1 => Just("    "),
                1 => Just("|"),
                1 => Just("| - | - |"),
                1 => Just("\\"),
                1 => Just("# "),
                2 => Just("$"),
                2 => Just("$$"),
                1 => Just("%"),
                1 => Just("<"),
                1 => Just("!--"),
                3 => Just("a"),
                2 => Just(" "),
                1 => Just("글"),
            ],
            0..48,
        )
        .prop_map(|pieces| pieces.concat())
    }

    /// Whether `part` can be made from `whole` by leaving characters out.
    fn is_made_from(part: &str, whole: &str) -> bool {
        let mut rest = whole.chars();
        part.chars().all(|wanted| rest.any(|have| have == wanted))
    }

    proptest! {
        #[test]
        fn forms_handled_before_keep_their_output(note in note()) {
            prop_assert_eq!(strip_comments(&note), earlier_strip_comments(&note));
        }

        /// Whatever the note looks like: nothing is added to it, and what
        /// comes out holds no comment that a second pass would still find.
        #[test]
        fn any_note_settles(note in anything()) {
            let once = strip(&note);
            prop_assert!(is_made_from(&once.text, &note), "{:?} from {:?}", once.text, note);
            let twice = strip(&once.text);
            prop_assert_eq!(&twice.text, &once.text);
            prop_assert_eq!(twice.notice, None);
        }
    }

    #[test]
    fn fixture_notes_keep_their_output() {
        let mut checked = 0;
        for folder in ["../fixtures/vault/Notes", "../fixtures/vault/Pages"] {
            for entry in std::fs::read_dir(Path::new(folder)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_none_or(|ext| ext != "md") {
                    continue;
                }
                let body = strip_frontmatter(&std::fs::read_to_string(&path).unwrap());
                let earlier = earlier_strip_comments(&body);
                // HTML comments were not removed before. Where a note has
                // one, the claim is that nothing else differs.
                let expected = if body.contains("<!--") {
                    strip_comments(&earlier)
                } else {
                    earlier
                };
                let stripped = strip(&body);
                assert_eq!(stripped.text, expected, "{}", path.display());
                assert_eq!(stripped.notice, None, "{}", path.display());
                checked += 1;
            }
        }
        assert!(checked > 10, "fixture notes were not found");
    }
}
