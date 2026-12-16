import { expect, test, type Page } from '@playwright/test';
import { axeViolations, gotoSettled, renderedContrast, viewportFor } from './support/hig';

const POST_ROUTE = '/posts/post-with-formatting';
const SITE_ROUTE = '/about';
const HL_CLASSES = [
  'hl-red',
  'hl-orange',
  'hl-yellow',
  'hl-green',
  'hl-blue',
  'hl-purple',
] as const;
const HL_TOKENS = {
  'hl-red': '--c-hl-red',
  'hl-orange': '--c-hl-orange',
  'hl-yellow': '--c-hl-yellow',
  'hl-green': '--c-hl-green',
  'hl-blue': '--c-hl-blue',
  'hl-purple': '--c-hl-purple',
} as const;

async function injectSiteHighlights(page: Page): Promise<void> {
  await page.locator('.site-page-content').evaluate(
    (container, names) => {
      const group = document.createElement('div');
      group.dataset.testid = 'highlight-injection';
      for (const name of names) {
        const paragraph = document.createElement('p');
        const mark = document.createElement('mark');
        mark.className = name;
        mark.dataset.testHighlight = name;
        mark.textContent = `${name} text`;
        paragraph.append(mark);
        group.append(paragraph);
      }
      const paragraph = document.createElement('p');
      const mark = document.createElement('mark');
      const link = document.createElement('a');
      mark.className = 'hl-red';
      mark.dataset.testHighlight = 'hl-link';
      link.href = '/posts/simple-post/';
      link.textContent = 'highlighted link';
      mark.append(link);
      paragraph.append(mark);
      group.append(paragraph);
      container.append(group);
    },
    [...HL_CLASSES]
  );
}

async function backgroundFor(page: Page, token: string): Promise<string> {
  return page.evaluate((name) => {
    const probe = document.createElement('span');
    probe.style.backgroundColor = `var(${name})`;
    document.body.append(probe);
    const value = getComputedStyle(probe).backgroundColor;
    probe.remove();
    return value;
  }, token);
}

async function expectLinkFloor(page: Page, selector: string): Promise<void> {
  const link = page.locator(selector);
  await expect(link).toHaveCSS('text-decoration-line', 'underline');
  const pairs = await renderedContrast(page, selector);
  expect(pairs).toHaveLength(1);
  expect(pairs.filter(({ ratio }) => ratio < 4.5)).toEqual([]);
}

test.use({ viewport: viewportFor(1024) });

test('the post page passes axe in light at every required width', async ({ page }) => {
  for (const width of [320, 768, 1024, 1440]) {
    await page.setViewportSize(viewportFor(width));
    await gotoSettled(page, POST_ROUTE);
    expect(await axeViolations(page), `${POST_ROUTE} ${width}px light`).toEqual([]);
  }
});

test('the post page passes axe in dark at every required width', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  for (const width of [320, 768, 1024, 1440]) {
    await page.setViewportSize(viewportFor(width));
    await gotoSettled(page, POST_ROUTE);
    expect(await axeViolations(page), `${POST_ROUTE} ${width}px dark`).toEqual([]);
  }
});

/** One readable axe rule id per violation line. */
function ruleId(line: string): string {
  return line.split(' (')[0];
}

/** Scans /about with highlight injection optionally applied; returns violation rule ids. */
async function scanSitePage(page: Page, inject: boolean): Promise<string[]> {
  await gotoSettled(page, SITE_ROUTE);
  if (inject) await injectSiteHighlights(page);
  return (await axeViolations(page)).map(ruleId);
}

/**
 * The site page carries one pre-existing axe violation unrelated to highlights
 * (its own home link, `link-in-text-block`, in dark). The injected highlight
 * markup must add no NEW violation rule; compare before/after instead of
 * demanding a zero-violation page the unit did not create.
 */
