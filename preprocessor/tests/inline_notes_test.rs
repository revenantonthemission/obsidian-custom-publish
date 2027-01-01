//! A footnote written in a sentence, `글^[각주]`, through the whole
//! transform of a note.
//!
//! The pass itself is tested in `src/inline_notes.rs`. These cases scan a
//! temporary on-disk vault and read the published body, to see the pass
//! where it stands among the others: over a body whose code and math are
//! out, over what a note embeds, and in front of the links and highlights,
//! which then read the definition like any other line.

mod common;

use common::put;
use obsidian_press::scanner::scan_vault;
use obsidian_press::transform::transform_content;
use obsidian_press::types::VaultIndex;
use tempfile::TempDir;

const TARGET: (&str, &str) = ("Target.md", "대상 글.\n");

/// Write the notes to a temporary vault and scan it.
fn vault(notes: &[(&str, &str)]) -> (TempDir, VaultIndex) {
    let tmp = TempDir::new().unwrap();
    for (name, body) in notes {
        put(tmp.path(), name, body);
    }
    let index = scan_vault(tmp.path()).unwrap();
    (tmp, index)
}

fn body(index: &VaultIndex, slug: &str) -> String {
    transform_content(index, index.slug_map[slug])
}

#[test]
fn the_definition_holds_what_the_other_passes_made_of_the_text() {
    // The `]` inside the code span closes nothing: code is out of the body
    // when the pass runs.
    let note = "글^[[[Target]] 과 `a ]` 코드, 식 $x_1$, ==형광==] 끝.\n";
    let (_tmp, index) = vault(&[TARGET, ("Note.md", note)]);

    assert_eq!(
        body(&index, "note"),
        "글[^inline-1] 끝.\n\n\
         [^inline-1]: <a href=\"/posts/target\">Target</a> 과 `a ]` 코드, 식 $$x_1$$, <mark>형광</mark>"
    );
}

#[test]
fn what_is_written_in_code_or_math_is_not_a_footnote() {
    let note = "\
코드 `x^[0]` 와 식 $a^[b]$ 는 그대로.

```
배열^[0]
```

$$
x^[2]
$$
";
    let (_tmp, index) = vault(&[("Note.md", note)]);
    let out = body(&index, "note");

    assert!(!out.contains("[^inline-"), "{out}");
    assert!(out.contains("`x^[0]`"), "{out}");
    assert!(out.contains("배열^[0]"), "{out}");
    assert!(out.contains("x^[2]"), "{out}");
}

#[test]
fn a_footnote_in_an_embedded_note_is_numbered_with_the_host() {
    let host = "![[Part]]\n\n본문^[본문의 각주] 끝.\n";
    let part = "부분^[부분의 각주] 끝.\n";
    let (_tmp, index) = vault(&[("Host.md", host), ("Part.md", part)]);
    let out = body(&index, "host");

    // One label for each, in the order they stand on the page.
    assert!(out.contains("부분[^inline-1] 끝."), "{out}");
    assert!(out.contains("본문[^inline-2] 끝."), "{out}");
    assert!(
        out.ends_with("[^inline-1]: 부분의 각주\n\n[^inline-2]: 본문의 각주"),
        "{out}"
    );
}

#[test]
fn it_counts_along_with_the_footnotes_that_have_labels() {
    let note = "\
하나[^1] 둘^[둘째] 셋[^note]

[^1]: 첫째
[^note]: 셋째
";
    let (_tmp, index) = vault(&[("Note.md", note)]);

    assert_eq!(
        body(&index, "note"),
        "하나[^1] 둘[^inline-1] 셋[^note]\n\n[^1]: 첫째\n[^note]: 셋째\n\n[^inline-1]: 둘째"
    );
}

#[test]
fn a_footnote_in_hidden_text_is_not_published() {
    let note = "\
보이는 글^[보이는 각주] 끝.

%%숨긴 글^[숨긴 각주]%%

<!-- 주석^[주석 안 각주] -->

%%
여러 줄^[여러 줄 각주]
%%
";
    let (_tmp, index) = vault(&[("Note.md", note)]);
    let out = body(&index, "note");

    assert!(out.contains("보이는 글[^inline-1] 끝."), "{out}");
    assert!(out.ends_with("[^inline-1]: 보이는 각주"), "{out}");
    // One definition, and nothing of what the note hides.
    assert_eq!(out.matches("[^inline-").count(), 2, "{out}");
    for hidden in ["숨긴", "주석 안", "여러 줄"] {
        assert!(!out.contains(hidden), "{hidden} in {out}");
    }
}

#[test]
fn a_note_without_one_is_published_as_before() {
    let note = "글[^1] 과 x^2, 그리고 a ^ [b].\n\n[^1]: 각주\n";
    let (_tmp, index) = vault(&[("Note.md", note)]);

    assert_eq!(body(&index, "note"), note.trim_end());
}
