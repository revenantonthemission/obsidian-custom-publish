// Two programs decide where the lines of an embedded note stand. The
// preprocessor reads a note with its parser, finds the quote, the list item
// or the footnote around an embed, and starts every line it brings the way a
// line of that block starts (`preprocessor/src/layout.rs`). The site's
// renderer then reads the published text with a parser of its own. Where the
// second reads a line otherwise than the first meant it, text leaves its
// block: a nested list falls out of its item, code is read as text.
//
// The preprocessor's tests hold its own parser to every block of an embedded
// note in every place (`preprocessor/tests/embed_placement_test.rs`). This
// test holds the site's renderer to the same cases, read from the same file
// (fixtures/embed-placement.json). It publishes them with the real
// preprocessor, renders each one with the site's own renderMarkdown and looks
// at the blocks around every word of the page:
//
// - a word of the embedded note stands once, inside the blocks around the
//   embed, and inside the same blocks of its own as on the page of its own
//   note: a nested item is still nested, code is still code;
// - a word of the note around the embed stands in the blocks it stands in
//   when a plain word is written in place of the embed.
//
// Every place gets every note of one block. For the notes of two blocks as
// well (some twenty seconds):
//   EMBED_READERS_PAIRS=1 npx vitest run --config vitest.config.ts \
//     tests/unit/embed-readers.test.ts
//
// The preprocessor binary must exist; `just verify-fast` and the nightly
// pipeline build it before this suite runs.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import type { Element, Nodes } from 'hast';
import rehypeParse from 'rehype-parse';
import { unified } from 'unified';
import { expect, test } from 'vitest';

import { renderMarkdown } from '../../src/lib/render.js';

const SITE_ROOT = resolve(import.meta.dirname, '..', '..');
const REPO_ROOT = resolve(SITE_ROOT, '..');
const PREPROCESSOR = join(REPO_ROOT, 'preprocessor', 'target', 'release', 'obsidian-press');
const CASES = join(REPO_ROOT, 'fixtures', 'embed-placement.json');

const PAIRS = Boolean(process.env.EMBED_READERS_PAIRS);

/** The word that stands where the embed stands when a place is read alone. */
const EMBED_WORD = 'ZQEMBEDW';
/** A generated word: `i3w` in an embedded note, `o7w` in the note around it. */
const WORD = /[io][0-9]+w|ZQEMBEDW/g;
const FRONT_MATTER = '---\npublished: 2024-01-01\n---\n';

/**
 * Where the two parsers are known to read the published text differently.
 * Each entry names the places and the block an embedded note starts with,
 * as the file of cases writes them. A case that fails without an entry here
 * fails the test, and so does an entry with a place whose cases no longer
 * fail: the list cannot grow or go stale unseen.
 */
const KNOWN: readonly { places: readonly string[]; startsWith: string; why: string }[] = [
  {
    places: ['- W\n\t- @\n\t- W\n- W', '1. W\n   1. @\n   2. W'],
    startsWith: '10. W\n\t- W',
    why:
      'A numbered list that does not start at 1, right behind the marker of a list item that ' +
      'follows the text of its parent without a blank line (`- a` / `  - 10. b`). The ' +
      "preprocessor's parser reads a numbered list inside the inner item; the site's renderer " +
      'reads the number as text, because the line interrupts a paragraph and only a list that ' +
      'starts at 1 may do that. The same lines written by hand are read the same two ways.',
  },
];

interface Cases {
  /** `W` stands for a word; every word of a note is a different one. */
  readonly blocks: readonly string[];
  /** `@` stands for the embed, `W` for a word of the note around it. */
  readonly places: readonly string[];
}

/** One embedded note. */
interface Inner {
  readonly name: string;
  readonly blocks: readonly string[];
  readonly words: readonly string[];
}

/** One note that embeds `inner` at `place`. */
interface Case {
  readonly name: string;
  readonly place: number;
  readonly inner: Inner;
  /** Its own words, in the order of the words of the place read alone. */
  readonly words: readonly string[];
}

/** `pattern` with each `W` replaced by a new word that starts with `kind`. */
function withWords(pattern: string, kind: 'i' | 'o', counter: { next: number }): string {
  return pattern.replace(/W/g, () => {
    const word = `${kind}${counter.next}w`;
    counter.next += 1;
    return word;
  });
}

/** The words of `text`, in order. */
function wordsIn(text: string): string[] {
  return [...text.matchAll(WORD)].map((match) => match[0]);
}