test('highlight injection adds no new axe violation on the site page in light', async ({
  page,
}) => {
  for (const width of [320, 768, 1024, 1440]) {
    await page.setViewportSize(viewportFor(width));
    const before = await scanSitePage(page, false);
    const after = await scanSitePage(page, true);
    const extra = after.filter((id) => !before.includes(id));
    expect(extra, `${SITE_ROUTE} ${width}px light`).toEqual([]);
  }
});

test('highlight injection adds no new axe violation on the site page in dark', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  for (const width of [320, 768, 1024, 1440]) {
    await page.setViewportSize(viewportFor(width));
    const before = await scanSitePage(page, false);
    const after = await scanSitePage(page, true);
    const extra = after.filter((id) => !before.includes(id));
    expect(extra, `${SITE_ROUTE} ${width}px dark`).toEqual([]);
  }
});

test('both changed routes pass with reduced motion', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  for (const route of [POST_ROUTE, SITE_ROUTE]) {
    await gotoSettled(page, route);
    if (route === SITE_ROUTE) await injectSiteHighlights(page);
    expect(await axeViolations(page), `${route} reduced motion`).toEqual([]);
  }
});

test('the six fills paint their own tokens on the post page and the default mark keeps its token', async ({
  page,
}) => {
  for (const scheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await gotoSettled(page, POST_ROUTE);
    for (const name of HL_CLASSES) {
      const mark = page.locator(`.post-content mark.${name}`);
      await expect(mark, `${name} ${scheme}`).toHaveCount(1);
      await expect(mark).toHaveCSS('background-color', await backgroundFor(page, HL_TOKENS[name]));
    }
    const defaultMark = page.locator('.post-content mark:not([class])').first();
    await expect(defaultMark).toHaveCount(1);
    await expect(defaultMark).toHaveCSS(
      'background-color',
      await backgroundFor(page, '--c-mark-fill')
    );
  }
});

test('the site-page load path paints a fill and links keep their underline and contrast in both containers', async ({
  page,
}) => {
  for (const scheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await gotoSettled(page, POST_ROUTE);
    await expectLinkFloor(page, '.post-content mark:has(a) a');
    await gotoSettled(page, SITE_ROUTE);
    await injectSiteHighlights(page);
    const mark = page.locator('.site-page-content mark[data-test-highlight="hl-link"]');
    await expect(mark).toHaveCount(1);
    await expect(mark).toHaveCSS('background-color', await backgroundFor(page, '--c-hl-red'));
    await expectLinkFloor(page, '.site-page-content mark[data-test-highlight="hl-link"] a');
  }
});

test('hovering a link inside a fill thickens the underline without changing its color', async ({
  page,
}) => {
  for (const scheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await gotoSettled(page, POST_ROUTE);
    const postLink = page.locator('.post-content mark:has(a) a');
    await postLink.scrollIntoViewIfNeeded();
    const postBefore = await postLink.evaluate((link) => {
      const style = getComputedStyle(link);
      return { color: style.color, thickness: style.textDecorationThickness };
    });
    await postLink.hover();
    const postAfter = await postLink.evaluate((link) => {
      const style = getComputedStyle(link);
      return { color: style.color, thickness: style.textDecorationThickness };
    });
    expect(postAfter.thickness, `post ${scheme}`).toBe('2px');
    expect(postAfter.color, `post ${scheme}`).toBe(postBefore.color);

    await gotoSettled(page, SITE_ROUTE);
    await injectSiteHighlights(page);
    const siteLink = page.locator('.site-page-content mark[data-test-highlight="hl-link"] a');
    await siteLink.scrollIntoViewIfNeeded();
    const siteBefore = await siteLink.evaluate((link) => {
      const style = getComputedStyle(link);
      return { color: style.color, thickness: style.textDecorationThickness };
    });
    await siteLink.hover();
    const siteAfter = await siteLink.evaluate((link) => {
      const style = getComputedStyle(link);
      return { color: style.color, thickness: style.textDecorationThickness };
    });
    expect(siteAfter.thickness, `site ${scheme}`).toBe('2px');
    expect(siteAfter.color, `site ${scheme}`).toBe(siteBefore.color);
  }
});
