//! The warnings of a run, counted by kind.
//!
//! A warning is a line on stderr that starts with `warning:`. The run goes
//! on after it. The nightly publish runs with nobody reading its log, so a
//! warning that is only printed is a warning nobody sees: diagrams once went
//! missing from the live site behind a green build that way
//! (`transform::diagram_failures`).
//!
//! So every warning goes through `warn`, which prints the line as it always
//! was printed and counts it under its kind. `main` writes the counts next
//! to the output (`output::write_run_report`), and the publish record takes
//! them from there (`site/scripts/post-deploy-check.mjs`,
//! `docs/ops/monitoring.md`).
//!
//! The counts carry no note name, path or text. The publish record leaves
//! the machine; the lines themselves stay in the log of the run.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// What a warning is about.
///
/// The name of a kind (`Kind::name`) is what the run report and the publish
/// record call it, and what an alert rule selects by. A name that is in use
/// is not changed; a new kind gets a new name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// An attachment that was not found or could not be copied.
    Attachment,
    /// A diagram whose file could not be written, or that did not render.
    /// (A diagram that did not render also fails the run.)
    Diagram,
    /// A link to a note that waits in `Drafts`, published as its words
    /// (`stops`). One warning for each note and each way the link is
    /// written there.
    DraftLink,
    /// An embed that was left as a link.
    Embed,
    /// A link or an embed that names a heading its note does not have.
    Heading,
    /// A note that was hidden from some line to its end, because a comment
    /// in it never closes or has no agreed end. One warning for each note.
    HiddenRest,
    /// A notation of a community plugin, published as it is written
    /// (`plugins`). One warning for each note and notation.
    PluginSyntax,
    /// A file that was read with a reservation: a symbolic link that was
    /// skipped, two posts with one slug, frontmatter that is not YAML, a
    /// code fence that is never closed.
    Source,
}

impl Kind {
    /// Every kind, in the order of their names.
    pub const ALL: [Kind; 8] = [
        Kind::Attachment,
        Kind::Diagram,
        Kind::DraftLink,
        Kind::Embed,
        Kind::Heading,
        Kind::HiddenRest,
        Kind::PluginSyntax,
        Kind::Source,
    ];

    /// The name in the run report: lowercase words joined by `-`.
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Attachment => "attachment",
            Kind::Diagram => "diagram",
            Kind::DraftLink => "draft-link",
            Kind::Embed => "embed",
            Kind::Heading => "heading",
            Kind::HiddenRest => "hidden-rest",
            Kind::PluginSyntax => "plugin-syntax",
            Kind::Source => "source",
        }
    }

    const fn slot(self) -> usize {
        self as usize
    }
}

/// How many warnings of each kind were given.
#[derive(Debug)]
pub struct Tally {
    counts: [AtomicUsize; Kind::ALL.len()],
}

impl Tally {
    pub const fn new() -> Self {
        Self {
            counts: [const { AtomicUsize::new(0) }; Kind::ALL.len()],
        }
    }

    /// Count one warning of `kind`.
    pub fn add(&self, kind: Kind) {
        self.counts[kind.slot()].fetch_add(1, Ordering::Relaxed);
    }

    /// The count of every kind by its name. A kind without a warning is
    /// listed with 0, so a reader can tell "none" from "not counted".
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        Kind::ALL
            .iter()
            .map(|kind| {
                (
                    kind.name(),
                    self.counts[kind.slot()].load(Ordering::Relaxed),
                )
            })
            .collect()
    }
}

impl Default for Tally {
    fn default() -> Self {
        Self::new()
    }
}

/// The tally of this process. One process is one run.
static RUN: Tally = Tally::new();

/// The lines given so far, so that a scan that is repeated gives no line a
/// second time (`repeating`).
#[derive(Debug)]
struct Given {
    lines: BTreeSet<(Kind, String)>,
    /// Set while a scan repeats one whose warnings were already given.
    repeating: bool,
}

impl Given {
    const fn new() -> Self {
        Self {
            lines: BTreeSet::new(),
            repeating: false,
        }
    }

    /// Whether a warning is given now. Either way it is remembered.
    ///
    /// Outside a repeat every warning is given, the same line as often as it
    /// comes. In a repeat only a line that was not given before is.
    fn admits(&mut self, kind: Kind, line: &str) -> bool {
        let new = self.lines.insert((kind, line.to_string()));
        new || !self.repeating
    }
}

