//! The blocks around a place in a text.
//!
//! An embed brings the text of another note to the place it is written at.
//! When that text has more than one line, every one of its lines has to
//! stand in the block the embed stands in: a quote, a callout, a list item,
//! a footnote. A line belongs to such a block by the way it starts, with
//! the `>` of the quote or with the indentation of the item. Text put in as
//! it is keeps its first line in the block, and the lines after it fall out.
//!
//! Which blocks stand around a place only a parser can tell. A line of a
//! paragraph may leave the `>` of its quote out, a list item may hold a
//! quote that holds a list, and how far the lines of an item are indented
//! depends on its marker. So the text is read once with the parser every
//! other reading of a note body uses (`code::parser_options`), and each
//! block that holds other blocks says what its further lines start with:
//!
//! - a quote or a callout: `> `;
//! - a list item: as many spaces as its text stands behind the place where
//!   the item starts, the marker and the spaces around it counted;
//! - a footnote: four spaces.
//!
//! What a line needs to stand in all the blocks around a place is these
//! pieces in a row, the outermost block first (`Spot::lead`).
//!
//! # Tabs
//!
//! Obsidian indents a nested list item with a tab. Where a block starts, a
//! tab counts as the columns up to the next multiple of four (CommonMark
//! 0.31, "Tabs"), and part of one tab can belong to one block and the rest
//! to the next. The parser reports such a block at a place that is no place
//! in the text. So the text is read with every tab written out as the spaces
//! it stands for, which reads as the same blocks, and places are counted in
//! that text (`Layout::spaced`).

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};

use crate::code::parser_options;

/// The columns between two tab stops.
const TAB_STOP: usize = 4;

/// What every further line of a quote starts with.
const QUOTE_LEAD: &str = "> ";
/// What every further line of a footnote starts with.
const FOOTNOTE_LEAD: &str = "    ";

/// The blocks of one text, a note body or a part of one.
#[derive(Debug)]
pub(crate) struct Layout {
    /// The text with its tabs written out as spaces. Every range below is a
    /// range of it.
    spaced: String,
    /// One entry for each line of the text.
    lines: Vec<Line>,
    /// The quotes, list items and footnotes, each before the blocks it
    /// holds.
    holders: Vec<Holder>,
    /// The table cells and headings: places that hold one line.
    one_liners: Vec<Range<usize>>,
    /// Where the text of a paragraph starts, the text of a list item that
    /// has no paragraph of its own, or a block of HTML.
    openings: Vec<usize>,
}

/// A block that holds other blocks: a quote, a list item, a footnote.
#[derive(Debug)]
struct Holder {
    range: Range<usize>,
    /// What its further lines start with.
    lead: String,
    footnote: bool,
}

/// One line: where it starts in the text and in `Layout::spaced`, and its
/// tabs, each with its place in the line and the bytes it grew by.
#[derive(Debug)]
struct Line {
    start: usize,
    spaced_start: usize,
    tabs: Vec<(usize, usize)>,
}

/// A place in a text, as the blocks around it see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Spot {
    /// What a further line has to start with to stand in the blocks around
    /// this place, the outermost first. Empty at the top level.
    pub lead: String,
    /// The place holds one line and no more: a table cell or a heading.
    pub one_line: bool,
    /// Nothing stands between the start of the paragraph and the place but
    /// white space, or the box of a task (`- [ ] `). What is put here needs
    /// no blank line before it, and in a list item must not get one: an
    /// item that starts with a blank line is an empty item, and what follows
    /// is no part of it. A box with nothing behind it on its line is no box
    /// to the site's renderer either.
    pub opens_its_block: bool,
    /// The place opens its block behind the box of a task. Words can go on
    /// the line of the box. A block cannot: behind a box, the marker of a
    /// list, a fence or the `>` of a quote is text.
    pub behind_a_box: bool,
    /// The place opens a footnote, on the line of its label (`[^1]: `).
    /// Code that its indentation makes code cannot start there: behind a
    /// label, spaces are only spaces. Behind the marker of a list item four
    /// of them are code.
    pub behind_a_label: bool,
}

/// One block that is open while the text is read.
struct Open {
    /// It holds text, not blocks: a paragraph, a heading, a table cell.
    holds_text: bool,
    /// Text that stands in it without a paragraph of its own has started.
    text_started: bool,
}

