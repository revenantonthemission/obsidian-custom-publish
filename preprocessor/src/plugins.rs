//! Notations of community plugins.
//!
//! The site carries out the syntax of Obsidian itself. A notation that only
//! a community plugin gives a meaning is not carried out: a query is
//! published as the code block it is written in, a command as the text it
//! is. The owner decided that the build says so when a note holds one
//! (2026-12-26, `docs/authoring/obsidian-syntax.md`), and this module finds
//! them.
//!
//! The list is short on purpose. It holds notations that are unmistakable in
//! a note and that leave something on the page a reader was never meant to
//! see. A plugin that is not listed here is not noticed; one more is one
//! more entry in `Notation`.
//!
//! What each notation is, from the documentation of its plugin (read
//! 2026-12-26, not tried in the app):
//!
//! - Dataview: a code block with the language `dataview` or `dataviewjs`;
//!   inline code that starts with the prefix `=` or, for JavaScript, `$=`.
//!   Both prefixes and the name of the JavaScript block can be changed in
//!   the plugin's settings; a vault that changed them is not recognised.
//! - Tasks: a code block with the language `tasks`.
//! - Templater: a command between `<%` and `%>`. The opening tag may go on
//!   with `*`, `+`, `-` or `_`, the closing tag may start with `-` or `_`.
//!
//! Inline code is taken for a Dataview query only when a space follows the
//! `=`, the way the plugin's documentation writes every example. Dataview
//! itself asks for no space, but `==`, `=>` and `=SUM(A1:A3)` are things a
//! note about code says in inline code, and a warning that fires on those
//! would be noise. The cost is that `` `=this.file.name` `` goes unnoticed.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd};
use regex::Regex;

use crate::code::{fence_tabs_as_spaces, parser_options};

/// A Templater command: from `<%` to the next `%>`, over lines if need be.
static TEMPLATER_COMMAND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<%[\s\S]*?%>").unwrap());

/// A notation that a community plugin gives a meaning. In the order the
/// warnings of one note are given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Notation {
    DataviewBlock,
    DataviewJsBlock,
    DataviewInline,
    DataviewJsInline,
    TasksBlock,
    TemplaterCommand,
}

impl Notation {
    /// How a warning names the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Notation::DataviewBlock => "Dataview query block (```dataview)",
            Notation::DataviewJsBlock => "Dataview JavaScript block (```dataviewjs)",
            Notation::DataviewInline => "Dataview inline query (`= …`)",
            Notation::DataviewJsInline => "Dataview inline JavaScript (`$= …`)",
            Notation::TasksBlock => "Tasks query block (```tasks)",
            Notation::TemplaterCommand => "Templater command (<% … %>)",
        }
    }

    /// What a reader of the site sees where the notation stands.
    pub const fn shown_as(self) -> &'static str {
        match self {
            Notation::DataviewBlock | Notation::DataviewJsBlock | Notation::TasksBlock => {
                "a code block"
            }
            Notation::DataviewInline | Notation::DataviewJsInline => "inline code",
            Notation::TemplaterCommand => "text",
        }
    }

    /// The notation a fenced code block with this info string is. The
    /// language is the first word. It is compared letter for letter with the
    /// name the plugin's documentation writes; whether Obsidian tells
    /// `Dataview` from `dataview` was not checked.
    fn of_block(info: &str) -> Option<Self> {
        match info.split_whitespace().next()? {
            "dataview" => Some(Notation::DataviewBlock),
            "dataviewjs" => Some(Notation::DataviewJsBlock),
            "tasks" => Some(Notation::TasksBlock),
            _ => None,
        }
    }

    /// The notation inline code with this text is. `code` is the text of the
    /// span as a reader of Markdown takes it: without the backticks and
    /// without the one space that may pad each side.
    fn of_inline(code: &str) -> Option<Self> {
        if let Some(rest) = code.strip_prefix("$=") {
            return (!rest.trim().is_empty()).then_some(Notation::DataviewJsInline);
        }
        let rest = code.strip_prefix('=')?;
        (rest.starts_with(char::is_whitespace) && !rest.trim().is_empty())
            .then_some(Notation::DataviewInline)
    }
}

/// One notation in one note, and in how many places it stands there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub notation: Notation,
    pub places: usize,
}

