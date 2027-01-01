use clap::Parser;
use std::path::{Path, PathBuf};

use obsidian_press::boundary::{
    PagesFolder, pages_empty_notice, pages_missing_notice, pages_not_given_notice,
    resolve_run_folders,
};
use obsidian_press::catalog::{PublicationCatalog, report_diagnostics};
use obsidian_press::gaps::Census;
use obsidian_press::output::{write_output, write_run_report};
use obsidian_press::scanner::{scan_sources, stamp_published_dates};
use obsidian_press::warnings::{self, Kind};

#[derive(Parser)]
#[command(name = "obsidian-press")]
#[command(about = "Obsidian vault to static site preprocessor")]
struct Cli {
    /// Posts folder of the Obsidian vault (Areas/Notes)
    #[arg(value_name = "NOTES")]
    vault: PathBuf,
    /// Output directory
    output: PathBuf,
    /// Site pages folder (Areas/Pages); optional, never stamped
    #[arg(long, value_name = "PAGES")]
    pages: Option<PathBuf>,
    /// Stamp today's date as `published` in posts-folder notes that lack it
    #[arg(long)]
    stamp_published: bool,
}

/// RunCoordinator (U1 security-design §6, L5): guard → notice → scan →
/// catalog → stamp → rescan if anything was stamped → catalog → write →
/// diagram check → run report → syntax counts → summary.
/// No vault write or output deletion happens before the guard and the first
/// full catalog pass succeed (BR4.1; NFR5.5).
fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // BoundaryGuard first: nothing is read, stamped or deleted until the three
    // folders are known not to overlap (BR1.2, BR1.3; NFR5.4).
    let folders = match resolve_run_folders(&cli.vault, cli.pages.as_deref(), &cli.output) {
        Ok(folders) => folders,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(error.exit_code());
        }
    };

    // At most one pages notice before the scan (BR1.3; NFR5.10, NFR5.15).
    let pages_root = match &folders.pages {
        PagesFolder::NotGiven => {
            eprintln!("{}", pages_not_given_notice());
            None
        }
        PagesFolder::Missing(path) => {
            eprintln!("{}", pages_missing_notice(path));
            None
        }
        PagesFolder::Present(path) => Some(path.as_path()),
    };

    let mut scanned = scan_and_check(&cli.vault, &folders.notes, pages_root, true)?;

    if cli.stamp_published {
        // Stamping walks NOTES only and writes only files the walker yielded
        // (BR4.2; NFR5.6). It reports how many files it rewrote, so the second
        // scan runs only when something changed (performance-design §1).
        println!("Stamping published dates...");
        let count = stamp_published_dates(&folders.notes)?;
        println!("Stamped {count} posts with published date");
        if count > 0 {
            // The first scan gave the warnings of reading the folders. The
            // rescan gives only those that are new, so none is printed or
            // counted twice.
            scanned = warnings::repeating(|| {
                scan_and_check(&cli.vault, &folders.notes, pages_root, false)
            })?;
        }
    }

    // Notes that were cut short at a comment with no agreed end. Printed for
    // the scan that is published, so each line number is the one in the file
    // as stamping left it. The run goes on: the hidden part stays unpublished
    // and the note's author fixes the comment.
    for warning in &scanned.hidden_rest {
        warnings::warn(Kind::HiddenRest, warning);
    }
    // Notations of community plugins, which the site shows as written.
    for warning in &scanned.plugin_syntax {
        warnings::warn(Kind::PluginSyntax, warning);
    }
    // Links to notes that wait in `Drafts`, which the site shows as their
    // words. They come alive when the draft is published.
    for warning in scanned.catalog.draft_link_warnings() {
        warnings::warn(Kind::DraftLink, warning);
    }

    println!("Writing output to {:?}", cli.output);
    let summary = match write_output(&scanned.catalog, &folders.output) {
        Ok(summary) => summary,
        Err(e) => {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
    };

    // Output is written first on purpose: the operator should be able to
    // inspect exactly what was produced. But a run that dropped diagrams must
    // not report success — 65 missing diagrams reached production behind a
    // green build precisely because these were warnings and nothing read them.
    let failures = obsidian_press::transform::diagram_failures();
    if !failures.is_empty() {
        anyhow::bail!(obsidian_press::transform::diagram_failure_message(
            &failures
        ));
    }

    // What the run warned about, by kind, for the publish record to carry
    // (`warnings`). Written last: every warning has been given by now.
    if let Err(e) = write_run_report(&folders.output, &warnings::counts(), &scanned.syntax_gaps) {
        eprintln!("{e:#}");
        std::process::exit(1);
    }

    // How much the notes use the syntax the site draws differently from
    // Obsidian (`gaps`): numbers for ordering work, no warning and no note
    // name. The same numbers are in the run report.
    for line in scanned.syntax_gaps.lines() {
        println!("{line}");
    }

    // The summary is the last stdout line, printed only on success, after the
    // diagram check (NFR4.4; observability-design §2 row 8).
    println!("{}", summary.line());
    Ok(())
}

/// What a scan that passed the catalog checks gives the run.
struct Scanned {
    catalog: PublicationCatalog,
    /// One warning line for each note whose rest was hidden.
    hidden_rest: Vec<String>,
    /// One warning line for each note and plugin notation.
    plugin_syntax: Vec<String>,
    /// The count of the notations the site draws differently.
    syntax_gaps: Census,
}

/// Scan both folders and build the catalog. Every catalog finding is reported
/// in one sorted batch and exits 1 before anything is stamped or written
/// (BR2.7). `first` marks the first scan: only it gives the empty-pages
/// notice, so a stamping run never repeats it. The warnings of reading the
/// folders (skipped links among them) are given by both scans; the caller
/// runs the second inside `warnings::repeating`, which gives a line once.
/// The warnings that belong to single notes come back as lines; the caller
/// prints them for the scan it publishes from.
fn scan_and_check(
    shown_vault: &Path,
    notes: &Path,
    pages_root: Option<&Path>,
    first: bool,
) -> anyhow::Result<Scanned> {
    println!("Scanning vault: {shown_vault:?}");
    let scan = scan_sources(notes, pages_root, true)?;
    println!(
        "Found {} sources ({} site pages)",
        scan.index.posts.len(),
        scan.page_count
    );
    // "Empty" is decided after the PAGES walk, so it uses exactly the walker's
    // skip rules (reliability-design §2).
    if first
        && let Some(path) = pages_root
        && scan.page_count == 0
    {
        eprintln!("{}", pages_empty_notice(path));
    }

    let hidden_rest = scan.hidden_rest_warnings;
    let plugin_syntax = scan.plugin_syntax_warnings;
    let syntax_gaps = scan.syntax_gaps;
    match PublicationCatalog::build(scan.index) {
        Ok(catalog) => Ok(Scanned {
            catalog,
            hidden_rest,
            plugin_syntax,
            syntax_gaps,
        }),
        Err(diags) => {
            report_diagnostics(&diags);
            std::process::exit(1);
        }
    }
}
