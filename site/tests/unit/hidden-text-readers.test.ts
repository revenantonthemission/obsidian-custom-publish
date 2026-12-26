// Two readers decide what is code in a note. The preprocessor's parser decides
// it when it removes hidden text (`%%…%%` and HTML comments): a marker inside
// code is text and stays. The site's renderer decides it again when it draws
// what is left. Where the two disagree, a comment that was kept as "code"
// would be drawn as plain text.
//
// This test writes notes out of random pieces of syntax, publishes them with
// the real preprocessor, renders them with the site's own renderMarkdown and
// holds the result to one rule: a comment marker that was published is drawn
// inside code, and no HTML comment reaches the page.
//
// The notes are the same on every run (the seed is fixed), so a failure names
// a note that fails again. To look further:
//   HIDDEN_TEXT_SEED=7 HIDDEN_TEXT_NOTES=20000 npx vitest run \
//     --config vitest.config.ts tests/unit/hidden-text-readers.test.ts
//
// The preprocessor binary must exist; `just verify-fast` and the nightly
// pipeline build it before this suite runs.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import type { Nodes } from 'hast';
import rehypeParse from 'rehype-parse';
import { unified } from 'unified';
import { expect, test } from 'vitest';

import { renderMarkdown } from '../../src/lib/render.js';

const SITE_ROOT = resolve(import.meta.dirname, '..', '..');
const REPO_ROOT = resolve(SITE_ROOT, '..');
const PREPROCESSOR = join(REPO_ROOT, 'preprocessor', 'target', 'release', 'obsidian-press');

const SEED = Number(process.env.HIDDEN_TEXT_SEED ?? 20261226);
const NOTES = Number(process.env.HIDDEN_TEXT_NOTES ?? 1500);
const LONGEST_NOTE = 40;

/**
 * The pieces a note is made of, each with its weight. Markers and the syntax
 * that decides what is code are frequent; plain text keeps them apart.
 *
 * Left out on purpose, each a known difference that is written down where it
 * can be fixed (docs/authoring/obsidian-syntax.md):
 * - a backslash: `\%%` is a marker shown as text, so it would be found
 *   outside code by design (row l15 of the syntax contract);
 * - a line that starts with `: `: the site reads definition lists, Obsidian
 *   does not, and such a line ends a list item on the site only (row t01);
 * - a line right after an image embed: the preprocessor writes the image as
 *   HTML, and the site reads the next line as part of that HTML (row e30).
 *   `![[y.pdf]]` names no image for that reason. A callout is no longer
 *   written as HTML: it stays a quote, and a line may follow it directly
 *   (row g16);
 * - a link alias that begins or ends with a backtick: a link that is not
 *   made leaves its alias as plain text, and its backtick joins the run next
 *   to it. The alias here keeps its code strictly inside.
 *
 * The links and the embed name files, not notes. A link to a note that is
 * not there stops the build (PUB010), so these notes could not be published
 * with one. A link to a file that is not a note is left as its words where
 * it stands, as a link to a missing note was when these pieces named notes:
 * the transform does the same thing to both.
 */
const PIECES: readonly (readonly [number, string])[] = [
  [6, '%%'],
  [2, '%%\n'],
  [2, '\n%%\n'],
  [1, '<!--'],
  [1, '-->'],
  [3, '`'],
  [1, '``'],
  [1, '```'],
  [1, '```\n'],
  [1, '\n```\n'],
  [1, '~~~'],
  [1, '\n~~~\n'],
  [6, '\n'],
  [2, '\n\n'],
  [2, '> '],
  [1, '> ```\n'],
  [2, '- '],
  [1, '1. '],
  [1, '  '],
  [1, '    '],
  [1, '\t'],
  [1, '|'],
  [1, '\n| - | - |\n'],
  [1, '# '],
  [1, '$'],
  [1, '$$'],
  [1, '$$\n'],
  [1, '\n$$\n'],
  [4, 'a'],
  [2, 'b c'],
  [3, ' '],
  [1, '글'],
  [1, '[[x.pdf]]'],
  [1, '[[x.pdf|y `z` w]]'],
  [1, '![[y.pdf]]'],
  [1, '> [!note] t\n'],
  [1, '=='],
  [1, '*'],
  [1, '~~'],
  [1, '<div>'],
  [1, '</div>'],
  [1, '<b>'],
  [1, '<b title="`">'],
  [1, '<b title="$">'],
  [1, '[^1]'],
  [1, '\n[^1]: '],
  [1, ' ^id\n'],
  [1, '---\n'],
];
const TOTAL_WEIGHT = PIECES.reduce((sum, [weight]) => sum + weight, 0);