impl Layout {
    /// Read the blocks of `text`.
    pub(crate) fn of(text: &str) -> Layout {
        let (spaced, lines) = tabs_as_spaces(text);
        let mut holders = Vec::new();
        let mut one_liners = Vec::new();
        let mut openings = Vec::new();
        let mut open: Vec<Open> = Vec::new();

        for (event, range) in Parser::new_ext(&spaced, parser_options()).into_offset_iter() {
            let is_block = match &event {
                Event::Start(tag) => !is_inline(tag),
                Event::End(end) => !ends_inline(end),
                _ => false,
            };
            match event {
                Event::Start(tag) if is_block => {
                    // A block inside a list item ends the text that stood
                    // in the item before it.
                    if let Some(around) = open.last_mut() {
                        around.text_started = false;
                    }
                    let holds_text = match tag {
                        Tag::BlockQuote(_) => {
                            holders.push(Holder {
                                range,
                                lead: QUOTE_LEAD.to_string(),
                                footnote: false,
                            });
                            false
                        }
                        Tag::Item => {
                            let width = item_width(&spaced[range.clone()]);
                            holders.push(Holder {
                                range,
                                lead: " ".repeat(width),
                                footnote: false,
                            });
                            false
                        }
                        Tag::FootnoteDefinition(_) => {
                            holders.push(Holder {
                                range,
                                lead: FOOTNOTE_LEAD.to_string(),
                                footnote: true,
                            });
                            false
                        }
                        Tag::TableCell | Tag::Heading { .. } => {
                            openings.push(range.start);
                            one_liners.push(range);
                            true
                        }
                        Tag::Paragraph | Tag::HtmlBlock | Tag::CodeBlock(_) => {
                            openings.push(range.start);
                            true
                        }
                        _ => false,
                    };
                    open.push(Open {
                        holds_text,
                        text_started: false,
                    });
                }
                Event::End(_) if is_block => {
                    open.pop();
                }
                // A line across the page is a block with no start and no end.
                Event::Rule => {
                    if let Some(around) = open.last_mut() {
                        around.text_started = false;
                    }
                }
                // Text, or the start or the end of emphasis, a link, an image.
                _ => {
                    if let Some(around) = open.last_mut()
                        && !around.holds_text
                        && !around.text_started
                    {
                        around.text_started = true;
                        openings.push(range.start);
                    }
                }
            }
        }

        Layout {
            spaced,
            lines,
            holders,
            one_liners,
            openings,
        }
    }

    /// The place at `offset` of the text this layout was read from.
    pub(crate) fn spot(&self, offset: usize) -> Spot {
        let at = self.spaced_offset(offset);
        let holds = |range: &Range<usize>| range.start <= at && at < range.end;
        // The blocks around the place, the outermost first.
        let around: Vec<&Holder> = self
            .holders
            .iter()
            .filter(|holder| holds(&holder.range))
            .collect();
        let lead = around.iter().map(|holder| holder.lead.as_str()).collect();
        // What stands between the start of the paragraph and the place.
        let before = self
            .openings
            .iter()
            .copied()
            .filter(|opening| *opening <= at)
            .max()
            .and_then(|opening| self.spaced.get(opening..at))
            .map(str::trim);
        let behind_a_box = before.is_some_and(is_task_box);
        let opens_its_block = behind_a_box || before.is_some_and(str::is_empty);
        // The innermost block is a footnote that starts on the place's line.
        let behind_a_label = opens_its_block
            && around.last().is_some_and(|holder| {
                holder.footnote
                    && self
                        .spaced
                        .get(holder.range.start..at)
                        .is_some_and(|label| !label.contains('\n'))
            });
        Spot {
            lead,
            one_line: self.one_liners.iter().any(holds),
            opens_its_block,
            behind_a_box,
            behind_a_label,
        }
    }

    /// Where `offset` of the text is in `spaced`.
    fn spaced_offset(&self, offset: usize) -> usize {
        let index = self.lines.partition_point(|line| line.start <= offset);
        let Some(line) = index.checked_sub(1).and_then(|index| self.lines.get(index)) else {
            return offset;
        };
        let within = offset - line.start;
        let grown: usize = line
            .tabs
            .iter()
            .take_while(|(tab, _)| *tab < within)
            .map(|(_, grown)| grown)
            .sum();
        line.spaced_start + within + grown
    }
}

/// Whether `text` starts with a paragraph: with words, and not with a list,
/// a quote, code, a heading, a table or HTML.
pub(crate) fn starts_with_a_paragraph(text: &str) -> bool {
    matches!(
        Parser::new_ext(text, parser_options()).next(),
        Some(Event::Start(Tag::Paragraph))
    )
}

/// Whether `text` starts with code that its indentation makes code.
pub(crate) fn starts_with_indented_code(text: &str) -> bool {
    matches!(
        Parser::new_ext(text, parser_options()).next(),
        Some(Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)))
    )
}

