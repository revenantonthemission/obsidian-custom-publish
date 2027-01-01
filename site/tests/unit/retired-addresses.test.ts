// Retired addresses (site/config/retired-addresses.json): old posts and hubs
// that lost their page and hand their visitors to a tag page. Three promises:
// - a badly written list fails here, on the pull request and in the nightly
//   Verify stage, before a publish date is stamped into the vault;
// - a real page always wins over a rule, and a tag without a page drops its
//   rule: neither ever fails the build;
// - what was dropped is counted in one log line.
// Every address below is invented: a real one is the owner's to publish. The
// committed list is only checked for shape.
import { afterEach, beforeEach, describe, expect, test } from 'vitest';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

import legacyRedirectsIntegration, {
  writeRedirectTable,
} from '../../scripts/build/legacy-redirects-integration.mjs';
import {
  parseRetiredAddresses,
  readRetiredAddresses,
  type RetiredAddress,
} from '../../scripts/build/retired-addresses.mjs';
import { matchRedirect } from '../../scripts/redirect-table.mjs';

let outDir = '';

function page(address: string): void {
  const dir = join(outDir, address);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'index.html'), '<!doctype html><title>t</title>');
}

function list(...addresses: { from: string; tag: string }[]): readonly RetiredAddress[] {
  return parseRetiredAddresses({ version: 1, addresses });
}

async function build(retired: readonly RetiredAddress[]) {
  const lines: string[] = [];
  const table = await writeRedirectTable(outDir, { retired, log: (line) => lines.push(line) });
  return { rules: table.rules, lines };
}

async function runHook(listFile: string): Promise<string[]> {
  const lines: string[] = [];
  const hook = legacyRedirectsIntegration({ listFile }).hooks['astro:build:done'];
  await hook!({
    dir: pathToFileURL(`${outDir}/`),
    logger: { info: (line: string) => lines.push(line) },
  } as unknown as Parameters<NonNullable<typeof hook>>[0]);
  return lines;
}

beforeEach(() => {
  outDir = mkdtempSync(join(tmpdir(), 'retired-addresses-'));
  for (const address of [
    'writing/tags',
    'writing/graph',
    'writing/tags/os',
    'writing/tags/운영체제',
  ]) {
    page(address);
  }
});

afterEach(() => {
  rmSync(outDir, { recursive: true, force: true });
});

describe('the list (parseRetiredAddresses)', () => {
  test('the committed list is well formed', async () => {
    await expect(readRetiredAddresses()).resolves.toBeInstanceOf(Array);
  });

  test('a row becomes a rule to its tag page, through the tag key rule', () => {
    expect(list({ from: '/hubs/old-hub', tag: 'Two Words' })).toEqual([
      { from: '/hubs/old-hub', to: '/writing/tags/two-words', tag: 'Two Words' },
    ]);
  });

  test.each([
    ['not an object', null],
    ['another version', { version: 2, addresses: [] }],
    ['no list', { version: 1 }],
    ['a row that is not an object', { version: 1, addresses: [null] }],
    ['no tag', { version: 1, addresses: [{ from: '/posts/a' }] }],
    [
      'a tag in decomposed Korean',
      { version: 1, addresses: [{ from: '/posts/a', tag: '운영'.normalize('NFD') }] },
    ],
    ['an empty tag', { version: 1, addresses: [{ from: '/posts/a', tag: '' }] }],
    ['a dot tag', { version: 1, addresses: [{ from: '/posts/a', tag: '..' }] }],
    [
      'a tag that cannot be an address',
      { version: 1, addresses: [{ from: '/posts/a', tag: 'c#' }] },
    ],
  ])('refuses %s', (_name, value) => {
    expect(() => parseRetiredAddresses(value)).toThrow(/^RETIRED_ADDRESS_INVALID /);
  });

  test.each([
    ['another site', 'https://example.com/posts/a'],
    ['a live listing page', '/writing/tags/os'],
    ['an address the tag rules own', '/tags/os'],
    ['the homepage', '/'],
    ['a trailing slash', '/posts/a/'],
    ['a dot segment', '/posts/../resume'],
    ['a percent escape', '/posts/%EA%B0%80'],
    ['a query', '/posts/a?b'],
    ['decomposed Korean', '/posts/가'.normalize('NFD')],
    ['a pasted title', '/posts/React Hooks'],
    ['in capitals', '/hubs/Old-Hub'],
    ['with a dot', '/posts/a.b'],
    ['with an underscore', '/posts/a_b'],
    ['a file', '/posts/a/index.html'],
    ['only a prefix', '/posts/'],
    ['missing', undefined],
  ])('refuses an old address that is %s', (_name, from) => {
    expect(() => list({ from: from as string, tag: 'os' })).toThrow(/^RETIRED_ADDRESS_INVALID /);
  });

  test('takes the slug forms the preprocessor writes', () => {
    for (const from of ['/hubs/alpha--beta', '/posts/가나다', '/posts/x-라마-2']) {
      expect(list({ from, tag: 'os' })[0]?.from).toBe(from);
    }
  });

  test('refuses an address listed twice', () => {
    expect(() => list({ from: '/posts/a', tag: 'os' }, { from: '/posts/a', tag: 'db' })).toThrow(
      'RETIRED_ADDRESS_INVALID addresses[1].from is listed twice: /posts/a'
    );
  });
});

