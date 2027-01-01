// The run report crosses two programs: the preprocessor writes it
// (preprocessor/src/output.rs, warnings.rs) and the post-deploy check reads
// it into the publish record (scripts/post-deploy-check.mjs). This suite runs
// the real preprocessor on a small vault and reads what it wrote with the
// real reader, so the two cannot drift apart unseen.
//
// The preprocessor binary must exist; `just verify-fast` and the nightly
// pipeline build it before this suite runs.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { afterAll, beforeAll, describe, expect, test } from 'vitest';

import { readRunReport, toBuildRecords } from '../../scripts/post-deploy-check.mjs';

const REPO_ROOT = resolve(import.meta.dirname, '..', '..', '..');
const PREPROCESSOR = join(REPO_ROOT, 'preprocessor', 'target', 'release', 'obsidian-press');

const NOTE = '---\npublished: 2026-01-02\n---\n';

interface Run {
  readonly work: string;
  readonly content: string;
  readonly stderr: string;
}

function publish(notes: Record<string, string>): Run {
  if (!existsSync(PREPROCESSOR)) {
    throw new Error(
      `this suite runs the preprocessor: build it first with ` +
        `"cargo build --release --manifest-path preprocessor/Cargo.toml" (no file at ${PREPROCESSOR})`
    );
  }
  const work = mkdtempSync(join(tmpdir(), 'run-report-'));
  const vault = join(work, 'notes');
  const content = join(work, 'content');
  mkdirSync(vault);
  for (const [name, body] of Object.entries(notes)) {
    mkdirSync(dirname(join(vault, name)), { recursive: true });
    writeFileSync(join(vault, name), body);
  }

  const run = spawnSync(PREPROCESSOR, [vault, content], { encoding: 'utf8' });
  if (run.status !== 0) {
    throw new Error(`the preprocessor failed (exit ${run.status}):\n${run.stdout}\n${run.stderr}`);
  }
  return { work, content, stderr: run.stderr };
}

describe('the run report, written by the preprocessor and read by the post-deploy check', () => {
  let clean: Run;
  let warned: Run;

  beforeAll(() => {
    clean = publish({ 'Post.md': `${NOTE}글.\n` });
    warned = publish({
      // hidden-rest: a comment that starts its line and never closes.
      'Hidden.md': `${NOTE}보이는 글.\n\n%%\n숨긴 글.\n`,
      // plugin-syntax, twice: a query block and a template command.
      'Daily.md': `${NOTE}\`\`\`dataview\nLIST\n\`\`\`\n\n오늘은 <% tp.date.now() %> 이에요.\n`,
      // attachment: an image that is nowhere.
      'Picture.md': `${NOTE}![[missing.png]]\n`,
      // draft-link: a link to a note that waits in `Drafts`.
      'Later.md': `${NOTE}곧: [[Waiting]]\n`,
      'Drafts/Waiting.md': '쓰는 중.\n',
    });
  });

  afterAll(() => {
    for (const run of [clean, warned]) {
      if (run) rmSync(run.work, { recursive: true, force: true });
    }
  });

  test('a run without warnings is read as every kind with zero', () => {
    const report = readRunReport(join(clean.content, 'run-report.json'));
    expect(report).toEqual({
      ok: true,
      warnings: [
        ['attachment', 0],
        ['diagram', 0],
        ['draft-link', 0],
        ['embed', 0],
        ['heading', 0],
        ['hidden-rest', 0],
        ['plugin-syntax', 0],
        ['source', 0],
      ],
    });
    expect(toBuildRecords(report, '2026-12-27T15:31:40.000Z').map((r) => r.status)).toEqual(
      Array.from({ length: 8 }, () => 'pass')
    );
  });

  test('the counts that are read are the warnings that were printed', () => {
    const report = readRunReport(join(warned.content, 'run-report.json'));
    expect(report.ok).toBe(true);
    if (!report.ok) return;

    expect(Object.fromEntries(report.warnings)).toEqual({
      attachment: 1,
      diagram: 0,
      'draft-link': 1,
      embed: 0,
      heading: 0,
      'hidden-rest': 1,
      'plugin-syntax': 2,
      source: 0,
    });
    const printed = warned.stderr.split('\n').filter((line) => line.startsWith('warning:'));
    const counted = report.warnings.reduce((sum, [, count]) => sum + count, 0);
    expect(counted).toBe(printed.length);
  });

  test('the records name kinds and counts, never a note', () => {
    const report = readRunReport(join(warned.content, 'run-report.json'));
    const records = toBuildRecords(report, '2026-12-27T15:31:40.000Z');
    expect(records.filter((r) => r.status === 'warn').map((r) => [r.check, r.count])).toEqual([
      ['attachment', 1],
      ['draft-link', 1],
      ['hidden-rest', 1],
      ['plugin-syntax', 2],
    ]);
    const written = JSON.stringify(records);
    for (const word of [
      'Hidden',
      'Daily',
      'Picture',
      'missing.png',
      'Later',
      'Waiting',
      warned.work,
    ]) {
      expect(written).not.toContain(word);
    }
  });

  test('the site reads nothing of the report: it is no part of the manifest', () => {
    const manifest: unknown = JSON.parse(
      readFileSync(join(warned.content, 'manifest.json'), 'utf8')
    );
    expect(Array.isArray(manifest)).toBe(true);
    expect(JSON.stringify(manifest)).not.toContain('run-report');
  });
});