/// The plugin notations in `body`, a note body without its frontmatter and
/// with its hidden text removed, so what is found is what gets published.
///
/// A code block counts by its language and inline code by its first
/// characters. A Templater command counts only outside code: inside code it
/// is an example of a command, shown the way it was meant to be shown.
pub fn find(body: &str) -> Vec<Found> {
    let mut places: BTreeMap<Notation, usize> = BTreeMap::new();
    let mut code: Vec<Range<usize>> = Vec::new();
    // Images and wikilinks that are open, innermost last. Inline code in
    // their text is no code to the passes (`CodeSpan::in_caption`).
    let mut captions: Vec<bool> = Vec::new();

    // Same length as `body`: every range below is a range of `body`.
    let parsed = fence_tabs_as_spaces(body);
    for (event, range) in Parser::new_ext(&parsed, parser_options()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                code.push(range);
                if let CodeBlockKind::Fenced(info) = kind
                    && let Some(notation) = Notation::of_block(&info)
                {
                    *places.entry(notation).or_default() += 1;
                }
            }
            Event::Start(Tag::Image { .. }) => captions.push(true),
            Event::Start(Tag::Link { link_type, .. }) => {
                captions.push(matches!(link_type, LinkType::WikiLink { .. }));
            }
            Event::End(TagEnd::Image | TagEnd::Link) => {
                captions.pop();
            }
            Event::Code(text) if !captions.contains(&true) => {
                code.push(range);
                if let Some(notation) = Notation::of_inline(&text) {
                    *places.entry(notation).or_default() += 1;
                }
            }
            _ => {}
        }
    }

    let commands = TEMPLATER_COMMAND_RE.find_iter(&outside(body, code)).count();
    if commands > 0 {
        places.insert(Notation::TemplaterCommand, commands);
    }

    places
        .into_iter()
        .map(|(notation, places)| Found { notation, places })
        .collect()
}

/// `body` without the ranges in `code`. A line break stands where a range
/// was, so the text on its two sides does not join into something new.
fn outside(body: &str, mut code: Vec<Range<usize>>) -> String {
    code.sort_by_key(|range| range.start);
    let mut text = String::with_capacity(body.len());
    let mut at = 0;
    for range in code {
        // A code span inside a code block cannot be; a range that starts
        // before the last one ended is skipped all the same.
        if range.start < at {
            continue;
        }
        text.push_str(&body[at..range.start]);
        text.push('\n');
        at = range.end;
    }
    text.push_str(&body[at..]);
    text
}

