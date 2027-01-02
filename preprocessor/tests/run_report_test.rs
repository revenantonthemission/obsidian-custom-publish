//! The run report (`run-report.json`): the warnings of a run, counted by
//! kind, for the publish record to carry (`warnings`, `output`). Real binary,
//! temporary vaults: the counts belong to one process.
//!
//! The report also holds the count of the syntax the site draws differently
//! from Obsidian (`gaps`); `syntax_gaps_test.rs` is about those numbers.
//! Here its place in the report is pinned.

mod common;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::{put, run_press, stderr_of, stdout_of};
use tempfile::TempDir;

const REPORT: &str = "run-report.json";

const KINDS: [&str; 8] = [
    "attachment",
    "diagram",
    "draft-link",
    "embed",
    "heading",
    "hidden-rest",
    "plugin-syntax",
    "source",
];

/// The rows of the syntax contract the report counts (`gaps::Gap::row`).
const GAP_ROWS: [&str; 17] = [
    "d18", "d23", "e10", "e11", "e12", "e13", "e19", "e20", "e34", "g17", "n04", "o02", "p07",
    "r01", "r02", "t01", "t02",
];

struct Vault {
    _tmp: TempDir,
    notes: PathBuf,
    pages: PathBuf,
    output: PathBuf,
}

fn vault() -> Vault {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().to_path_buf();
    Vault {
        notes: root.join("Vault/Notes"),
        pages: root.join("Vault/Pages"),
        output: root.join("out"),
        _tmp: tmp,
    }
}

fn note(body: &str) -> String {
    format!("---\npublished: 2026-01-02\n---\n{body}")
}

fn publish(v: &Vault) -> Output {
    run_press(&[
        v.notes.as_os_str(),
        v.output.as_os_str(),
        OsStr::new("--pages"),
        v.pages.as_os_str(),
    ])
}

fn stamp(v: &Vault) -> Output {
    run_press(&[
        OsStr::new("--stamp-published"),
        v.notes.as_os_str(),
        v.output.as_os_str(),
        OsStr::new("--pages"),
        v.pages.as_os_str(),
    ])
}

fn report_text(output: &Path) -> String {
    std::fs::read_to_string(output.join(REPORT)).unwrap()
}

/// The `warnings` of the report: kind → count.
fn counts(output: &Path) -> BTreeMap<String, u64> {
    let report: serde_json::Value = serde_json::from_str(&report_text(output)).unwrap();
    report["warnings"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(kind, count)| (kind.clone(), count.as_u64().unwrap()))
        .collect()
}

fn warning_lines(run: &Output) -> Vec<String> {
    stderr_of(run)
        .lines()
        .filter(|line| line.starts_with("warning:"))
        .map(str::to_string)
        .collect()
}

/// A vault that draws one warning of six kinds, and two of `plugin-syntax`.
fn vault_with_warnings() -> Vault {
    let v = vault();
    put(&v.notes, "Target.md", &note("## 있는 제목\n\n본문.\n"));
    // hidden-rest: a comment that starts its line and never closes.
    put(&v.notes, "Hidden.md", &note("보이는 글.\n\n%%\n숨긴 글.\n"));
    // plugin-syntax, twice: a block and an inline query in one note.
    put(
        &v.notes,
        "Query.md",
        &note("```dataview\nLIST\n```\n\n값은 `= this.file.name` 이에요.\n"),
    );
    // attachment: an image that is not in `attachment/`.
    put(&v.notes, "Picture.md", &note("![[missing.png]]\n"));
    // heading: a link to a heading the note does not have.
    put(&v.notes, "Link.md", &note("[[Target#없는 제목]] 참조.\n"));
    // embed: a note that embeds itself.
    put(&v.notes, "Loop.md", &note("앞.\n\n![[Loop]]\n"));
    // draft-link: a link to a note that waits in `Drafts`.
    put(&v.notes, "Later.md", &note("곧: [[Waiting]]\n"));
    put(&v.notes, "Drafts/Waiting.md", "쓰는 중.\n");
    // source: two posts with one slug.
    put(&v.notes, "a/Same.md", &note("하나.\n"));
    put(&v.notes, "b/Same.md", &note("둘.\n"));
    put(&v.pages, "About.md", "소개.\n");
    v
}

