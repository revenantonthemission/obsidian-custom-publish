// Every built page names its own address as canonical, without a trailing
// slash. A page that passes no `canonicalUrl` to BaseLayout falls back to the
// site root, which tells a search engine that the page is a copy of the
// homepage. Addresses are compared as a browser reads them, so a post that
// writes a Korean slug raw and a tag page that writes it encoded are both its
// own address, and one encoded twice is not.
// Reads the run's shared default build (support/astro-build.ts) and only reads
// it. Needs the fixture content first (`just preprocess`), as the unit suite does.
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { beforeAll, describe, expect, test } from 'vitest';

import { sharedDefaultBuild } from './support/astro-build.js';
import { SITE_URL } from '../../src/lib/site.js';
import { encodePath } from '../../src/lib/tag-urls.mjs';

/**
 * Pages that still name the site root:
 * - 404 is not an address of its own;
 * - a hub's text is also at /posts/<slug>, which names itself, and the /hubs
 *   pages leave with the hub code.
 */
const NOT_SELF_CANONICAL = /^\/(404|hubs\/.+)$/;

/** Route (decoded, no trailing slash) to the page's canonical and og:url. */
const pages = new Map<string, { canonical: string[]; ogUrl: string[] }>();

function attributes(html: string, pattern: RegExp): string[] {
  return [...html.matchAll(pattern)].map((match) => match[1] ?? '');
}

beforeAll(async () => {
  const outDir = await sharedDefaultBuild();
  for (const entry of readdirSync(outDir, { withFileTypes: true, recursive: true })) {
    if (!entry.isFile() || !entry.name.endsWith('.html')) continue;
    const file = join(entry.parentPath, entry.name);
    const route = `/${relative(outDir, file)}`.replace(/\/?index\.html$|\.html$/, '') || '/';
    const html = readFileSync(file, 'utf8');
    pages.set(route, {
      canonical: attributes(html, /<link rel="canonical" href="([^"]*)"/g),
      ogUrl: attributes(html, /<meta property="og:url" content="([^"]*)"/g),
    });
  }
}, 75_000);

describe('canonical addresses in the built HTML', () => {
  test('every page but the listed ones names itself, in canonical and og:url', () => {
    expect(pages.size).toBeGreaterThan(20);
    const wrong = [...pages]
      .filter(([route]) => !NOT_SELF_CANONICAL.test(route))
      .filter(([route, { canonical, ogUrl }]) => {
        const own = new URL(encodePath(route), SITE_URL).href;
        return ![canonical, ogUrl].every(
          (found) => found.length === 1 && new URL(found[0]!).href === own
        );
      })
      .map(([route, { canonical, ogUrl }]) => `${route}: ${canonical} | ${ogUrl}`);
    expect(wrong).toEqual([]);
  });

  test('the listing pages are among them, a Korean tag encoded once', () => {
    expect(pages.get('/writing')?.canonical).toEqual([`${SITE_URL}/writing`]);
    expect(pages.get('/writing/all')?.canonical).toEqual([`${SITE_URL}/writing/all`]);
    expect(pages.get('/writing/graph')?.canonical).toEqual([`${SITE_URL}/writing/graph`]);
    expect(pages.get('/writing/tags')?.canonical).toEqual([`${SITE_URL}/writing/tags`]);
    expect(pages.get('/writing/tags/글쓰기')?.canonical).toEqual([
      `${SITE_URL}/writing/tags/%EA%B8%80%EC%93%B0%EA%B8%B0`,
    ]);
  });

  test('a tag that is also an Object member gets its page (fixture "Undated Post")', () => {
    expect(pages.has('/writing/tags/constructor')).toBe(true);
  });
});