/// Whether `text` starts with a rule (`---`, `***`, `___`): its first line.
pub(crate) fn starts_with_a_rule(text: &str) -> bool {
    matches!(
        Parser::new_ext(text, parser_options()).next(),
        Some(Event::Rule)
    )
}

/// `text` with every tab written out as the spaces up to the next tab stop,
/// and where each of its lines went.
///
/// A column is one character. Tabs matter in front of the text of a line,
/// between the markers of its blocks, where every character is one column
/// wide; behind that a tab is white space between words either way.
fn tabs_as_spaces(text: &str) -> (String, Vec<Line>) {
    let mut spaced = String::with_capacity(text.len());
    let mut lines = Vec::new();
    let mut start = 0;
    for whole in text.split_inclusive('\n') {
        let mut line = Line {
            start,
            spaced_start: spaced.len(),
            tabs: Vec::new(),
        };
        let mut column = 0;
        for (at, ch) in whole.char_indices() {
            if ch == '\t' {
                let width = TAB_STOP - column % TAB_STOP;
                spaced.push_str(&" ".repeat(width));
                line.tabs.push((at, width - 1));
                column += width;
            } else {
                spaced.push(ch);
                column += 1;
            }
        }
        lines.push(line);
        start += whole.len();
    }
    (spaced, lines)
}

/// How far the text of a list item stands behind the place where the item
/// starts: the spaces before its marker, the marker, and the spaces after
/// it. `item` starts where the parser says the item does, at the spaces
/// before the marker, and holds no tab.
///
/// One to four spaces after the marker belong to it. Five or more start
/// indented code after one space, and so does a marker with nothing behind
/// it on its line (CommonMark 0.31, "List items").
fn item_width(item: &str) -> usize {
    let first_line = item.lines().next().unwrap_or("");
    let rest = first_line.trim_start_matches(' ');
    let indent = first_line.len() - rest.len();
    let marker = if rest.starts_with(['-', '*', '+']) {
        1
    } else {
        // The digits of an ordered item and the `.` or `)` behind them.
        rest.len()
            - rest
                .trim_start_matches(|ch: char| ch.is_ascii_digit())
                .len()
            + 1
    };
    let after = rest.get(marker..).unwrap_or("");
    let spaces = after.len() - after.trim_start_matches(' ').len();
    let padding = if after.trim().is_empty() || spaces > 4 {
        1
    } else {
        spaces.max(1)
    };
    indent + marker + padding
}

/// `[ ]`, `[x]`: the box of a task, with any one character in it.
fn is_task_box(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next() == Some('[')
        && chars.next().is_some()
        && chars.next() == Some(']')
        && chars.next().is_none()
}

/// Emphasis, a link, an image: what stands inside a line of text. Every
/// other tag is a block.
fn is_inline(tag: &Tag<'_>) -> bool {
    matches!(
        tag,
        Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Superscript
            | Tag::Subscript
            | Tag::Link { .. }
            | Tag::Image { .. }
    )
}

