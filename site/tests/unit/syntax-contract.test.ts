// The judge of the Obsidian syntax contract (scripts/syntax/contract.mjs).
//
// It publishes the notes in fixtures/vault/Syntax with the real preprocessor,
// renders each one with the site's own renderMarkdown, and holds every row to
// its recorded status: a 'same' row must pass all of its checks, a 'gap' row
// must still fail at least one. A gap that starts passing fails the run until
// the row is moved to 'same', so the list of gaps never changes unseen.
//
// A row with `stops` holds a note that the build must refuse. Those notes
// stay out of the vault the other rows are published from, and each is
// judged by a run of its own: that vault with the one note added.
//
// The preprocessor binary must exist; `just verify-fast` and the nightly
// pipeline build it before this suite runs.
//
// Working on one row:
//   npx vitest run --config vitest.config.ts tests/unit/syntax-contract.test.ts -t d05
//   SYNTAX_CONTRACT_KEEP=1 …   keeps the published output and writes html/<id>.html
import { spawnSync } from 'node:child_process';
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative, resolve, sep } from 'node:path';
import { afterAll, beforeAll, describe, expect, test } from 'vitest';

import {
  GENERATED_NOTES,
  GROUNDS,
  KINDS,
  SUPPORT_NOTES,
  UNCOUNTED_GAPS,
  hiddenMarker,
  rows,
  type SyntaxRow,
} from '../../scripts/syntax/contract.mjs';
import { DOCUMENT, renderTable, tableIn } from '../../scripts/syntax/table.mjs';
import { renderMarkdown } from '../../src/lib/render.js';

const SITE_ROOT = resolve(import.meta.dirname, '..', '..');
const REPO_ROOT = resolve(SITE_ROOT, '..');
const VAULT = join(REPO_ROOT, 'fixtures', 'vault', 'Syntax');
const PREPROCESSOR = join(REPO_ROOT, 'preprocessor', 'target', 'release', 'obsidian-press');
const CONTRACT_FILE = 'site/scripts/syntax/contract.mjs';
const COUNT_FILE = 'preprocessor/src/gaps.rs';
const WRITE_TABLE = 'node site/scripts/syntax/table.mjs --write';
const KEEP = Boolean(process.env.SYNTAX_CONTRACT_KEEP);

const CHECK_KEYS = ['html', 'noHtml', 'text', 'noText', 'hides', 'json', 'warns', 'stops'] as const;
const PATTERN_KEYS = ['html', 'noHtml', 'text', 'noText', 'warns', 'stops', 'source'] as const;

const judged = rows.filter((row) => !row.unjudged);
/** The rows whose note makes the build stop. */
const stopping = judged.filter((row) => row.stops);

interface Published {
  /** Temporary folder holding the vault copy and everything written. */
  readonly work: string;
  /** What the preprocessor wrote (OUTPUT). */
  readonly content: string;
  readonly stderr: string;
  /** Every written file, lowercased, by path under `content`. */
  readonly written: ReadonlyMap<string, string>;
}

/**
 * Every file under `root`, as paths relative to it with `/` separators. Dot
 * entries are left out, as the preprocessor's own walk leaves them out: the
 * app writes `.obsidian/` into a folder that is opened as a vault.
 */
function filesUnder(root: string): string[] {
  return readdirSync(root, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(root, join(entry.parentPath, entry.name)).split(sep).join('/'))
    .filter((file) => !file.split('/').some((part) => part.startsWith('.')))
    .sort();
}

function requirePreprocessor(): void {
  if (!existsSync(PREPROCESSOR)) {
    throw new Error(
      `the syntax contract runs the preprocessor: build it first with ` +
        `"cargo build --release --manifest-path preprocessor/Cargo.toml" (no file at ${PREPROCESSOR})`
    );
  }
}

/**
 * Copies the vault into `work` and returns the folder to publish. The notes
 * that make the build stop are left out, but for `withNote`: one such note
 * stops the run for every row.
 */
function copyVault(work: string, withNote?: SyntaxRow): string {
  const notes = join(work, 'notes');
  const leftOut = new Set(
    stopping.filter((row) => row !== withNote).map((row) => join(VAULT, `${row.id}.md`))
  );
  cpSync(VAULT, notes, { recursive: true, filter: (source) => !leftOut.has(resolve(source)) });
  for (const note of GENERATED_NOTES) writeFileSync(join(notes, note.name), note.body);
  return notes;
}