/** A place with words in it, between a paragraph before and one after. */
function placed(place: string, counter: { next: number }): string {
  const before = withWords('W', 'o', counter);
  const middle = withWords(place, 'o', counter);
  const after = withWords('W', 'o', counter);
  return `${before}\n\n${middle}\n\n${after}\n`;
}

const htmlParser = unified().use(rehypeParse, { fragment: true });

function classes(node: Element): string[] {
  const value = node.properties.className;
  return Array.isArray(value) ? value.map(String) : [];
}

/** The block that `node` is, as the checks name blocks, or nothing. */
function blockOf(node: Element): string | undefined {
  const names = classes(node);
  switch (node.tagName) {
    case 'blockquote':
      return 'quote';
    case 'details':
      return names.includes('callout') ? 'quote' : undefined;
    case 'li':
      // The site moves every footnote into a list at the end of the page.
      return String(node.properties.id ?? '').startsWith('user-content-fn-') ? 'footnote' : 'item';
    case 'td':
    case 'th':
      return 'cell';
    case 'h1':
    case 'h2':
    case 'h3':
    case 'h4':
    case 'h5':
    case 'h6':
      return 'heading';
    case 'pre':
      return 'code';
    case 'code':
      return 'code span';
    case 'div':
      if (names.includes('callout')) return 'quote';
      // The title row of a callout and the frame of a table are the site's
      // own. Any other `div` is one a note wrote as HTML.
      return names.includes('callout-title') || names.includes('table-wrapper')
        ? undefined
        : 'html';
    default:
      return undefined;
  }
}

/**
 * Every generated word of a page with the blocks around it, the outermost
 * first, joined by ` > `. A word that stands twice has two entries.
 */
function read(html: string): Map<string, string[]> {
  const found = new Map<string, string[]>();
  const walk = (node: Nodes, open: readonly string[]): void => {
    if (node.type === 'text') {
      for (const word of wordsIn(node.value)) {
        found.set(word, [...(found.get(word) ?? []), open.join(' > ')]);
      }
      return;
    }
    if (node.type !== 'element' && node.type !== 'root') return;
    let inside = open;
    if (node.type === 'element') {
      const block = blockOf(node);
      // The `code` inside a code block is the block, not a span of its own.
      const blockItself = block === 'code span' && open[open.length - 1] === 'code';
      if (block && !blockItself) inside = [...open, block];
    }
    for (const child of node.children) walk(child, inside);
  };
  walk(htmlParser.parse(html), []);
  return found;
}

/** `around` and `own`, two rows of blocks, as one. */
function joined(around: string, own: string): string {
  return [around, own].filter((blocks) => blocks !== '').join(' > ');
}

