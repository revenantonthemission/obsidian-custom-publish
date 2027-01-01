//! Footnotes written in a sentence: `글^[각주의 글]`.
//!
//! Obsidian's help ("Basic formatting syntax", Footnotes): "You can also
//! inline footnotes in a sentence. Note that the caret goes outside the
//! brackets." The app shows the number where the caret stands and the text
//! among the footnotes at the end of the note.
//!
//! The site's Markdown reader knows a footnote only as a reference with a
//! label and a definition somewhere else in the text. So each footnote
//! written in a sentence becomes that pair: `[^inline-1]` where it stood and
//! `[^inline-1]: 각주의 글` behind the last line. The reader numbers
//! footnotes by the order of their references, so these count along with the
//! ones the note wrote with labels.
//!
//! What is read as such a footnote:
//!
//! - `^[` up to the `]` that closes it. Brackets inside count
//!   (`^[see [this](url)]`). A backslash makes the punctuation behind it
//!   text: `\^[` starts nothing, and `\]` closes nothing.
//! - On one line. A footnote is part of a sentence; one that does not close
//!   on its line stays as written.
//! - With text in it. `^[]` stays as written.
//!
//! What is inside code or math is not read: the pass runs over a body whose
//! code and math a `CodeMask` took out, and it never reads a fence line.
//! Code and math inside a footnote come back in its definition.
//!
//! The text of a footnote is part of a sentence, so its definition is one
//! paragraph. Where the text starts the way a heading, a quote, a list item
//! or a rule does, a backslash keeps it text (`as_one_paragraph`).

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

/// A footnote label as a note writes it, in a reference or in front of a
/// definition: `[^label]`.
static LABEL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^([^\]\s]+)\]").unwrap());

/// What the labels this pass writes start with.
const LABEL_STEM: &str = "inline-";

/// `content` with every footnote written in a sentence as a reference with a
/// label, and the definitions behind the last line.
///
/// `content` is a note body as the passes of `transform.rs` read it: code
/// and math are out. A text without such a footnote comes back unchanged.
pub(crate) fn as_labelled(content: &str) -> String {
    if !content.contains("^[") {
        return content.to_string();
    }
    let mut labels = Labels::taken_in(content);
    let mut notes: Vec<Note> = Vec::new();
    let mut written = String::with_capacity(content.len() + 64);
    // Where in `written` the fence line stands that opened the fence the
    // walk is in. The same reading of fences as `transform_outside_fences`.
    let mut open_fence: Option<usize> = None;

    for whole in content.split_inclusive('\n') {
        let line = match whole.strip_suffix('\n') {
            Some(line) => line.strip_suffix('\r').unwrap_or(line),
            None => whole,
        };
        if line.starts_with("```") {
            open_fence = match open_fence {
                Some(_) => None,
                None => Some(written.len()),
            };
            written.push_str(whole);
        } else if open_fence.is_some() {
            written.push_str(whole);
        } else {
            written.push_str(&line_as_labelled(line, &mut labels, &mut notes));
            written.push_str(&whole[line.len()..]);
        }
    }
    if notes.is_empty() {
        return written;
    }

    let definitions = notes
        .iter()
        .map(|note| format!("[^{}]: {}", note.label, as_one_paragraph(&note.text)))
        .collect::<Vec<_>>()
        .join("\n\n");

    match open_fence {
        // The text ends inside a fence that is never closed, so every line
        // behind the fence line is code. The definitions stand in front of
        // that fence, where they are still read.
        Some(at) => {
            let (before, fence) = written.split_at(at);
            let before = before.trim_end_matches(['\n', '\r']);
            if before.is_empty() {
                format!("{definitions}\n\n{fence}")
            } else {
                format!("{before}\n\n{definitions}\n\n{fence}")
            }
        }
        None => {
            let ends_a_line = written.ends_with('\n');
            let body = written.trim_end_matches(['\n', '\r']);
            let mut whole = format!("{body}\n\n{definitions}");
            if ends_a_line {
                whole.push('\n');
            }
            whole
        }
    }
}

/// A footnote that a sentence held: the label it got and its text.
struct Note {
    label: String,
    text: String,
}

/// The labels of a text: the ones it uses, and the next free one to give.
struct Labels {
    /// In lower case: the Markdown reader does not tell `[^A]` from `[^a]`.
    taken: HashSet<String>,
    given: usize,
}

impl Labels {
    fn taken_in(content: &str) -> Self {
        let taken = LABEL_RE
            .captures_iter(content)
            .map(|found| found[1].to_lowercase())
            .collect();
        Self { taken, given: 0 }
    }

    /// The next label that the text does not use: `inline-1`, `inline-2`, …
    /// in the order the footnotes stand in the text, the same on every run.
    fn next(&mut self) -> String {
        loop {
            self.given += 1;
            let label = format!("{LABEL_STEM}{}", self.given);
            if self.taken.insert(label.clone()) {
                return label;
            }
        }
    }
}