describe('the rules in a build (writeRedirectTable)', () => {
  test('an old address goes to its tag page, with or without a trailing slash', async () => {
    const { rules, lines } = await build(
      list({ from: '/hubs/옛-허브', tag: '운영체제' }, { from: '/posts/옛-허브', tag: '운영체제' })
    );
    for (const old of ['/hubs/옛-허브', '/posts/옛-허브', '/posts/옛-허브/']) {
      expect(matchRedirect(rules, old), old).toBe('/writing/tags/운영체제');
    }
    expect(lines).toEqual([
      'retired addresses: 2 redirected, 0 dropped (a page exists), 0 dropped (no page for the tag)',
    ]);
  });

  // Slugs were not composed before 2026-12-24, so old links carry both forms.
  test('an old address answers in composed and in decomposed Korean, as one row', async () => {
    const { rules, lines } = await build(list({ from: '/posts/옛-글', tag: '운영체제' }));
    for (const form of ['NFC', 'NFD']) {
      expect(matchRedirect(rules, '/posts/옛-글'.normalize(form)), form).toBe(
        '/writing/tags/운영체제'
      );
    }
    expect(lines[0]).toContain('retired addresses: 1 redirected,');
  });

  test('a page at the old address wins: the rule is dropped', async () => {
    page('posts/back-again');
    const { rules, lines } = await build(
      list({ from: '/posts/back-again', tag: 'os' }, { from: '/hubs/back-again', tag: 'os' })
    );
    expect(matchRedirect(rules, '/posts/back-again')).toBeNull();
    expect(matchRedirect(rules, '/hubs/back-again')).toBe('/writing/tags/os');
    expect(lines[0]).toContain('1 redirected, 1 dropped (a page exists)');
  });

  test('a tag without a page drops its rule, names the tag and keeps the build', async () => {
    const { rules, lines } = await build(
      list(
        { from: '/hubs/a', tag: 'gone' },
        { from: '/posts/a', tag: 'gone' },
        { from: '/posts/b', tag: 'os' }
      )
    );
    expect(matchRedirect(rules, '/hubs/a')).toBeNull();
    expect(matchRedirect(rules, '/posts/a')).toBeNull();
    expect(matchRedirect(rules, '/posts/b')).toBe('/writing/tags/os');
    expect(lines[0]).toContain('2 dropped (no page for the tag: gone)');
  });

  test('the tag rules and the two fixed rules stay as they were', async () => {
    const before = (await build([])).rules;
    const after = (await build(list({ from: '/posts/b', tag: 'os' }))).rules;
    expect(after.filter((rule) => rule.from !== '/posts/b')).toEqual(before);
    expect(after).toHaveLength(before.length + 1);
  });
});

// The one path a real build takes: the hook reads the list file itself.
describe('the build hook', () => {
  test('stops the build on a badly written list, before it writes a table', async () => {
    const listFile = join(outDir, 'list.json');
    writeFileSync(listFile, JSON.stringify({ version: 1, addresses: [{ from: '/', tag: 'os' }] }));
    await expect(runHook(listFile)).rejects.toThrow(/^RETIRED_ADDRESS_INVALID /);
    expect(existsSync(join(outDir, '_redirects.json'))).toBe(false);
  });

  test('applies the list file and logs what it kept and dropped', async () => {
    const listFile = join(outDir, 'list.json');
    writeFileSync(
      listFile,
      JSON.stringify({
        version: 1,
        addresses: [
          { from: '/posts/old-post', tag: 'os' },
          { from: '/posts/other-post', tag: 'gone' },
        ],
      })
    );
    const lines = await runHook(listFile);
    const { rules } = JSON.parse(readFileSync(join(outDir, '_redirects.json'), 'utf8'));
    expect(matchRedirect(rules, '/posts/old-post')).toBe('/writing/tags/os');
    expect(matchRedirect(rules, '/posts/other-post')).toBeNull();
    expect(lines[0]).toBe(
      'retired addresses: 1 redirected, 0 dropped (a page exists), 1 dropped (no page for the tag: gone)'
    );
  });
});