#[test]
fn a_run_without_warnings_lists_every_kind_with_zero() {
    let v = vault();
    put(&v.notes, "Post.md", &note("글.\n"));
    put(&v.pages, "About.md", "소개.\n");

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(warning_lines(&run), Vec::<String>::new());
    let counts = counts(&v.output);
    assert_eq!(counts.keys().map(String::as_str).collect::<Vec<_>>(), KINDS);
    assert!(counts.values().all(|count| *count == 0), "{counts:?}");
}

#[test]
fn the_report_is_the_schema_number_and_the_counts_and_nothing_else() {
    let v = vault();
    put(&v.notes, "Post.md", &note("글.\n"));

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(
        report_text(&v.output),
        r#"{
  "schema": 1,
  "warnings": {
    "attachment": 0,
    "diagram": 0,
    "draft-link": 0,
    "embed": 0,
    "heading": 0,
    "hidden-rest": 0,
    "plugin-syntax": 0,
    "source": 0
  },
  "syntax_gaps": {
    "d18": {
      "notes": 0,
      "places": 0
    },
    "d23": {
      "notes": 0,
      "places": 0
    },
    "e10": {
      "notes": 0,
      "places": 0
    },
    "e11": {
      "notes": 0,
      "places": 0
    },
    "e12": {
      "notes": 0,
      "places": 0
    },
    "e13": {
      "notes": 0,
      "places": 0
    },
    "e19": {
      "notes": 0,
      "places": 0
    },
    "e20": {
      "notes": 0,
      "places": 0
    },
    "e34": {
      "notes": 0,
      "places": 0
    },
    "g17": {
      "notes": 0,
      "places": 0
    },
    "n04": {
      "notes": 0,
      "places": 0
    },
    "o02": {
      "notes": 0,
      "places": 0
    },
    "p07": {
      "notes": 0,
      "places": 0
    },
    "r01": {
      "notes": 0,
      "places": 0
    },
    "r02": {
      "notes": 0,
      "places": 0
    },
    "t01": {
      "notes": 0,
      "places": 0
    },
    "t02": {
      "notes": 0,
      "places": 0
    }
  }
}"#
    );
}

#[test]
fn every_warning_line_is_counted_under_its_kind() {
    let v = vault_with_warnings();

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    let counts = counts(&v.output);
    let expected: BTreeMap<String, u64> = [
        ("attachment", 1),
        ("diagram", 0),
        ("draft-link", 1),
        ("embed", 1),
        ("heading", 1),
        ("hidden-rest", 1),
        ("plugin-syntax", 2),
        ("source", 1),
    ]
    .into_iter()
    .map(|(kind, count)| (kind.to_string(), count))
    .collect();
    assert_eq!(counts, expected, "stderr: {}", stderr_of(&run));

    // Nothing is counted that was not printed, and nothing printed is left
    // out.
    let lines = warning_lines(&run);
    assert_eq!(
        lines.len() as u64,
        counts.values().sum::<u64>(),
        "{lines:#?}"
    );
}

#[test]
fn the_warning_lines_read_as_they_did_before_they_were_counted() {
    let v = vault_with_warnings();

    let run = publish(&v);

    let lines = warning_lines(&run);
    for expected in [
        "warning: attachment not found: missing.png",
        "warning: heading '없는 제목' not found in 'Target'",
        "warning: ![[Loop]] in 'Loop' embeds text that it stands in; left as a link",
        "warning: slug collision 'same' — 'Same' overwrites 'Same'",
    ] {
        assert!(
            lines.iter().any(|line| line == expected),
            "{expected}\n{lines:#?}"
        );
    }
    assert!(
        lines
            .iter()
            .any(|line| line.contains("Hidden.md:6: hid the rest of the note: ")),
        "{lines:#?}"
    );
}

