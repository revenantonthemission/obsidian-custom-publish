//! Text hidden in the vault stays out of everything the run writes.
//!
//! Obsidian hides `%%…%%` comments and HTML comments in reading view, so a
//! note's author treats them as private. The case runs `obsidian-press` on a
//! temporary on-disk vault that holds every comment form, then reads every
//! file under OUTPUT: post bodies, the bodies of notes that embed the note,
//! the search index, previews, metadata and the graph.

mod common;

use std::ffi::OsStr;

use common::{hash_tree, put, run_press, shown, stderr_of};
use tempfile::TempDir;

/// Every hidden word in the vault starts with this.
const HIDDEN: &str = "zqhide";

const HOST: &str = "---
published: 2024-02-01
---
ZQSEEN01 %%ZQHIDE01%% ZQSEEN02 ^blk

## Section

ZQSEEN03

%%
ZQHIDE02
%%

ZQSEEN04 %%ZQHIDE03
ZQHIDE04%% ZQSEEN05

%% ZQHIDE05
ZQHIDE06 %%

<!-- ZQHIDE07 -->

<!--
ZQHIDE08
-->

> %%
> ZQHIDE09
> %%

%%
```js
ZQHIDE10
```
%%

%%[[Target]] ZQHIDE11%%

`%%ZQSEEN06%%`

## Other

ZQSEEN07

%%
ZQHIDE12
";

/// A `%%` after other text that never closes: Obsidian's two views disagree
/// on what it hides, so the rest of the note goes.
const OPEN_AFTER_TEXT: &str = "---
published: 2024-02-06
---
ZQSEEN11

ZQSEEN12 %%ZQHIDE14
ZQHIDE15
";

/// A code fence inside a block of math. By one reading the last line is code,
/// by the other it is a comment after the math.
const MATH_OR_CODE: &str = "---
published: 2024-02-07
---
ZQSEEN13