/// The exact warning line for `found` in the note at `path`.
pub fn warning(path: &Path, found: &Found) -> String {
    let places = match found.places {
        1 => "1 place".to_string(),
        n => format!("{n} places"),
    };
    format!(
        "warning: {}: plugin syntax: {} in {places}; the site shows it as {}",
        path.display(),
        found.notation.name(),
        found.notation.shown_as(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(body: &str) -> Vec<(Notation, usize)> {
        find(body)
            .into_iter()
            .map(|found| (found.notation, found.places))
            .collect()
    }

    #[test]
    fn a_note_without_plugin_notation_gives_nothing() {
        let body = "# 제목\n\n보통 글과 `코드`, [[링크]].\n\n```rust\nlet x = 1;\n```\n";
        assert_eq!(found(body), []);
    }

    #[test]
    fn a_dataview_block_is_found_by_its_language() {
        let body = "글\n\n```dataview\nTABLE file.name FROM #probe\n```\n";
        assert_eq!(found(body), [(Notation::DataviewBlock, 1)]);
    }

    #[test]
    fn a_tilde_fence_and_a_longer_fence_count_too() {
        let body = "~~~dataview\nLIST\n~~~\n\n````dataviewjs\ndv.list([])\n````\n";
        assert_eq!(
            found(body),
            [(Notation::DataviewBlock, 1), (Notation::DataviewJsBlock, 1)]
        );
    }

    #[test]
    fn a_block_in_a_quote_a_callout_or_a_list_item_is_found() {
        let body =
            "> [!note]\n> ```dataview\n> LIST\n> ```\n\n- 항목\n\n  ```tasks\n  not done\n  ```\n";
        assert_eq!(
            found(body),
            [(Notation::DataviewBlock, 1), (Notation::TasksBlock, 1)]
        );
    }

    #[test]
    fn the_language_is_the_first_word_of_the_info_string() {
        assert_eq!(
            found("```dataview title=\"목록\"\nLIST\n```\n"),
            [(Notation::DataviewBlock, 1)]
        );
    }

    #[test]
    fn a_language_that_only_looks_alike_is_not_found() {
        // Only the name as the plugin's documentation writes it.
        for info in ["Dataview", "dataviews", "data view", "js dataview", "task"] {
            let body = format!("```{info}\nLIST\n```\n");
            assert_eq!(found(&body), [], "{info}");
        }
    }

    #[test]
    fn a_fence_shown_inside_a_longer_fence_is_an_example() {
        let body = "````markdown\n```dataview\nLIST\n```\n````\n";
        assert_eq!(found(body), []);
    }

    #[test]
    fn every_block_is_counted() {
        let body = "```dataview\nLIST\n```\n\n글\n\n```dataview\nTABLE a\n```\n";
        assert_eq!(found(body), [(Notation::DataviewBlock, 2)]);
    }

    #[test]
    fn an_inline_query_is_inline_code_that_starts_with_an_equals_sign_and_a_space() {
        assert_eq!(
            found("값은 `= this.file.name` 이에요\n"),
            [(Notation::DataviewInline, 1)]
        );
        // The space that pads a code span is not part of its text.
        assert_eq!(
            found("값은 `` = this.file.name `` 이에요\n"),
            [(Notation::DataviewInline, 1)]
        );
    }

    #[test]
    fn inline_code_about_operators_is_not_an_inline_query() {
        for code in [
            "=",
            "==",
            "===",
            "=>",
            "= ",
            "=SUM(A1:A3)",
            "x = 1",
            "a == b",
        ] {
            let body = format!("연산자 `{code}` 설명\n");
            assert_eq!(found(&body), [], "{code}");
        }
    }

    #[test]
    fn inline_javascript_starts_with_a_dollar_and_an_equals_sign() {
        assert_eq!(
            found("수정한 날은 `$= dv.current().file.mtime` 이에요\n"),
            [(Notation::DataviewJsInline, 1)]
        );
        assert_eq!(
            found("`$=dv.current()`\n"),
            [(Notation::DataviewJsInline, 1)]
        );
        // The CSS attribute selector on its own is not a query.
        assert_eq!(found("선택자 `$=` 는 끝 글자를 봅니다\n"), []);
    }

    #[test]
    fn inline_code_in_a_code_block_is_not_looked_at() {
        let body = "```markdown\n값은 `= this.file.name` 이에요\n```\n";
        assert_eq!(found(body), []);
    }

    #[test]
    fn a_templater_command_in_text_is_found() {
        assert_eq!(
            found("오늘은 <% tp.date.now() %> 이에요\n"),
            [(Notation::TemplaterCommand, 1)]
        );
    }

    #[test]
    fn every_kind_of_templater_tag_is_found() {
        let body = "<%* const title = tp.file.title -%>\n<%+ tp.file.last_modified_date() %>\n<%- tp.date.now() _%>\n";
        assert_eq!(found(body), [(Notation::TemplaterCommand, 3)]);
    }

    #[test]
    fn a_templater_command_may_run_over_lines() {
        let body = "<%*\nconst a = 1;\nconst b = 2;\n%>\n\n글\n";
        assert_eq!(found(body), [(Notation::TemplaterCommand, 1)]);
    }

    #[test]
    fn a_templater_command_shown_in_code_is_an_example() {
        let body = "명령은 `<% tp.date.now() %>` 처럼 씁니다.\n\n```\n<% tp.file.title %>\n```\n";
        assert_eq!(found(body), []);
    }

    #[test]
    fn an_opening_tag_and_a_closing_tag_on_two_sides_of_code_do_not_pair() {
        // With the code taken out, `<%` and `%>` must not become one command.
        assert_eq!(found("앞 <`코드`% 뒤 %>\n"), []);
        assert_eq!(found("앞 <% 뒤 `코드` 끝\n"), []);
    }

    #[test]
    fn several_notations_in_one_note_come_in_a_fixed_order() {
        let body = "<% tp.date.now() %>\n\n`= this.a` 와 `= this.b`\n\n```tasks\nnot done\n```\n\n```dataview\nLIST\n```\n";
        assert_eq!(
            found(body),
            [
                (Notation::DataviewBlock, 1),
                (Notation::DataviewInline, 2),
                (Notation::TasksBlock, 1),
                (Notation::TemplaterCommand, 1),
            ]
        );
    }

    #[test]
    fn the_warning_names_the_note_the_notation_and_what_the_site_shows() {
        let path = Path::new("/vault/Notes/Daily.md");
        assert_eq!(
            warning(
                path,
                &Found {
                    notation: Notation::DataviewBlock,
                    places: 1
                }
            ),
            "warning: /vault/Notes/Daily.md: plugin syntax: Dataview query block (```dataview) in 1 place; the site shows it as a code block"
        );
        assert_eq!(
            warning(
                path,
                &Found {
                    notation: Notation::TemplaterCommand,
                    places: 3
                }
            ),
            "warning: /vault/Notes/Daily.md: plugin syntax: Templater command (<% … %>) in 3 places; the site shows it as text"
        );
    }
}
