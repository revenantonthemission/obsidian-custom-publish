//! What stops a publishing run in the text of a note (`stops`, `catalog`):
//! a link or an embed that names no note (PUB010), and a notation that the
//! site cannot show (PUB011). A link to a note that waits in `Drafts` does
//! not stop it: the run warns and goes on. Real binary, temporary vaults: a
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

// ------------------------------------------------ a note in `Drafts`

/// The warnings of a run about links to drafts, in the order printed.
fn draft_warnings(run: &Output) -> Vec<String> {
    stderr_of(run)
        .lines()
        .filter(|line| line.starts_with("warning:") && line.contains(": link to a draft: "))
        .map(str::to_string)
        .collect()
}

fn draft_warning(path: &str, written: &str, places: &str) -> String {
    format!(
        "warning: {path}: link to a draft: {written} in {places}; the site shows it as its words"
    )
}

fn page(v: &Vault, slug: &str) -> String {
    std::fs::read_to_string(v.output.join(format!("posts/{slug}.md"))).unwrap()
}

/// A link to a note that waits in `Drafts` does not stop the run (the
/// owner, 2026-12-27). The site shows the link as its words, as it did
/// before links were checked, and the run warns once for each way the note
/// writes the link.
#[test]
fn a_link_to_a_draft_publishes_as_its_words_and_is_warned_about() {
    let v = vault();
    let body = "곧 나올 글: [[초안 글]] 그리고 [[초안 글]], [[초안 글#제목|다른 이름]], [글](초안%20글.md)\n";
    let path = shown(&put(&v.notes, "A.md", &note(body)));
    put(&v.notes, "Drafts/초안 글.md", "아직 쓰는 중.\n");

    let run = assert_publishes(&v);

    assert_eq!(
        draft_warnings(&run),
        [
            draft_warning(&path, "[[초안 글]]", "2 places"),
            draft_warning(&path, "[[초안 글#제목|다른 이름]]", "1 place"),
            draft_warning(&path, "[…](초안%20글.md)", "1 place"),
        ]
    );
    let page = page(&v, "a");
    assert!(
        page.contains("곧 나올 글: 초안 글 그리고 초안 글, 다른 이름, 글"),
        "{page}"
    );
    assert!(!page.contains("[[") && !page.contains("]("), "{page}");
}

/// A draft is known by its directory entry alone. The run opens no file in
/// `Drafts`: a draft that is not text does not trouble it, nothing of the
/// draft is published or printed, and a stamping run leaves it as it is.
#[test]
fn a_draft_is_never_opened_published_or_stamped() {
    let v = vault();
    put(&v.notes, "A.md", &note("[[초안 글]]\n"));
    let drafts = v.notes.join("Drafts");
    std::fs::create_dir_all(&drafts).unwrap();
    // Not UTF-8: reading it as a note fails.
    std::fs::write(drafts.join("초안 글.md"), b"DRAFTSECRET \xff\xfe\n").unwrap();
    let drafts_before = hash_tree(&drafts);

    for run in [publish(&v), stamp(&v)] {
        assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
        assert_eq!(draft_warnings(&run).len(), 1, "stderr: {}", stderr_of(&run));
        assert!(!stdout_of(&run).contains("DRAFTSECRET"));
        assert!(!stderr_of(&run).contains("DRAFTSECRET"));
        for (file, bytes) in hash_tree(&v.output) {
            assert!(
                !bytes.windows(11).any(|window| window == b"DRAFTSECRET"),
                "{file} holds text of the draft"
            );
            assert!(!file.contains("초안"), "{file} is named after the draft");
        }
        assert_eq!(hash_tree(&drafts), drafts_before, "the draft is untouched");
    }
}

/// An embed stands for the text of its note. The text of a draft is not
/// published, so an embed of a draft stops the run as an embed of a note
/// that was never written does.
#[test]
fn an_embed_of_a_draft_stops_the_run() {
    let v = vault();
    let path = shown(&put(
        &v.notes,
        "A.md",
        &note("![[초안 글]]\n\n![[초안 글#제목]]\n"),
    ));
    put(&v.notes, "Drafts/초안 글.md", "## 제목\n\n아직 쓰는 중.\n");

    assert_stops(
        &v,
        &[
            format!("PUB010 {path}: embed names no published note: ![[초안 글]]"),
            format!("PUB010 {path}: embed names no published note: ![[초안 글#제목]]"),
        ],
    );
}

/// A name that neither a published note nor a draft has stops the run, with
/// links to drafts beside it or not.
#[test]
fn a_link_to_no_note_stops_the_run_beside_links_to_drafts() {
    let v = vault();
    let path = shown(&put(
        &v.notes,
        "A.md",
        &note("[[초안 글]] [[없는 노트]] [[초안 글 2]]\n"),
    ));
    put(&v.notes, "Drafts/초안 글.md", "아직 쓰는 중.\n");

    assert_stops(
        &v,
        &[
            format!("PUB010 {path}: link names no published note: [[없는 노트]]"),
            format!("PUB010 {path}: link names no published note: [[초안 글 2]]"),
        ],
    );
}

/// The name of a draft is read as the name of a published note is: without
/// regard to case, with or without `.md`, with or without its folders.
#[test]
fn a_draft_is_named_as_a_published_note_is() {
    let v = vault();
    let body = "[[Waiting]] [[waiting]] [[Waiting.md]] [[Drafts/Waiting]] [[Topic/Drafts/Deep]] [[deep]]\n";
    put(&v.notes, "A.md", &note(body));
    put(&v.notes, "Drafts/Waiting.md", "x");
    put(&v.notes, "Topic/Drafts/Deep.md", "x");

    let run = assert_publishes(&v);

    assert_eq!(draft_warnings(&run).len(), 6, "stderr: {}", stderr_of(&run));
}