$$
```
$$

%%ZQHIDE16%%
";

/// A code block whose closing fence is followed by a tab, then a comment.
/// The tab does not keep the fence from closing the block, so the comment is
/// a comment and not code.
const FENCE_THEN_TAB: &str = "---
published: 2024-02-08
---
ZQSEEN15

```
ZQSEEN16
```\t

%%
ZQHIDE18
%%

ZQSEEN17
";

/// The line above a row of dashes, in the middle of a paragraph. Read as one
/// paragraph, the bar and the comment are inline code. Read as the head of a
/// table, the bar ends a cell and the comment is a comment.
const TABLE_OR_CODE: &str = "---
published: 2024-02-09
---
ZQSEEN18
ZQSEEN19 ``|%%ZQHIDE19%%`` x
| - | - |

ZQHIDE20
";

/// No frontmatter: a stamping run adds three lines above the body.
const NOT_STAMPED_YET: &str = "ZQSEEN14

%%
ZQHIDE17
";

struct Run {
    tmp: TempDir,
    files: std::collections::BTreeMap<String, Vec<u8>>,
    stderr: String,
}

impl Run {
    fn text(&self, rel: &str) -> String {
        let bytes = self
            .files
            .get(rel)
            .unwrap_or_else(|| panic!("{rel} was not written"));
        String::from_utf8_lossy(bytes).to_string()
    }
}

fn publish() -> Run {
    publish_with(&[])
}

fn publish_with(options: &[&str]) -> Run {
    let tmp = TempDir::new().unwrap();
    let notes = tmp.path().join("Vault/Notes");
    let pages = tmp.path().join("Vault/Pages");
    let output = tmp.path().join("out");

    put(&notes, "Host.md", HOST);
    put(
        &notes,
        "Embed Whole.md",
        "---\npublished: 2024-02-02\n---\nZQSEEN08\n\n![[Host]]\n",
    );
    put(
        &notes,
        "Embed Section.md",
        "---\npublished: 2024-02-03\n---\n![[Host#Section]]\n",
    );
    put(
        &notes,
        "Embed Block.md",
        "---\npublished: 2024-02-04\n---\n![[Host#^blk]]\n",
    );
    put(
        &notes,
        "Target.md",
        "---\npublished: 2024-02-05\n---\nZQSEEN09\n",
    );
    put(&notes, "Open After Text.md", OPEN_AFTER_TEXT);
    put(&notes, "Math Or Code.md", MATH_OR_CODE);
    put(&notes, "Fence Then Tab.md", FENCE_THEN_TAB);
    put(&notes, "Table Or Code.md", TABLE_OR_CODE);
    put(&notes, "Not Stamped Yet.md", NOT_STAMPED_YET);
    put(&pages, "About.md", "ZQSEEN10 %%ZQHIDE13%%\n");

    let mut args = vec![
        notes.as_os_str(),
        output.as_os_str(),
        OsStr::new("--pages"),
        pages.as_os_str(),
    ];
    args.extend(options.iter().map(OsStr::new));
    let run = run_press(&args);
    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));

    Run {
        files: hash_tree(&output),
        stderr: stderr_of(&run),
        tmp,
    }
}

/// The warning the run prints when it hides `note` from `line` to its end.
fn warning(run: &Run, note: &str, line: usize, reason: &str) -> String {
    let path = run.tmp.path().join("Vault/Notes").join(note);
    format!(
        "warning: {}:{line}: hid the rest of the note: {reason}",
        shown(&path)
    )
}

/// The lines of the run's stderr that say a note was cut short.
fn hidden_rest_lines(run: &Run) -> Vec<&str> {
    run.stderr
        .lines()
        .filter(|line| line.contains("hid the rest of the note"))
        .collect()
}

#[test]
fn no_written_file_holds_hidden_text() {
    let run = publish();

    let leaking: Vec<&String> = run
        .files
        .iter()
        .filter(|(_, bytes)| {
            String::from_utf8_lossy(bytes)
                .to_lowercase()
                .contains(HIDDEN)
        })
        .map(|(rel, _)| rel)
        .collect();

    assert!(leaking.is_empty(), "hidden text in: {leaking:?}");
    // The search index did read the note: a visible word is in it.
    assert!(
        run.text("search-index.json")
            .to_lowercase()
            .contains("zqseen03")
    );
}

#[test]
fn visible_text_around_comments_is_kept() {
    let run = publish();

    let host = run.text("posts/host.md");
    for seen in [
        "ZQSEEN01", "ZQSEEN02", "ZQSEEN03", "ZQSEEN04", "ZQSEEN05", "ZQSEEN07",
    ] {
        assert!(host.contains(seen), "{seen} missing from: {host}");
    }
    // Inside inline code the markers are text.
    assert!(host.contains("`%%ZQSEEN06%%`"), "inline code: {host}");
    // The text on both sides of a comment that spans lines ends on one line.
    assert!(host.contains("ZQSEEN04  ZQSEEN05"), "joined line: {host}");

    assert!(run.text("pages/about.md").contains("ZQSEEN10"));

    // A note that is cut short keeps what stands before the cut.
    let open = run.text("posts/open-after-text.md");
    assert!(
        open.contains("ZQSEEN11") && open.contains("ZQSEEN12"),
        "{open}"
    );
    assert!(run.text("posts/math-or-code.md").contains("ZQSEEN13"));
    let table = run.text("posts/table-or-code.md");
    assert!(
        table.contains("ZQSEEN18") && table.contains("ZQSEEN19"),
        "{table}"
    );

    // A comment below a code block goes without the text around it.
    let fence = run.text("posts/fence-then-tab.md");
    for seen in ["ZQSEEN15", "ZQSEEN16", "ZQSEEN17"] {
        assert!(fence.contains(seen), "{seen} missing from: {fence}");
    }
}

#[test]
fn a_note_cut_short_is_named_with_its_line_and_the_reason() {
    let run = publish();

    // The host ends in a block comment that is never closed.
    let host_line = HOST.lines().count() - 1;
    let mut expected = vec![
        warning(
            &run,
            "Host.md",
            host_line,
            "a comment that starts with %% is never closed",
        ),
        warning(
            &run,
            "Math Or Code.md",
            10,
            "a comment marker sits in code that is code by one reading of the $ signs in the note and math or text by another",
        ),
        warning(
            &run,
            "Not Stamped Yet.md",
            3,
            "a comment that starts with %% is never closed",
        ),
        warning(
            &run,
            "Open After Text.md",
            6,
            "a %% that does not start its line is never closed; Obsidian's editor reads a comment to the end of the note, its reading view may read none",
        ),
        warning(
            &run,
            "Table Or Code.md",
            5,
            "a comment marker sits in inline code that is not code when its line is read on its own or as a table row",
        ),
    ];
    let mut printed: Vec<String> = hidden_rest_lines(&run)
        .into_iter()
        .map(str::to_string)
        .collect();
    expected.sort();
    printed.sort();
    assert_eq!(printed, expected);
}

#[test]
fn a_stamping_run_names_each_note_once_with_the_line_it_has_afterwards() {
    let run = publish_with(&["--stamp-published"]);

    // Stamping put three lines of frontmatter above the body, and the run
    // read the notes twice.
    let stamped = warning(
        &run,
        "Not Stamped Yet.md",
        6,
        "a comment that starts with %% is never closed",
    );
    let lines = hidden_rest_lines(&run);
    assert_eq!(lines.len(), 5, "{:?}", lines);
    assert!(lines.contains(&stamped.as_str()), "{:?}", lines);
}

#[test]
fn embeds_carry_only_visible_text() {
    let run = publish();

    let whole = run.text("posts/embed-whole.md");
    assert!(whole.contains("ZQSEEN08") && whole.contains("ZQSEEN01") && whole.contains("ZQSEEN07"));

    let section = run.text("posts/embed-section.md");
    assert!(section.contains("ZQSEEN03") && section.contains("ZQSEEN05"));
    assert!(!section.contains("ZQSEEN07"), "next section: {section}");

    let block = run.text("posts/embed-block.md");
    assert!(block.contains("ZQSEEN01") && block.contains("ZQSEEN02"));
}

#[test]
fn a_link_inside_a_comment_is_not_a_link() {
    let run = publish();

    let target: serde_json::Value = serde_json::from_str(&run.text("meta/target.json")).unwrap();
    assert_eq!(target["backlinks"], serde_json::json!([]));

    let host: serde_json::Value = serde_json::from_str(&run.text("meta/host.json")).unwrap();
    assert_eq!(host["forward_links"], serde_json::json!([]));

    let graph = run.text("graph.json");
    assert!(
        !graph.contains("\"target\":\"target\"") && !graph.contains("\"target\": \"target\""),
        "graph edge to Target: {graph}"
    );
}