/// One line with its footnotes as references. Their texts go to `notes`.
fn line_as_labelled(line: &str, labels: &mut Labels, notes: &mut Vec<Note>) -> String {
    // The walk is over bytes. Every byte it compares is ASCII, and an ASCII
    // byte is never part of a longer character, so every place it cuts the
    // line at is between characters.
    let bytes = line.as_bytes();
    let mut written = String::with_capacity(line.len());
    let mut copied = 0;
    let mut at = 0;
    while at < bytes.len() {
        if escapes_next(bytes, at) {
            at += 2;
        } else if bytes[at] == b'^' && bytes.get(at + 1) == Some(&b'[') {
            let text_start = at + 2;
            let text = closing_bracket(bytes, text_start)
                .map(|close| (close, line[text_start..close].trim()))
                .filter(|(_, text)| !text.is_empty());
            match text {
                Some((close, text)) => {
                    let label = labels.next();
                    written.push_str(&line[copied..at]);
                    written.push_str("[^");
                    written.push_str(&label);
                    written.push(']');
                    notes.push(Note {
                        label,
                        text: text.to_string(),
                    });
                    at = close + 1;
                    copied = at;
                }
                None => at = text_start,
            }
        } else {
            at += 1;
        }
    }
    written.push_str(&line[copied..]);
    written
}

/// Whether the byte at `at` is a backslash that makes the next byte text.
fn escapes_next(bytes: &[u8], at: usize) -> bool {
    bytes[at] == b'\\'
        && bytes
            .get(at + 1)
            .is_some_and(|next| next.is_ascii_punctuation())
}