test(
  `the site reads every block of an embedded note in the place the preprocessor put it (notes of one block${PAIRS ? ' and of two' : ''})`,
  { timeout: 600_000 },
  async () => {
    if (!existsSync(PREPROCESSOR)) {
      throw new Error(
        `this test runs the preprocessor: build it first with ` +
          `"cargo build --release --manifest-path preprocessor/Cargo.toml" (no file at ${PREPROCESSOR})`
      );
    }
    const { blocks, places } = JSON.parse(readFileSync(CASES, 'utf8')) as Cases;
    for (const known of KNOWN) {
      for (const place of known.places) {
        expect(places, 'a known difference names a place of the file').toContain(place);
      }
      expect(blocks, 'a known difference names a block of the file').toContain(known.startsWith);
    }

    const work = mkdtempSync(join(tmpdir(), 'embed-readers-'));
    try {
      const notes = join(work, 'notes');
      const content = join(work, 'content');
      mkdirSync(notes);
      const write = (name: string, body: string): void =>
        writeFileSync(join(notes, `${name}.md`), FRONT_MATTER + body);

      // The embedded notes: one for each block, and one for each two.
      const inners: Inner[] = [];
      const addInner = (indexes: readonly number[]): void => {
        const counter = { next: 0 };
        const body = indexes
          .map((index) => withWords(blocks[index] as string, 'i', counter))
          .join('\n\n');
        const inner: Inner = {
          name: `I${indexes.join('x')}`,
          blocks: indexes.map((index) => blocks[index] as string),
          words: wordsIn(body),
        };
        write(inner.name, `${body}\n`);
        inners.push(inner);
      };
      blocks.forEach((_, index) => addInner([index]));
      if (PAIRS) {
        blocks.forEach((_, first) => blocks.forEach((__, second) => addInner([first, second])));
      }

      // Each place read alone, with a word where the embed is.
      const alone = places.map((place, index) => {
        const text = placed(place, { next: 0 });
        write(`R${index}`, text.replace('@', EMBED_WORD));
        return { name: `R${index}`, words: wordsIn(text) };
      });

      // Every embedded note at every place.
      const cases: Case[] = [];
      places.forEach((place, index) => {
        for (const inner of inners) {
          const text = placed(place, { next: inner.words.length });
          const name = `O${index}x${inner.name.slice(1)}`;
          write(name, text.replace('@', `![[${inner.name}]]`));
          cases.push({ name, place: index, inner, words: wordsIn(text) });
        }
      });

      const run = spawnSync(PREPROCESSOR, [notes, content], {
        encoding: 'utf8',
        maxBuffer: 1 << 28,
      });
      if (run.status !== 0) {
        throw new Error(
          `the preprocessor failed (exit ${run.status}):\n${run.stderr.slice(-2000)}`
        );
      }

      const published = (name: string): string =>
        readFileSync(join(content, 'posts', `${name.toLowerCase()}.md`), 'utf8');
      const page = async (name: string): Promise<Map<string, string[]>> =>
        read(await renderMarkdown(published(name), { assetsDir: join(content, 'assets') }));

      const placesAlone: Map<string, string[]>[] = [];
      for (const place of alone) placesAlone.push(await page(place.name));
      const innersAlone = new Map<string, Map<string, string[]>>();
      for (const inner of inners) innersAlone.set(inner.name, await page(inner.name));

      const unexpected: string[] = [];
      /** The known differences that showed, each as its place and its block. */
      const seen = new Set<string>();
      const key = (place: string, startsWith: string): string =>
        JSON.stringify([place, startsWith]);
      for (const one of cases) {
        const reference = placesAlone[one.place] as Map<string, string[]>;
        const own = innersAlone.get(one.inner.name) as Map<string, string[]>;
        const shown = await page(one.name);
        const aroundEmbed = reference.get(EMBED_WORD);
        if (aroundEmbed?.length !== 1) {
          throw new Error(
            `place ${JSON.stringify(places[one.place])} read alone has no embed word`
          );
        }

        const wrong: string[] = [];
        const hold = (word: string, expected: string | undefined): void => {
          const stands = shown.get(word) ?? [];
          if (expected === undefined) wrong.push(`${word}: not one place in the note read alone`);
          else if (stands.length !== 1) wrong.push(`${word}: stands ${stands.length} times`);
          else if (stands[0] !== expected)
            wrong.push(`${word}: in [${stands[0]}], not in [${expected}]`);
        };
        for (const word of one.inner.words) {
          const blocksOfItsOwn = own.get(word);
          hold(
            word,
            blocksOfItsOwn?.length === 1
              ? joined(aroundEmbed[0] as string, blocksOfItsOwn[0] as string)
              : undefined
          );
        }
        one.words.forEach((word, at) => {
          const there = reference.get(
            (alone[one.place] as { words: string[] }).words[at] as string
          );
          hold(word, there?.length === 1 ? there[0] : undefined);
        });
        if (wrong.length === 0) continue;

        const place = places[one.place] as string;
        const startsWith = one.inner.blocks[0] as string;
        if (
          KNOWN.some((entry) => entry.places.includes(place) && entry.startsWith === startsWith)
        ) {
          seen.add(key(place, startsWith));
          continue;
        }
        unexpected.push(
          `${wrong.join('; ')}\n` +
            `  place:     ${JSON.stringify(places[one.place])}\n` +
            `  embeds:    ${JSON.stringify(one.inner.blocks.join('\n\n'))}\n` +
            `  published: ${JSON.stringify(published(one.name).replace(/^---\n[\s\S]*?\n---\n/, ''))}`
        );
      }

      expect(
        unexpected.slice(0, 5),
        `${unexpected.length} of ${cases.length} notes are not read the way they were written`
      ).toEqual([]);
      expect(
        KNOWN.flatMap((entry) =>
          entry.places
            .filter((place) => !seen.has(key(place, entry.startsWith)))
            .map((place) => `${JSON.stringify(place)} with ${JSON.stringify(entry.startsWith)}`)
        ),
        'a known difference is gone: take it out of KNOWN'
      ).toEqual([]);
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
  }
);
