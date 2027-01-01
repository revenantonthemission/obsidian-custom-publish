//! The count of the syntax the site draws differently from Obsidian
//! (`gaps`), as a run gives it: lines on stdout and `syntax_gaps` in the run
//! report. Real binary, temporary vaults.
//!
//! What a single notation is counted as is tested beside the code
//! (`src/gaps.rs`). These tests are about which notes are counted, where the
//! numbers go, and what the lines say and do not say.

mod common;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::{put, run_press, stderr_of, stdout_of};
use tempfile::TempDir;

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

/// The `syntax_gaps` of the report: row → (notes, places).
fn gaps(output: &Path) -> BTreeMap<String, (u64, u64)> {
    let text = std::fs::read_to_string(output.join("run-report.json")).unwrap();
    let report: serde_json::Value = serde_json::from_str(&text).unwrap();
    report["syntax_gaps"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(row, count)| {
            (
                row.clone(),
                (
                    count["notes"].as_u64().unwrap(),
                    count["places"].as_u64().unwrap(),
                ),
            )
        })
        .collect()
}

/// The rows of the report that are in use.
fn in_use(output: &Path) -> BTreeMap<String, (u64, u64)> {
    gaps(output)
        .into_iter()
        .filter(|(_, (notes, places))| *notes > 0 || *places > 0)
        .collect()
}

/// The lines of the count on stdout: the one that opens it and the ones
/// under it.
fn count_lines(run: &Output) -> Vec<String> {
    let stdout = stdout_of(run);
    let lines: Vec<&str> = stdout.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|line| line.starts_with("Obsidian syntax the site draws differently: "))
    else {
        return Vec::new();
    };
    let mut found = vec![lines[start].to_string()];
    found.extend(
        lines[start + 1..]
            .iter()
            .take_while(|line| line.starts_with("  "))
            .map(|line| line.to_string()),
    );
    found
}

fn expect(rows: &[(&str, u64, u64)]) -> BTreeMap<String, (u64, u64)> {
    rows.iter()
        .map(|(row, notes, places)| (row.to_string(), (*notes, *places)))
        .collect()
}

#[test]
fn a_vault_without_such_syntax_counts_every_row_as_zero() {
    let v = vault();
    put(&v.notes, "Post.md", &note("글 [[Other]] 와 ==형광==.\n"));
    put(&v.notes, "Other.md", &note("다른 글.\n"));
    put(&v.pages, "About.md", "소개.\n");

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    let gaps = gaps(&v.output);
    assert_eq!(gaps.len(), 17);
    assert!(gaps.values().all(|count| *count == (0, 0)), "{gaps:?}");
    assert_eq!(
        count_lines(&run),
        ["Obsidian syntax the site draws differently: 0 of 17 counted notations in use"]
    );
}

#[test]
fn posts_and_site_pages_are_counted_by_note_and_by_place() {
    let v = vault();
    put(
        &v.notes,
        "One.md",
        &note("#태그 하나 #태그 둘\n\n#상위/하위\n"),
    );
    put(
        &v.notes,
        "Two.md",
        &note("#태그\n\n> [!나만의] 제목\n> 내용\n\n식 $a \\label{x}$ 과 $\\eqref{x}$.\n"),
    );
    put(&v.pages, "About.md", "#소개태그\n\n용어\n: 뜻\n");

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(
        in_use(&v.output),
        expect(&[
            ("g17", 1, 1),
            ("n04", 1, 2),
            ("r01", 3, 4),
            ("r02", 1, 1),
            ("t01", 1, 1),
        ])
    );
    assert_eq!(
        count_lines(&run),
        [
            "Obsidian syntax the site draws differently: 5 of 17 counted notations in use",
            "  g17 callout of an unknown type (> [!type]): 1 note, 1 place",
            "  n04 equation label or reference (\\label, \\eqref, \\ref): 1 note, 2 places",
            "  r01 tag in the text (#tag): 3 notes, 4 places",
            "  r02 nested tag in the text (#tag/child): 1 note, 1 place",
            "  t01 definition list the site adds (term, then `: meaning`): 1 note, 1 place",
        ]
    );
}

#[test]
fn the_count_is_no_warning_and_the_summary_stays_the_last_line() {
    let v = vault();
    put(&v.notes, "Post.md", &note("#태그\n"));

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    let stderr = stderr_of(&run);
    assert!(
        !stderr.lines().any(|line| line.starts_with("warning:")),
        "{stderr}"
    );
    assert!(!stderr.contains("draws differently"), "{stderr}");

    let stdout = stdout_of(&run);
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        lines
            .last()
            .is_some_and(|line| line.starts_with("published ")),
        "{stdout}"
    );
    let count = lines
        .iter()
        .position(|line| line.starts_with("Obsidian syntax the site draws differently: "))
        .expect("the count is printed");
    assert!(count < lines.len() - 1, "{stdout}");

    // No warning of any kind was counted for it.
    let text = std::fs::read_to_string(v.output.join("run-report.json")).unwrap();
    let report: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        report["warnings"]
            .as_object()
            .unwrap()
            .values()
            .all(|count| count.as_u64() == Some(0)),
        "{text}"
    );
}

#[test]
fn what_is_not_published_is_not_counted() {
    let v = vault();
    // Hidden text and code.
    put(
        &v.notes,
        "Quiet.md",
        &note(
            "보이는 글 %% #숨긴태그 %% 끝.\n\n<!-- #주석태그 -->\n\n`#코드태그`\n\n```\n#블록태그\n```\n",
        ),
    );
    // The retired homepage note is read and never written.
    put(
        &v.notes,
        "Home.md",
        "---\npublished: 2026-01-01\nvisibility: homepage\n---\n#홈태그 #홈/하위\n",
    );
    // A draft is never opened.
    put(&v.notes, "Drafts/Waiting.md", "#초안태그\n");

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(in_use(&v.output), expect(&[]));
}

#[test]
fn the_lines_and_the_report_name_no_note_and_no_words_of_one() {
    let v = vault();
    put(
        &v.notes,
        "비밀 노트.md",
        &note("#비밀태그 [[비밀 문서.pdf]] ![[비밀 녹음.mp3]]\n\n> [!비밀종류] 비밀 제목\n"),
    );

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(
        in_use(&v.output),
        expect(&[("d18", 1, 1), ("e10", 1, 1), ("g17", 1, 1), ("r01", 1, 1)])
    );
    let lines = count_lines(&run);
    assert_eq!(lines.len(), 5, "{lines:#?}");
    for line in &lines {
        assert!(!line.contains("비밀"), "{line}");
    }
    let report = std::fs::read_to_string(v.output.join("run-report.json")).unwrap();
    assert!(!report.contains("비밀"), "{report}");
}

#[test]
fn a_stamping_run_counts_each_note_once() {
    let v = vault();
    // No `published`: the run stamps the note and scans a second time.
    put(&v.notes, "Post.md", "#태그 하나 #태그 둘\n");

    let run = stamp(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(in_use(&v.output), expect(&[("r01", 1, 2)]));
    let stdout = stdout_of(&run);
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.starts_with("Obsidian syntax the site draws differently: "))
            .count(),
        1,
        "{stdout}"
    );
}

#[test]
fn a_run_that_stops_prints_no_count() {
    let v = vault();
    put(&v.notes, "Post.md", &note("#태그 [[없는 노트]]\n"));

    let run = publish(&v);

    assert_eq!(run.status.code(), Some(1), "stdout: {}", stdout_of(&run));
    assert_eq!(count_lines(&run), Vec::<String>::new());
    assert!(!v.output.join("run-report.json").exists());
}