/// The `]` that closes a bracket opened just before `from`.
fn closing_bracket(bytes: &[u8], from: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut at = from;
    while at < bytes.len() {
        if escapes_next(bytes, at) {
            at += 2;
            continue;
        }
        match bytes[at] {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// The text of a footnote as the first line of its definition, so that the
/// Markdown reader takes it as a paragraph: a backslash in front of what
/// would start a heading, a quote, a list item, a rule or a fence.
fn as_one_paragraph(text: &str) -> String {
    let bytes = text.as_bytes();
    let ends_a_marker = |at: usize| matches!(bytes.get(at), None | Some(b' ') | Some(b'\t'));

    // `1. ` and `1) `: the backslash goes in front of the delimiter, as the
    // help has it for a numbered list ("1\. ").
    let digits = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if (1..=9).contains(&digits)
        && matches!(bytes.get(digits), Some(b'.') | Some(b')'))
        && ends_a_marker(digits + 1)
    {
        return format!("{}\\{}", &text[..digits], &text[digits..]);
    }

    let starts_a_block = match bytes.first() {
        Some(b'#') => {
            let hashes = bytes.iter().take_while(|byte| **byte == b'#').count();
            hashes <= 6 && ends_a_marker(hashes)
        }
        Some(b'>') => true,
        Some(b'-') | Some(b'+') | Some(b'*') | Some(b'_') => ends_a_marker(1) || is_a_rule(bytes),
        Some(b'`') | Some(b'~') => {
            let marker = bytes[0];
            bytes.iter().take_while(|byte| **byte == marker).count() >= 3
        }
        _ => false,
    };
    if starts_a_block {
        format!("\\{text}")
    } else {
        text.to_string()
    }
}

/// Whether a line is a rule: three or more of one of `-`, `*`, `_`, with
/// nothing but spaces and tabs between them.
fn is_a_rule(bytes: &[u8]) -> bool {
    let marker = bytes[0];
    let marks = bytes.iter().filter(|byte| **byte == marker).count();
    marks >= 3
        && bytes
            .iter()
            .all(|byte| *byte == marker || *byte == b' ' || *byte == b'\t')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_footnote_in_a_sentence_becomes_a_reference_and_a_definition() {
        assert_eq!(
            as_labelled("본문^[인라인 각주 내용] 뒤"),
            "본문[^inline-1] 뒤\n\n[^inline-1]: 인라인 각주 내용"
        );
    }

    #[test]
    fn a_text_without_one_comes_back_as_it_is() {
        for text in ["", "글\n", "글[^1]\n\n[^1]: 각주\n", "a ^ [b]", "x^2"] {
            assert_eq!(as_labelled(text), text);
        }
    }

    #[test]
    fn footnotes_are_labelled_in_the_order_they_stand() {
        assert_eq!(
            as_labelled("하나^[첫째] 둘^[둘째]\n\n셋^[셋째]\n"),
            "하나[^inline-1] 둘[^inline-2]\n\n셋[^inline-3]\n\n\
             [^inline-1]: 첫째\n\n[^inline-2]: 둘째\n\n[^inline-3]: 셋째\n"
        );
    }

    #[test]
    fn the_line_ends_of_the_text_stay() {
        assert_eq!(
            as_labelled("가^[나]\r\n다\r\n"),
            "가[^inline-1]\r\n다\n\n[^inline-1]: 나\n"
        );
    }

    #[test]
    fn brackets_inside_count() {
        assert_eq!(
            as_labelled("글^[보기: [이름](https://example.com) 과 [둘]] 끝"),
            "글[^inline-1] 끝\n\n[^inline-1]: 보기: [이름](https://example.com) 과 [둘]"
        );
    }

    #[test]
    fn a_backslash_takes_a_bracket_out_of_the_count() {
        assert_eq!(
            as_labelled(r"글^[닫는 \] 괄호] 끝"),
            "글[^inline-1] 끝\n\n[^inline-1]: 닫는 \\] 괄호"
        );
    }

    #[test]
    fn a_backslash_in_front_of_the_caret_keeps_it_text() {
        assert_eq!(as_labelled(r"글\^[각주 아님] 끝"), r"글\^[각주 아님] 끝");
        // Two backslashes are a backslash; the caret behind them starts one.
        assert_eq!(
            as_labelled(r"글\\^[각주] 끝"),
            "글\\\\[^inline-1] 끝\n\n[^inline-1]: 각주"
        );
    }

    #[test]
    fn one_that_does_not_close_on_its_line_stays() {
        assert_eq!(as_labelled("글^[열고\n닫음] 끝"), "글^[열고\n닫음] 끝");
        assert_eq!(as_labelled("글^[[안] 끝"), "글^[[안] 끝");
    }

    #[test]
    fn an_empty_one_stays() {
        assert_eq!(as_labelled("글^[] 끝"), "글^[] 끝");
        assert_eq!(as_labelled("글^[  ] 끝"), "글^[  ] 끝");
        // What follows an empty one is still read.
        assert_eq!(
            as_labelled("글^[]^[각주]"),
            "글^[][^inline-1]\n\n[^inline-1]: 각주"
        );
    }

    #[test]
    fn a_label_the_text_uses_is_not_given_again() {
        assert_eq!(
            as_labelled(
                "가[^inline-1] 나^[새 각주] 다[^Inline-2]\n\n[^inline-1]: 쓴 것\n[^Inline-2]: 쓴 것"
            ),
            "가[^inline-1] 나[^inline-3] 다[^Inline-2]\n\n[^inline-1]: 쓴 것\n[^Inline-2]: 쓴 것\n\n\
             [^inline-3]: 새 각주"
        );
    }

    #[test]
    fn a_fence_line_and_what_stands_in_a_fence_are_not_read() {
        let text = "가^[각주]\n\n```text ^[글자]\n^[코드]\n```\n";
        assert_eq!(
            as_labelled(text),
            "가[^inline-1]\n\n```text ^[글자]\n^[코드]\n```\n\n[^inline-1]: 각주\n"
        );
    }

    #[test]
    fn the_definitions_stand_in_front_of_a_fence_that_never_closes() {
        assert_eq!(
            as_labelled("가^[각주]\n\n```\n끝나지 않는 코드\n"),
            "가[^inline-1]\n\n[^inline-1]: 각주\n\n```\n끝나지 않는 코드\n"
        );
        assert_eq!(
            as_labelled("```\n코드\n```\n가^[각주]\n```\n끝나지 않음"),
            "```\n코드\n```\n가[^inline-1]\n\n[^inline-1]: 각주\n\n```\n끝나지 않음"
        );
    }

    #[test]
    fn a_mark_of_the_code_mask_is_text_like_any_other() {
        let text = "가^[코드 \u{FDD0}0\u{FDD1} 와 식 \u{FDD0}1\u{FDD1}] 끝";
        assert_eq!(
            as_labelled(text),
            "가[^inline-1] 끝\n\n[^inline-1]: 코드 \u{FDD0}0\u{FDD1} 와 식 \u{FDD0}1\u{FDD1}"
        );
    }

    #[test]
    fn the_text_of_a_footnote_stays_one_paragraph() {
        let cases = [
            ("# 제목 아님", r"\# 제목 아님"),
            ("#태그", "#태그"),
            ("> 인용 아님", r"\> 인용 아님"),
            ("- 목록 아님", r"\- 목록 아님"),
            ("+ 목록 아님", r"\+ 목록 아님"),
            ("* 목록 아님", r"\* 목록 아님"),
            ("*기울임* 은 그대로", "*기울임* 은 그대로"),
            ("-5도", "-5도"),
            ("1. 번호 아님", r"1\. 번호 아님"),
            ("2) 번호 아님", r"2\) 번호 아님"),
            ("1.5배", "1.5배"),
            ("2027년", "2027년"),
            ("---", r"\---"),
            ("* * *", r"\* * *"),
            ("___", r"\___"),
            ("_기울임_", "_기울임_"),
            ("~~~", r"\~~~"),
            ("~~취소선~~", "~~취소선~~"),
            ("보통 글", "보통 글"),
        ];
        for (text, expected) in cases {
            assert_eq!(as_one_paragraph(text), expected, "{text}");
        }
    }
}
