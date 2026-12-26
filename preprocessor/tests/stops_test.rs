//! What stops a publishing run in the text of a note (`stops`, `catalog`):
//! a link or an embed that names no published note (PUB010), and a notation
//! that the site cannot show (PUB011). Real binary, temporary vaults: a
//! stopped run must have stamped and written nothing.

mod common;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::{hash_tree, put, run_press, stderr_of, stdout_of};
use tempfile::TempDir;

struct Vault {
    _tmp: TempDir,
    root: PathBuf,
    notes: PathBuf,
    pages: PathBuf,
    output: PathBuf,
}

/// An empty vault and an OUTPUT that holds a file of an earlier run, so a
/// deletion would show.
fn vault() -> Vault {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("Vault");
    let output = tmp.path().join("out");
    put(&output, "posts/old.md", "earlier run");
    Vault {
        notes: root.join("Notes"),
        pages: root.join("Pages"),
        root,
        output,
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

/// The path the binary prints for a file of the vault.
fn shown(path: &Path) -> String {
    std::fs::canonicalize(path).unwrap().display().to_string()
}

/// The `PUB` lines of a run, in the order they were printed.
fn coded(run: &Output) -> Vec<String> {
    stderr_of(run)
        .lines()
        .filter(|line| line.starts_with("PUB"))
        .map(str::to_string)
        .collect()
}

/// Publish `v` expecting the run to stop with exactly `expected`, each line
/// without its code and path: exit 1, no summary line, the vault and OUTPUT
/// as they were.
fn assert_stops(v: &Vault, expected: &[String]) {
    let vault_before = hash_tree(&v.root);
    let output_before = hash_tree(&v.output);

    let run = publish(v);

    assert_eq!(run.status.code(), Some(1), "stderr: {}", stderr_of(&run));
    assert_eq!(coded(&run), expected);
    assert!(
        !stdout_of(&run).contains("published "),
        "a stopped run prints no summary: {}",
        stdout_of(&run)
    );
    assert_eq!(hash_tree(&v.root), vault_before, "the vault is untouched");
    assert_eq!(
        hash_tree(&v.output),
        output_before,
        "OUTPUT is as the earlier run left it"
    );
}

fn assert_publishes(v: &Vault) -> Output {
    let run = publish(v);
    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(coded(&run), Vec::<String>::new());
    run
}

// ------------------------------------------------------------- PUB010

#[test]
fn a_link_to_a_note_that_is_not_there_stops_the_run() {
    let v = vault();
    let path = put(&v.notes, "A.md", &note("앞 [[없는 노트]] 뒤\n"));
    put(&v.notes, "B.md", &note("다른 글.\n"));

    assert_stops(
        &v,
        &[format!(
            "PUB010 {}: link names no published note: [[없는 노트]]",
            shown(&path)
        )],
    );
}

#[test]
fn every_way_of_naming_a_missing_note_is_reported_once() {
    let v = vault();
    let body = "\
[[없는 노트]] 그리고 다시 [[없는 노트]]

[[없는 노트#제목|이름]]

![[없는 노트]]

![[없는 노트#^block]]

[글](없는%20노트.md)
";
    let path = shown(&put(&v.notes, "A.md", &note(body)));

    assert_stops(
        &v,
        &[
            format!("PUB010 {path}: link names no published note (in 2 places): [[없는 노트]]"),
            format!("PUB010 {path}: link names no published note: [[없는 노트#제목|이름]]"),
            format!("PUB010 {path}: embed names no published note: ![[없는 노트]]"),
            format!("PUB010 {path}: embed names no published note: ![[없는 노트#^block]]"),
            format!("PUB010 {path}: link names no published note: […](없는%20노트.md)"),
        ],
    );
}

/// A note that is written but not published is not there for the run: the
/// walker opens neither `Drafts` nor a dot folder.
#[test]
fn a_link_to_a_draft_stops_the_run() {
    let v = vault();
    let path = shown(&put(&v.notes, "A.md", &note("곧 나올 글: [[초안 글]]\n")));
    put(&v.notes, "Drafts/초안 글.md", "아직 쓰는 중.\n");

    assert_stops(
        &v,
        &[format!(
            "PUB010 {path}: link names no published note: [[초안 글]]"
        )],
    );
}

#[test]
fn a_site_page_is_read_like_a_post() {
    let v = vault();
    put(&v.notes, "A.md", &note("글.\n"));
    let path = shown(&put(&v.pages, "About.md", "소개. [[없는 노트]]\n"));

    assert_stops(
        &v,
        &[format!(
            "PUB010 {path}: link names no published note: [[없는 노트]]"
        )],
    );
}

#[test]
fn links_to_every_kind_of_note_of_the_run_publish() {
    let v = vault();
    let body = "\
[[B]] [[b]] [[B.md]] [글](B.md) ![[B]]

[[About]] [[Home]] [글](Home.md)

[[#제목]]

## 제목
";
    put(&v.notes, "A.md", &note(body));
    put(&v.notes, "B.md", &note("다른 글.\n"));
    put(
        &v.notes,
        "Home.md",
        "---\npublished: 2026-01-01\nvisibility: homepage\n---\n홈.\n",
    );
    put(&v.pages, "About.md", "소개.\n");

    assert_publishes(&v);
}

/// The retired homepage note is never published, so what it links to is
/// not the run's business.
#[test]
fn the_retired_homepage_note_is_not_read() {
    let v = vault();
    put(&v.notes, "A.md", &note("글.\n"));
    put(
        &v.notes,
        "Home.md",
        "---\npublished: 2026-01-01\nvisibility: homepage\n---\n[[없는 노트]]\n\n```query\ntag:#a\n```\n",
    );

    assert_publishes(&v);
}

#[test]
fn what_is_code_or_hidden_stops_nothing() {
    let v = vault();
    let body = "\
`[[없는 노트]]`

```md
[[없는 노트]] ![[보드.canvas]]
```

%%[[숨긴 없는 노트]]%%

<!-- [[주석의 없는 노트]] -->

````md
```query
tag:#a
```
````
";
    put(&v.notes, "A.md", &note(body));

    assert_publishes(&v);
}

/// A file that is not a note is no missing note. An image that is not there
/// stays a warning of the writer.
#[test]
fn names_of_files_stop_nothing() {
    let v = vault();
    let body = "[[문서.pdf]] [[그림.png]] ![[소리.mp3]] ![[영상.mp4]] ![[문서.pdf#page=2]]\n\n![[그림.png]]\n";
    put(&v.notes, "A.md", &note(body));

    let run = assert_publishes(&v);
    assert!(
        stderr_of(&run).contains("warning: attachment not found: 그림.png"),
        "stderr: {}",
        stderr_of(&run)
    );
}

// ------------------------------------------------------------- PUB011

#[test]
fn what_the_site_cannot_show_stops_the_run() {
    let v = vault();
    let body = "\
```query
tag:#example
```

```base
views: []
```

![[보드.canvas]]

![[표.base#보기]]
";
    let path = shown(&put(&v.notes, "A.md", &note(body)));

    assert_stops(
        &v,
        &[
            format!(
                "PUB011 {path}: embed of a canvas, which the site cannot show: ![[보드.canvas]]"
            ),
            format!(
                "PUB011 {path}: embed of a base, which the site cannot show: ![[표.base#보기]]"
            ),
            format!("PUB011 {path}: search query block (```query), which the site cannot show"),
            format!("PUB011 {path}: Bases block (```base), which the site cannot show"),
        ],
    );
}

/// A link to a canvas or to a base is a link to a file, like a link to a
/// PDF. Only an embed asks the site to show one.
#[test]
fn a_link_to_a_canvas_or_a_base_publishes() {
    let v = vault();
    put(&v.notes, "A.md", &note("[[보드.canvas]] [[표.base]]\n"));

    assert_publishes(&v);
}

// ------------------------------------------------------- the whole batch

/// Every finding of a run comes in one batch, sorted by path and then by
/// code, so one run names all there is to fix.
#[test]
fn the_findings_of_all_notes_come_in_one_sorted_batch() {
    let v = vault();
    let a = shown(&put(
        &v.notes,
        "A.md",
        &note("```query\ntag:#a\n```\n\n[[없는 노트]]\n"),
    ));
    let b = shown(&put(
        &v.notes,
        "B.md",
        "---\nvisibility: mystery\n---\n![[없는 노트]]\n",
    ));

    assert_stops(
        &v,
        &[
            format!("PUB010 {a}: link names no published note: [[없는 노트]]"),
            format!("PUB011 {a}: search query block (```query), which the site cannot show"),
            format!("PUB001 {b}: unknown visibility value \"mystery\""),
            format!("PUB010 {b}: embed names no published note: ![[없는 노트]]"),
        ],
    );
}

/// The run stops before the stamping, so a note that lacks its date keeps
/// its file as it is.
#[test]
fn a_stopped_run_stamps_nothing() {
    let v = vault();
    put(&v.notes, "A.md", "날짜가 없는 글. [[없는 노트]]\n");
    put(&v.notes, "B.md", "날짜가 없는 다른 글.\n");
    let vault_before = hash_tree(&v.root);
    let output_before = hash_tree(&v.output);

    let run = stamp(&v);

    assert_eq!(run.status.code(), Some(1), "stderr: {}", stderr_of(&run));
    assert_eq!(coded(&run).len(), 1);
    assert!(
        !stdout_of(&run).contains("Stamping"),
        "stdout: {}",
        stdout_of(&run)
    );
    assert_eq!(hash_tree(&v.root), vault_before, "no note was stamped");
    assert_eq!(hash_tree(&v.output), output_before);
}

/// Stamping does not change what a link names, so a vault that publishes
/// publishes with stamping too, and the second reading finds nothing new.
#[test]
fn a_stamping_run_reads_the_links_of_the_stamped_notes() {
    let v = vault();
    put(&v.notes, "A.md", "날짜가 없는 글. [[B]]\n");
    put(&v.notes, "B.md", "날짜가 없는 다른 글. [[A]]\n");

    let run = stamp(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert_eq!(coded(&run), Vec::<String>::new());
    assert!(
        stdout_of(&run).contains("Stamped 2 posts"),
        "stdout: {}",
        stdout_of(&run)
    );
}