function publish(): Published {
  requirePreprocessor();
  const work = mkdtempSync(join(tmpdir(), 'syntax-contract-'));
  const notes = copyVault(work);
  const content = join(work, 'content');

  const run = spawnSync(PREPROCESSOR, [notes, content], { encoding: 'utf8' });
  if (run.status !== 0) {
    throw new Error(
      `the preprocessor failed on the syntax vault (exit ${run.status}):\n${run.stdout}\n${run.stderr}`
    );
  }

  // latin1 keeps every byte, so the ASCII marker is found in any file, text or
  // not. Lowercased because a search index lowercases its tokens.
  const written = new Map<string, string>();
  for (const file of filesUnder(content)) {
    written.set(file, readFileSync(join(content, file), 'latin1').toLowerCase());
  }
  return { work, content, stderr: run.stderr, written };
}

/** The page as a reader sees it: tags removed, the usual entities decoded. */
function textOf(html: string): string {
  return html
    .replace(/<[^>]+>/g, '')
    .replace(/&#x3C;|&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#x26;|&amp;/g, '&');
}

/**
 * The checks of `row` that do not hold. Empty means the site shows this note
 * the way Obsidian does. Throws when the note was not published or cannot be
 * rendered: that is broken, not a known gap.
 */
async function judge(row: SyntaxRow, published: Published): Promise<string[]> {
  const file = join(published.content, 'posts', `${row.id}.md`);
  if (!existsSync(file)) {
    throw new Error(`the preprocessor wrote no posts/${row.id}.md`);
  }
  const html = await renderMarkdown(readFileSync(file, 'utf8'), {
    assetsDir: join(published.content, 'assets'),
  });
  if (KEEP) {
    mkdirSync(join(published.work, 'html'), { recursive: true });
    writeFileSync(join(published.work, 'html', `${row.id}.html`), html);
  }
  const text = textOf(html);
  const failures: string[] = [];

  for (const pattern of row.html ?? []) {
    if (!pattern.test(html)) failures.push(`the HTML lacks ${pattern}`);
  }
  for (const pattern of row.noHtml ?? []) {
    if (pattern.test(html)) failures.push(`the HTML holds ${pattern}`);
  }
  for (const pattern of row.text ?? []) {
    if (!pattern.test(text)) failures.push(`the text lacks ${pattern}`);
  }
  for (const pattern of row.noText ?? []) {
    if (pattern.test(text)) failures.push(`the text holds ${pattern}`);
  }
  if (row.hides) {
    const marker = hiddenMarker(row.id);
    for (const [name, body] of published.written) {
      if (body.includes(marker)) failures.push(`${name} holds hidden text (${marker})`);
    }
  }
  for (const check of row.json ?? []) {
    const path = join(published.content, check.file);
    if (!existsSync(path)) {
      throw new Error(`the preprocessor wrote no ${check.file}`);
    }
    const value: unknown = (JSON.parse(readFileSync(path, 'utf8')) as Record<string, unknown>)[
      check.field
    ];
    if (!Array.isArray(value)) {
      throw new Error(`${check.file}: "${check.field}" is not a list`);
    }
    for (const member of check.includes ?? []) {
      if (!value.includes(member)) failures.push(`${check.file} ${check.field} lacks "${member}"`);
    }
    for (const member of check.excludes ?? []) {
      if (value.includes(member)) failures.push(`${check.file} ${check.field} holds "${member}"`);
    }
  }
  for (const pattern of row.warns ?? []) {
    if (!pattern.test(published.stderr)) failures.push(`the build did not say ${pattern}`);
  }
  return failures;
}

/**
 * The checks of a row with `stops` that do not hold. Empty means the build
 * refuses the note the way the row says: the vault that publishes without
 * the note ends with exit 1 once the note is in it, the build says what the
 * row expects and names no other note, and nothing is written.
 */
function judgeStop(row: SyntaxRow): string[] {
  requirePreprocessor();
  const work = mkdtempSync(join(tmpdir(), 'syntax-contract-stop-'));
  try {
    const notes = copyVault(work, row);
    const content = join(work, 'content');
    const run = spawnSync(PREPROCESSOR, [notes, content], { encoding: 'utf8' });
    const failures: string[] = [];

    if (run.status !== 1) failures.push(`the build ended with exit ${run.status}, not 1`);
    for (const pattern of row.stops ?? []) {
      if (!pattern.test(run.stderr)) failures.push(`the build did not say ${pattern}`);
    }
    // A finding in another note would mean the rest of the vault no longer
    // publishes: the stop would not be this note's doing.
    const own = `${sep}${row.id}.md: `;
    const others = run.stderr
      .split('\n')
      .filter((line) => /^PUB\d+ /.test(line) && !line.includes(own));
    if (others.length > 0) failures.push(`the build stopped at other notes:\n${others.join('\n')}`);
    if (existsSync(content) && filesUnder(content).length > 0) {
      failures.push(`the stopped build wrote ${filesUnder(content).join(', ')}`);
    }
    return failures;
  } finally {
    if (!KEEP) rmSync(work, { recursive: true, force: true });
  }
}

describe('the table itself', () => {
  test('every row is well formed', () => {
    const problems: string[] = [];
    const seen = new Set<string>();
    for (const row of rows) {
      if (seen.has(row.id)) problems.push(`${row.id}: used twice`);
      seen.add(row.id);
      if (!/^[a-z]\d{2}$/.test(row.id)) problems.push(`${row.id}: not a letter and two digits`);
      if (!(row.kind in KINDS)) problems.push(`${row.id}: unknown kind "${row.kind}"`);
      if (row.status !== 'same' && row.status !== 'gap') {
        problems.push(`${row.id}: unknown status "${row.status}"`);
      }
      if (row.status === 'gap' && !row.today) problems.push(`${row.id}: a gap needs "today"`);
      if (row.status === 'same' && row.today) problems.push(`${row.id}: "today" on a same row`);
      if (row.restsOn) {
        if (row.restsOn.length === 0) problems.push(`${row.id}: "restsOn" names nothing`);
        if (new Set(row.restsOn).size !== row.restsOn.length) {
          problems.push(`${row.id}: "restsOn" names something twice`);
        }
        for (const ground of row.restsOn) {
          if (!(ground in GROUNDS)) problems.push(`${row.id}: unknown ground "${ground}"`);
        }
      }

      const checks = CHECK_KEYS.filter((key) => row[key] !== undefined);
      if (row.unjudged && checks.length > 0) {
        problems.push(`${row.id}: unjudged rows carry no checks`);
      }
      if (!row.unjudged && checks.length === 0) problems.push(`${row.id}: no checks`);
      if (row.stops) {
        // The note is not published, so there is no page to check.
        if (checks.length > 1) problems.push(`${row.id}: "stops" stands alone`);
        if (row.stops.length === 0) problems.push(`${row.id}: "stops" expects nothing`);
      }

      for (const key of PATTERN_KEYS) {
        for (const pattern of row[key] ?? []) {
          // A global or sticky pattern remembers where it stopped.
          if (pattern.global || pattern.sticky) problems.push(`${row.id}: ${pattern} is stateful`);
        }
      }
    }
    expect(problems).toEqual([]);
  });

  test('the vault holds exactly the judged rows and their support notes', () => {
    const inVault = filesUnder(VAULT).map((file) => file.normalize('NFC'));
    const notes = inVault.filter((file) => file.endsWith('.md'));
    const expected = [...judged.map((row) => `${row.id}.md`), ...SUPPORT_NOTES].sort();
    expect(notes).toEqual(expected);

    // Anything else is an attachment a note points at.
    const others = inVault.filter((file) => !file.endsWith('.md'));
    expect(others.filter((file) => !file.startsWith('attachment/'))).toEqual([]);
  });

  test('a row that hides text really has text to hide', () => {
    const sources = filesUnder(VAULT)
      .filter((file) => file.endsWith('.md'))
      .map((file) => readFileSync(join(VAULT, file), 'utf8'));
    const empty = rows
      .filter((row) => row.hides)
      .filter((row) => !sources.some((source) => source.includes(hiddenMarker(row.id))))
      .map((row) => row.id);
    expect(empty).toEqual([]);
  });

  test('a note still holds what its row is about', () => {
    const missing: string[] = [];
    for (const row of judged) {
      if (!row.source) continue;
      const note = readFileSync(join(VAULT, `${row.id}.md`), 'utf8');
      for (const pattern of row.source) {
        if (!pattern.test(note)) missing.push(`${row.id}.md lacks ${pattern}`);
      }
    }
    expect(missing).toEqual([]);
  });

  test('the document shows this table', () => {
    // Compared as a yes or no: a diff of the whole table says less than the
    // command that rewrites it.
    const shown = tableIn(readFileSync(DOCUMENT, 'utf8'));
    expect(shown === renderTable(rows), `the document is stale: run ${WRITE_TABLE}`).toBe(true);
  });
});

describe('Obsidian syntax on the published site', () => {
  let published: Published;

  beforeAll(() => {
    published = publish();
  }, 120_000);

  afterAll(() => {
    if (!published) return;
    if (KEEP) {
      console.log(`syntax contract output kept in ${published.work}`);
    } else {
      rmSync(published.work, { recursive: true, force: true });
    }
  });

  test.each(judged.map((row) => [row.id, row.name, row] as const))(
    '%s %s',
    async (_id, _name, row) => {
      const failures = row.stops ? judgeStop(row) : await judge(row, published);
      if (row.status === 'same') {
        expect(failures, `${row.id} no longer matches Obsidian`).toEqual([]);
      } else {
        expect(
          failures.length,
          `${row.id} now matches Obsidian. Record it: in ${CONTRACT_FILE} set its status to ` +
            `'same' and delete "today", then run ${WRITE_TABLE}. If the build counts the row ` +
            `(${COUNT_FILE}), take it out there too`
        ).toBeGreaterThan(0);
      }
    }
  );

  // The publish record carries the counts of the run report, so a warning that
  // is printed without being counted never reaches an alert. This vault makes
  // the build warn in most of the ways it can.
  test('the run report counts every warning the build printed', () => {
    const report: unknown = JSON.parse(
      readFileSync(join(published.content, 'run-report.json'), 'utf8')
    );
    const warnings = (report as { warnings: Record<string, number> }).warnings;
    const counted = Object.values(warnings).reduce((sum, count) => sum + count, 0);
    const printed = published.stderr.split('\n').filter((line) => line.startsWith('warning:'));

    expect(printed.length, 'this vault no longer makes the build warn').toBeGreaterThan(0);
    expect(counted, `counted ${JSON.stringify(warnings)}, printed:\n${printed.join('\n')}`).toBe(
      printed.length
    );
  });

  // The build counts how often the notes use the notation of each gap row, so
  // the gaps can be closed in the order the notes need (preprocessor/src/gaps.rs).
  // Two lists name the gaps, one there and one here; this test keeps them one.
  test('the build counts the notation of every gap row, and of no other row', () => {
    const report: unknown = JSON.parse(
      readFileSync(join(published.content, 'run-report.json'), 'utf8')
    );
    const counts = (report as { syntax_gaps: Record<string, { notes: number; places: number }> })
      .syntax_gaps;
    const gaps = rows.filter((row) => row.status === 'gap').map((row) => row.id);

    expect(
      Object.keys(UNCOUNTED_GAPS).filter((id) => !gaps.includes(id)),
      `UNCOUNTED_GAPS in ${CONTRACT_FILE} names rows that are no gap (any more)`
    ).toEqual([]);
    expect(
      Object.keys(counts).filter((id) => !gaps.includes(id)),
      `the build counts rows that are no gap (any more): take them out of ${COUNT_FILE}`
    ).toEqual([]);
    expect(
      gaps.filter((id) => !(id in counts) && !(id in UNCOUNTED_GAPS)),
      `gap rows the build does not count: count them in ${COUNT_FILE}, or name them in ` +
        `UNCOUNTED_GAPS in ${CONTRACT_FILE} with the reason`
    ).toEqual([]);
    expect(
      Object.keys(UNCOUNTED_GAPS).filter((id) => id in counts),
      'rows that are both counted and named as not counted'
    ).toEqual([]);

    // A counted row has its own note in this vault (unless the row is not
    // judged), so the count must find the notation at least there.
    const unseen = judged
      .filter((row) => row.status === 'gap' && row.id in counts)
      .filter((row) => counts[row.id].notes < 1 || counts[row.id].places < 1)
      .map((row) => row.id);
    expect(unseen, `the count does not see these rows in their own notes (${COUNT_FILE})`).toEqual(
      []
    );
  });
});