#[test]
fn the_report_holds_no_note_name_path_or_text() {
    let v = vault_with_warnings();
    // Syntax the site draws differently, so those counts are not all 0.
    put(
        &v.notes,
        "Secret.md",
        &note("#비밀태그 와 #비밀/하위\n\n> [!비밀종류] 비밀 제목\n> 비밀 내용\n"),
    );

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    let report = report_text(&v.output);
    assert!(
        !report.contains("비밀") && !report.contains("Secret"),
        "{report}"
    );
    // Everything outside the fixed names is a digit or JSON punctuation.
    let mut rest = report;
    for name in ["schema", "warnings", "syntax_gaps", "notes", "places"] {
        rest = rest.replace(&format!("\"{name}\""), "");
    }
    for kind in KINDS {
        rest = rest.replace(&format!("\"{kind}\""), "");
    }
    for row in GAP_ROWS {
        rest = rest.replace(&format!("\"{row}\""), "");
    }
    assert!(
        rest.chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_whitespace() || "{}:,".contains(c)),
        "{rest}"
    );
}

#[test]
fn a_plugin_notation_is_reported_for_posts_and_site_pages_once_for_each_note_and_notation() {
    let v = vault();
    put(
        &v.notes,
        "Daily.md",
        &note(
            "```dataview\nLIST\n```\n\n```dataview\nTABLE a\n```\n\n오늘은 <% tp.date.now() %> 이에요.\n",
        ),
    );
    put(&v.pages, "About.md", "```tasks\nnot done\n```\n");

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    let lines = warning_lines(&run);
    let daily = v.notes.canonicalize().unwrap().join("Daily.md");
    let about = v.pages.canonicalize().unwrap().join("About.md");
    assert_eq!(
        lines,
        [
            format!(
                "warning: {}: plugin syntax: Dataview query block (```dataview) in 2 places; the site shows it as a code block",
                daily.display()
            ),
            format!(
                "warning: {}: plugin syntax: Templater command (<% … %>) in 1 place; the site shows it as text",
                daily.display()
            ),
            format!(
                "warning: {}: plugin syntax: Tasks query block (```tasks) in 1 place; the site shows it as a code block",
                about.display()
            ),
        ]
    );
    assert_eq!(counts(&v.output)["plugin-syntax"], 3);
}

#[test]
fn a_plugin_notation_is_published_as_it_is_written() {
    let v = vault();
    put(
        &v.notes,
        "Daily.md",
        &note(
            "```dataview\nLIST\n```\n\n값은 `= this.file.name`, 오늘은 <% tp.date.now() %> 이에요.\n",
        ),
    );

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    let written = std::fs::read_to_string(v.output.join("posts/daily.md")).unwrap();
    assert!(written.contains("```dataview\nLIST\n```"), "{written}");
    assert!(
        written.contains("값은 `= this.file.name`, 오늘은 <% tp.date.now() %> 이에요."),
        "{written}"
    );
}

#[test]
fn a_plugin_notation_in_hidden_text_or_in_code_is_not_reported() {
    let v = vault();
    put(
        &v.notes,
        "Quiet.md",
        &note(
            "%%\n```dataview\nLIST\n```\n%%\n\n보이는 글 %% `= this.file.name` %% 끝.\n\n````markdown\n```dataview\nLIST\n```\n<% tp.date.now() %>\n````\n",
        ),
    );

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(warning_lines(&run), Vec::<String>::new());
    assert_eq!(counts(&v.output)["plugin-syntax"], 0);
}