/// A name written with folders names a draft only when the draft lies in
/// those folders.
#[test]
fn folders_that_a_draft_is_not_in_name_no_draft() {
    let v = vault();
    let path = shown(&put(&v.notes, "A.md", &note("[[다른 폴더/Waiting]]\n")));
    put(&v.notes, "Drafts/Waiting.md", "x");

    assert_stops(
        &v,
        &[format!(
            "PUB010 {path}: link names no published note: [[다른 폴더/Waiting]]"
        )],
    );
}

/// A draft lies in a `Drafts` folder of one of the two folders the run
/// reads, at any depth, or below such a folder.
#[test]
fn a_draft_lies_in_a_drafts_folder_of_the_run() {
    let v = vault();
    put(
        &v.notes,
        "A.md",
        &note("[[One]] [[Two]] [[Three]] [[Four]]\n"),
    );
    put(&v.notes, "Drafts/One.md", "x");
    put(&v.notes, "Topic/Drafts/Two.md", "x");
    put(&v.notes, "Drafts/Sub/Three.md", "x");
    put(&v.pages, "About.md", "소개.\n");
    put(&v.pages, "Drafts/Four.md", "x");

    let run = assert_publishes(&v);

    assert_eq!(draft_warnings(&run).len(), 4, "stderr: {}", stderr_of(&run));
}

/// What the walk never enters is not known as a draft either: a dot entry,
/// what lies behind a link, a file that is not Markdown, and a folder of
/// the vault that the run does not read. A link to such a name stops the
/// run.
#[test]
fn what_is_hidden_linked_or_outside_is_no_draft() {
    use std::os::unix::fs::symlink;

    let v = vault();
    put(&v.notes, "Drafts/.hidden/Hidden.md", "x");
    put(&v.notes, "Drafts/.Dotted.md", "x");
    put(&v.notes, "Drafts/Text.txt", "x");
    let elsewhere = put(&v.root, "Elsewhere/Outside.md", "x");
    put(&v.root, "Elsewhere/Drafts/Far.md", "x");
    symlink(&elsewhere, v.notes.join("Drafts/Linked.md")).unwrap();
    symlink(v.root.join("Elsewhere"), v.notes.join("Drafts/Mirror")).unwrap();
    let body = "[[Hidden]] [[.Dotted]] [[Text]] [[Outside]] [[Far]] [[Linked]]\n";
    let path = shown(&put(&v.notes, "A.md", &note(body)));

    assert_stops(
        &v,
        &["Hidden", ".Dotted", "Text", "Outside", "Far", "Linked"]
            .map(|name| format!("PUB010 {path}: link names no published note: [[{name}]]")),
    );
}

/// A published note comes before a draft of the same name: the link leads
/// to the published note, and nothing is warned about.
#[test]
fn a_published_note_comes_before_a_draft_of_the_same_name() {
    let v = vault();
    put(&v.notes, "A.md", &note("[[B]]\n"));
    put(&v.notes, "B.md", &note("나온 글.\n"));
    put(&v.notes, "Drafts/B.md", "고쳐 쓰는 중.\n");

    let run = assert_publishes(&v);

    assert_eq!(draft_warnings(&run), Vec::<String>::new());
    assert!(
        page(&v, "a").contains(r#"<a href="/posts/b">B</a>"#),
        "{}",
        page(&v, "a")
    );
}

/// A file restored through iCloud can come back with a decomposed name. A
/// link, which Obsidian writes composed, still names it.
#[test]
fn a_draft_whose_file_name_is_decomposed_is_found() {
    use unicode_normalization::UnicodeNormalization;

    let v = vault();
    put(&v.notes, "A.md", &note("[[초안 글]]\n"));
    let decomposed: String = "초안 글.md".nfd().collect();
    assert_ne!(decomposed, "초안 글.md");
    put(&v.notes.join("Drafts"), &decomposed, "x");

    let run = assert_publishes(&v);

    assert_eq!(draft_warnings(&run).len(), 1, "stderr: {}", stderr_of(&run));
}

/// A site page is read like a post.
#[test]
fn a_site_page_that_links_to_a_draft_is_warned_about() {
    let v = vault();
    put(&v.notes, "A.md", &note("글.\n"));
    put(&v.notes, "Drafts/초안 글.md", "x");
    let path = shown(&put(&v.pages, "About.md", "소개. [[초안 글]]\n"));

    let run = assert_publishes(&v);

    assert_eq!(
        draft_warnings(&run),
        [draft_warning(&path, "[[초안 글]]", "1 place")]
    );
}

/// A stamping run reads the notes twice. The warning is given once.
#[test]
fn a_stamping_run_warns_about_a_link_to_a_draft_once() {
    let v = vault();
    let path = shown(&put(&v.notes, "A.md", "날짜가 없는 글. [[초안 글]]\n"));
    put(&v.notes, "Drafts/초안 글.md", "x");

    let run = stamp(&v);

    assert_eq!(run.status.code(), Some(0), "stderr: {}", stderr_of(&run));
    assert!(
        stdout_of(&run).contains("Stamped 1 posts"),
        "{}",
        stdout_of(&run)
    );
    assert_eq!(
        draft_warnings(&run),
        [draft_warning(&path, "[[초안 글]]", "1 place")]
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