/** A small seeded generator (mulberry32): the same notes on every machine. */
function seeded(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = state;
    mixed = Math.imul(mixed ^ (mixed >>> 15), mixed | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

function noteBody(random: () => number): string {
  const length = 1 + Math.floor(random() * LONGEST_NOTE);
  let body = '';
  for (let index = 0; index < length; index += 1) {
    let pick = random() * TOTAL_WEIGHT;
    for (const [weight, piece] of PIECES) {
      pick -= weight;
      if (pick < 0) {
        body += piece;
        break;
      }
    }
  }
  return body;
}

const htmlParser = unified().use(rehypeParse, { fragment: true });

/** What a page shows outside code, and how many HTML comments it carries. */
function outsideCode(html: string): { text: string; comments: number } {
  let text = '';
  let comments = 0;
  const walk = (node: Nodes, inCode: boolean): void => {
    if (node.type === 'comment') {
      comments += 1;
    } else if (node.type === 'text') {
      if (!inCode) text += node.value;
    } else if (node.type === 'element') {
      const code = inCode || node.tagName === 'code' || node.tagName === 'pre';
      for (const child of node.children) walk(child, code);
    } else if (node.type === 'root') {
      for (const child of node.children) walk(child, inCode);
    }
  };
  walk(htmlParser.parse(html), false);
  return { text, comments };
}

test(
  `a published comment marker is drawn as code (${NOTES} random notes, seed ${SEED})`,
  { timeout: 600_000 },
  async () => {
    if (!existsSync(PREPROCESSOR)) {
      throw new Error(
        `this test runs the preprocessor: build it first with ` +
          `"cargo build --release --manifest-path preprocessor/Cargo.toml" (no file at ${PREPROCESSOR})`
      );
    }
    const work = mkdtempSync(join(tmpdir(), 'hidden-text-readers-'));
    try {
      const notes = join(work, 'notes');
      const content = join(work, 'content');
      mkdirSync(notes);
      const random = seeded(SEED);
      const bodies: string[] = [];
      const name = (index: number): string => `n${String(index).padStart(6, '0')}`;
      for (let index = 0; index < NOTES; index += 1) {
        const body = noteBody(random);
        bodies.push(body);
        writeFileSync(join(notes, `${name(index)}.md`), `---\npublished: 2024-01-01\n---\n${body}`);
      }

      const run = spawnSync(PREPROCESSOR, [notes, content], {
        encoding: 'utf8',
        maxBuffer: 1 << 28,
      });
      if (run.status !== 0) {
        throw new Error(
          `the preprocessor failed (exit ${run.status}):\n${run.stderr.slice(-2000)}`
        );
      }

      const failures: string[] = [];
      for (let index = 0; index < NOTES; index += 1) {
        const published = readFileSync(join(content, 'posts', `${name(index)}.md`), 'utf8');
        const html = await renderMarkdown(published, { assetsDir: join(content, 'assets') });
        const page = outsideCode(html);
        const found: string[] = [];
        if (page.text.includes('%%')) found.push('"%%" outside code');
        if (page.text.includes('<!--')) found.push('"<!--" outside code');
        if (page.comments > 0) found.push('an HTML comment in the page');
        if (found.length > 0) {
          failures.push(
            `note ${index}: ${found.join(', ')}\n` +
              `  note:      ${JSON.stringify(bodies[index])}\n` +
              `  published: ${JSON.stringify(published)}`
          );
        }
      }
      if (process.env.HIDDEN_TEXT_REPORT) {
        writeFileSync(process.env.HIDDEN_TEXT_REPORT, failures.join('\n') + '\n');
      }
      expect(
        failures.slice(0, 5),
        `${failures.length} of ${NOTES} notes (seed ${SEED}) show a comment marker outside code`
      ).toEqual([]);
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
  }
);