#[test]
fn a_stamping_run_counts_the_warnings_of_reading_once() {
    let v = vault();
    // No `published`: the run stamps both and scans a second time.
    put(&v.notes, "a/Same.md", "하나.\n");
    put(&v.notes, "b/Same.md", "둘.\n");
    put(&v.notes, "Hidden.md", "보이는 글.\n\n%%\n숨긴 글.\n");
    put(&v.notes, "Query.md", "```dataview\nLIST\n```\n");

    let run = stamp(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert!(
        stdout_of(&run).contains("Stamped 4 posts with published date"),
        "stdout: {}",
        stdout_of(&run)
    );
    let lines = warning_lines(&run);
    let collisions = lines
        .iter()
        .filter(|line| line.starts_with("warning: slug collision 'same'"))
        .count();
    assert_eq!(collisions, 1, "{lines:#?}");

    let counts = counts(&v.output);
    assert_eq!(counts["source"], 1);
    assert_eq!(counts["hidden-rest"], 1);
    assert_eq!(counts["plugin-syntax"], 1);
    assert_eq!(
        lines.len() as u64,
        counts.values().sum::<u64>(),
        "{lines:#?}"
    );
}

#[test]
fn each_run_writes_its_own_report() {
    let v = vault();
    let hidden = put(&v.notes, "Hidden.md", &note("보이는 글.\n\n%%\n숨긴 글.\n"));

    let first = publish(&v);
    assert_eq!(
        first.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&first)
    );
    assert_eq!(counts(&v.output)["hidden-rest"], 1);

    // The author closes the comment.
    std::fs::write(&hidden, note("보이는 글.\n\n%%\n숨긴 글.\n%%\n")).unwrap();
    let second = publish(&v);
    assert_eq!(
        second.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&second)
    );
    assert_eq!(counts(&v.output)["hidden-rest"], 0);
}

#[test]
fn a_run_that_stops_at_a_check_leaves_the_earlier_output_and_its_report_as_they_were() {
    let v = vault();
    put(&v.notes, "Hidden.md", &note("보이는 글.\n\n%%\n숨긴 글.\n"));
    let first = publish(&v);
    assert_eq!(
        first.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&first)
    );
    let before = common::hash_tree(&v.output);

    // PUB001: nothing is written, so the report still describes the output
    // that lies next to it.
    put(
        &v.notes,
        "Odd.md",
        "---\npublished: 2026-01-02\nvisibility: secret\n---\n글.\n",
    );
    let second = publish(&v);

    assert_eq!(
        second.status.code(),
        Some(1),
        "stderr: {}",
        stderr_of(&second)
    );
    assert_eq!(common::hash_tree(&v.output), before);
}

#[test]
fn a_run_that_fails_after_it_began_to_write_leaves_no_report() {
    let v = vault();
    put(&v.notes, "Post.md", &note("글.\n"));
    let first = publish(&v);
    assert_eq!(
        first.status.code(),
        Some(0),
        "stderr: {}",
        stderr_of(&first)
    );
    assert!(v.output.join(REPORT).exists());

    // A diagram that cannot be drawn fails the run after the output was
    // written. The source is no D2, so the run fails with d2 installed and
    // without it.
    put(&v.notes, "Bad.md", &note("```d2\nx -> -> {{{ y\n```\n"));
    let second = publish(&v);

    assert_eq!(
        second.status.code(),
        Some(1),
        "stderr: {}",
        stderr_of(&second)
    );
    assert!(
        stderr_of(&second).contains("diagram render(s) failed"),
        "stderr: {}",
        stderr_of(&second)
    );
    assert!(
        !v.output.join(REPORT).exists(),
        "the report of the earlier run would describe output that is not its own"
    );
}

#[test]
fn the_report_is_not_listed_in_the_manifest_and_the_summary_stays_the_last_line() {
    let v = vault();
    put(&v.notes, "Post.md", &note("글.\n"));

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    let manifest = std::fs::read_to_string(v.output.join("manifest.json")).unwrap();
    assert!(!manifest.contains(REPORT), "{manifest}");
    assert_eq!(
        stdout_of(&run).lines().last(),
        Some("published 1 posts, 0 site pages, 0 assets")
    );
}