static GIVEN: Mutex<Given> = Mutex::new(Given::new());

/// A panic elsewhere must not take the warnings with it.
fn given() -> MutexGuard<'static, Given> {
    GIVEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Give a warning: print `line` on stderr and count it under `kind`.
///
/// `line` is the whole line, `warning:` included, as it was printed before
/// warnings were counted.
pub fn warn(kind: Kind, line: impl Display) {
    let line = line.to_string();
    // Held while printing, so two threads never mix their lines.
    let mut given = given();
    if !given.admits(kind, &line) {
        return;
    }
    eprintln!("{line}");
    RUN.add(kind);
}

/// The warnings of this run so far, by the name of their kind.
pub fn counts() -> BTreeMap<&'static str, usize> {
    RUN.counts()
}

/// Run `f`, which reads again what the run has read once.
///
/// For the second scan of a stamping run. It reads the same notes as the
/// first, and a warning the first scan gave is not given again: twice in
/// the log it would be counted twice, and the count of a day would depend
/// on whether a date was stamped. A warning that is new, because a file
/// changed between the two scans, is given. (Two new warnings with the same
/// text count as one.)
pub fn repeating<T>(f: impl FnOnce() -> T) -> T {
    /// Puts the earlier state back, also when `f` does not return.
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            given().repeating = self.0;
        }
    }

    let _restore = Restore(std::mem::replace(&mut given().repeating, true));
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_listed_once_and_in_the_order_of_its_name() {
        let names: Vec<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(names, sorted);
        // `slot` indexes the counts by the order of declaration.
        for (at, kind) in Kind::ALL.iter().enumerate() {
            assert_eq!(kind.slot(), at, "{kind:?}");
        }
    }

    #[test]
    fn a_name_is_lowercase_words_joined_by_dashes() {
        for kind in Kind::ALL {
            let name = kind.name();
            assert!(
                name.split('-')
                    .all(|word| !word.is_empty()
                        && word.bytes().all(|byte| byte.is_ascii_lowercase())),
                "{name}"
            );
        }
    }

    #[test]
    fn a_new_tally_lists_every_kind_with_zero() {
        let tally = Tally::new();
        let counts = tally.counts();
        assert_eq!(counts.len(), Kind::ALL.len());
        assert!(counts.values().all(|count| *count == 0));
    }

    #[test]
    fn a_warning_is_counted_under_its_kind_only() {
        let tally = Tally::new();
        tally.add(Kind::HiddenRest);
        tally.add(Kind::HiddenRest);
        tally.add(Kind::PluginSyntax);

        let counts = tally.counts();
        assert_eq!(counts["hidden-rest"], 2);
        assert_eq!(counts["plugin-syntax"], 1);
        assert_eq!(counts.values().sum::<usize>(), 3);
    }

    #[test]
    fn outside_a_repeat_the_same_line_is_given_each_time() {
        let mut given = Given::new();
        assert!(given.admits(Kind::Source, "warning: unclosed code fence"));
        assert!(given.admits(Kind::Source, "warning: unclosed code fence"));
    }

    #[test]
    fn in_a_repeat_a_line_that_was_given_is_not_given_again() {
        let mut given = Given::new();
        assert!(given.admits(Kind::Source, "warning: slug collision 'a'"));

        given.repeating = true;
        assert!(!given.admits(Kind::Source, "warning: slug collision 'a'"));
        assert!(!given.admits(Kind::Source, "warning: slug collision 'a'"));
    }

    #[test]
    fn in_a_repeat_a_new_line_is_given_once() {
        let mut given = Given::new();
        assert!(given.admits(Kind::Source, "warning: slug collision 'a'"));

        given.repeating = true;
        assert!(given.admits(Kind::Source, "warning: slug collision 'b'"));
        assert!(!given.admits(Kind::Source, "warning: slug collision 'b'"));
        // The same text under another kind is another warning.
        assert!(given.admits(Kind::Heading, "warning: slug collision 'a'"));
    }

    #[test]
    fn after_a_repeat_every_line_is_given_again() {
        let mut given = Given::new();
        assert!(given.admits(Kind::Heading, "warning: heading 'x' not found in 'A'"));

        given.repeating = true;
        assert!(!given.admits(Kind::Heading, "warning: heading 'x' not found in 'A'"));
        given.repeating = false;

        // A note embedded by two others gives its warning for each.
        assert!(given.admits(Kind::Heading, "warning: heading 'x' not found in 'A'"));
    }
}