/// The end of what `is_inline` names.
fn ends_inline(end: &TagEnd) -> bool {
    matches!(
        end,
        TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Link
            | TagEnd::Image
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The place of the first `@` in `text`.
    fn spot(text: &str) -> Spot {
        let at = text.find('@').expect("the text marks a place with @");
        Layout::of(text).spot(at)
    }

    fn lead(text: &str) -> String {
        spot(text).lead
    }

    #[test]
    fn the_top_level_needs_nothing() {
        assert_eq!(lead("글 @\n"), "");
        assert_eq!(lead("글\n\n둘째 문단 @\n"), "");
        // Up to three spaces before a paragraph are no block.
        assert_eq!(lead("   @ 글\n"), "");
    }

    #[test]
    fn a_quote_and_a_callout_need_their_mark() {
        assert_eq!(lead("> 인용 @\n"), "> ");
        assert_eq!(lead(">인용 @\n"), "> ");
        assert_eq!(lead("> [!note] 제목\n> 본문 @\n"), "> ");
        assert_eq!(lead("> 바깥\n>\n> > 안 @\n"), "> > ");
        // After the quote has ended.
        assert_eq!(lead("> 인용\n\n밖 @\n"), "");
    }

    #[test]
    fn a_line_that_leaves_the_mark_out_is_still_in_its_block() {
        assert_eq!(lead("> 인용\n표시 없는 줄 @\n"), "> ");
        assert_eq!(lead("- 항목\n들여 쓰지 않은 줄 @\n"), "  ");
        assert_eq!(lead("> - 항목\n표시 없는 줄 @\n"), ">   ");
    }

    #[test]
    fn a_list_item_needs_the_width_of_its_marker() {
        assert_eq!(lead("- 항목 @\n"), "  ");
        assert_eq!(lead("* 항목 @\n"), "  ");
        assert_eq!(lead("1. 항목 @\n"), "   ");
        assert_eq!(lead("10) 항목 @\n"), "    ");
        // Spaces before the marker and after it count.
        assert_eq!(lead(" - 항목 @\n"), "   ");
        assert_eq!(lead("-   항목 @\n"), "    ");
        // A task is an item; its box is text.
        assert_eq!(lead("- [ ] 할 일 @\n"), "  ");
        // On a later line and in a later paragraph of the item.
        assert_eq!(lead("- 항목\n  둘째 줄 @\n"), "  ");
        assert_eq!(lead("1. 항목\n\n   둘째 문단 @\n"), "   ");
        // The second item, and after the list.
        assert_eq!(lead("- 하나\n- 둘 @\n"), "  ");
        assert_eq!(lead("- 하나\n\n밖 @\n"), "");
    }

    #[test]
    fn an_item_that_starts_with_code_or_with_nothing_counts_one_space() {
        // Five spaces after the marker: indented code behind one space.
        assert_eq!(lead("-     code\n\n  문단 @\n"), "  ");
        // Nothing behind the marker on its line.
        assert_eq!(lead("-\n  다음 줄 @\n"), "  ");
        assert_eq!(lead("1.\n   다음 줄 @\n"), "   ");
    }

    #[test]
    fn blocks_inside_blocks_add_up() {
        assert_eq!(lead("- 바깥\n  - 안 @\n"), "    ");
        assert_eq!(lead("- 바깥\n    - 안 @\n"), "      ");
        assert_eq!(lead("1. 바깥\n   - 안 @\n"), "     ");
        assert_eq!(lead("- - 안 @\n"), "    ");
        assert_eq!(lead("> - 항목 @\n"), ">   ");
        assert_eq!(lead(">- 항목 @\n"), ">   ");
        assert_eq!(lead(">  - 항목 @\n"), ">    ");
        assert_eq!(lead("- > 인용 @\n"), "  > ");
        assert_eq!(lead("- 항목\n\n  > 인용 @\n"), "  > ");
        assert_eq!(lead("> - > - 깊은 곳 @\n"), ">   >   ");
    }

    /// A tab is the columns up to the next multiple of four. Behind the
    /// outer item's two columns, the tab leaves two for the inner item to be
    /// indented by.
    #[test]
    fn tabs_count_as_the_columns_they_stand_for() {
        assert_eq!(lead("- 바깥\n\t- 안 @\n"), "      ");
        assert_eq!(lead("- 바깥\n\t- 안\n\t\t- 더 안 @\n"), "          ");
        assert_eq!(lead("1. 바깥\n\t- 안 @\n"), "      ");
        // A tab after the quote mark, and after a list marker.
        assert_eq!(lead(">\t- 항목 @\n"), ">     ");
        assert_eq!(lead("-\t항목 @\n"), "    ");
        // A tab in the text before the place moves nothing.
        assert_eq!(lead("- 항목\t가운데\t@\n"), "  ");
        assert_eq!(lead("> 인용\t@\n"), "> ");
    }

    #[test]
    fn a_footnote_needs_four_spaces() {
        assert_eq!(lead("글[^1]\n\n[^1]: 각주 @\n"), "    ");
        assert_eq!(lead("[^1]: 각주\n    둘째 줄 @\n"), "    ");
        assert_eq!(lead("[^1]: 각주\n\n    - 항목 @\n"), "      ");
        assert_eq!(lead("[^1]: 각주\n\n밖 @\n"), "");
    }

    #[test]
    fn a_table_cell_and_a_heading_hold_one_line() {
        assert!(spot("| 열 |\n| --- |\n| 칸 @ |\n").one_line);
        assert!(spot("| 열 @ |\n| --- |\n| 칸 |\n").one_line);
        assert!(spot("## 제목 @\n").one_line);
        assert!(spot("제목 @\n---\n").one_line);
        assert!(spot("> | 열 |\n> | --- |\n> | 칸 @ |\n").one_line);

        assert!(!spot("글 @\n").one_line);
        assert!(!spot("- 항목 @\n").one_line);
        assert!(!spot("> 인용 @\n").one_line);
        assert!(!spot("| 열 |\n| --- |\n| 칸 |\n\n표 다음 @\n").one_line);
    }

    #[test]
    fn a_place_opens_its_block_when_nothing_stands_before_it() {
        for text in [
            "@ 글\n",
            "  @ 글\n",
            "앞 문단\n\n@ 글\n",
            "- @ 항목\n",
            "1. @ 항목\n",
            "- 하나\n- @ 둘\n",
            "- 바깥\n\t- @ 안\n",
            "> @ 인용\n",
            "> - @ 항목\n",
            "- 항목\n\n  @ 둘째 문단\n",
            "[^1]: @ 각주\n",
            // Behind the box of a task.
            "- [ ] @ 할 일\n",
            "- [x] @ 한 일\n",
            "> - [/] @ 하는 일\n",
        ] {
            assert!(spot(text).opens_its_block, "{text:?}");
        }
        for text in [
            "글 @\n",
            "윗줄\n@ 아랫줄\n",
            "- 항목 @\n",
            "- 항목\n  @ 둘째 줄\n",
            "- [ ] 할 일 @\n",
            "- [링크] @ 글\n",
            "> 인용\n> @ 둘째 줄\n",
            "> [!note] 제목\n> @ 본문\n",
            "> 인용\n@ 표시 없는 줄\n",
            "<div>\n@\n</div>\n",
            "- 항목\n  - 안\n\n  글 @\n",
        ] {
            assert!(!spot(text).opens_its_block, "{text:?}");
        }
    }

    #[test]
    fn a_place_behind_the_box_of_a_task_says_so() {
        for text in ["- [ ] @ 할 일\n", "- [x] @ 한 일\n", "> - [/] @ 하는 일\n"] {
            assert!(spot(text).behind_a_box, "{text:?}");
        }
        for text in ["- @ 항목\n", "- [ ] 할 일 @\n", "- [링크] @ 글\n", "@ 글\n"] {
            assert!(!spot(text).behind_a_box, "{text:?}");
        }
    }

    #[test]
    fn a_place_behind_the_label_of_a_footnote_says_so() {
        for text in ["[^1]: @ 각주\n", "글[^a]\n\n[^a]: @\n"] {
            assert!(spot(text).behind_a_label, "{text:?}");
        }
        for text in [
            "[^1]: 각주 @\n",
            // A later paragraph of the footnote, and a block inside it.
            "[^1]: 각주\n\n    @ 둘째 문단\n",
            "[^1]: - @ 항목\n",
            "- @ 항목\n",
            "@ 글\n",
        ] {
            assert!(!spot(text).behind_a_label, "{text:?}");
        }
    }

    #[test]
    fn a_text_starts_with_a_rule_when_its_first_line_is_one() {
        for ruled in ["---\n\n글", "***", "- - -\n글", "_____\n", "  ---\n글"] {
            assert!(starts_with_a_rule(ruled), "{ruled:?}");
        }
        // A list of one item, a heading with its underline, words, code.
        for other in ["- 글\n", "글\n---\n", "글", "    ---\n", "--\n", "> ---\n"] {
            assert!(!starts_with_a_rule(other), "{other:?}");
        }
    }

    #[test]
    fn a_text_starts_with_a_paragraph_or_with_another_block() {
        for text in [
            "글\n",
            "글\n\n- 항목\n",
            "  글\n",
            "**굵은** 글\n",
            "[ ] 글\n",
        ] {
            assert!(starts_with_a_paragraph(text), "{text:?}");
        }
        for text in [
            "- 항목\n",
            "1. 항목\n",
            "> 인용\n",
            "```\ncode\n```\n",
            "    code\n",
            "\tcode\n",
            "## 제목\n",
            "| 열 |\n| --- |\n| 칸 |\n",
            "<div>\n</div>\n",
            "***\n",
            "",
        ] {
            assert!(!starts_with_a_paragraph(text), "{text:?}");
        }

        for text in ["    code\n", "\tcode\n", "    code\n\n글\n"] {
            assert!(starts_with_indented_code(text), "{text:?}");
        }
        for text in ["글\n", "```\ncode\n```\n", "- 항목\n", "   글\n", ""] {
            assert!(!starts_with_indented_code(text), "{text:?}");
        }
    }

    #[test]
    fn places_are_counted_in_the_text_as_it_is_written() {
        // The same place with a tab and with the spaces it stands for.
        let tabbed = "- 바깥\n\t- 안\t@\n";
        let spaced = "- 바깥\n    - 안   @\n";
        assert_eq!(spot(tabbed), spot(spaced));
        // Characters of more than one byte before the place.
        assert_eq!(lead("> 한글과 한글 사이 @ 그리고\n"), "> ");
        // A text without a line end, and an empty one.
        assert_eq!(lead("> 인용 @"), "> ");
        assert_eq!(Layout::of("").spot(0).lead, "");
    }
}
