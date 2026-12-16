// A diagram fence's `caption="…"` parameter becomes the diagram's
// <figcaption> (the preprocessor wraps the rendered diagram in a figure), so a
// captioned diagram reads like a captioned image. Reads the run's shared
// default build, like hig-built-html.test.ts.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { beforeAll, describe, expect, test } from 'vitest';

import { sharedDefaultBuild } from './support/astro-build.js';

describe('diagram captions', () => {
  let html = '';

  beforeAll(async () => {
    const outDir = await sharedDefaultBuild();
    html = await readFile(join(outDir, 'posts', 'post-with-diagrams', 'index.html'), 'utf8');
  }, 75_000);

  test('the fence caption becomes the diagram figure’s figcaption', () => {
    expect(html).toContain('<figure class="image-figure diagram-figure">');
    expect(html).toContain('<figcaption>그림 1. 요청 처리 흐름.</figcaption>');
  });

  test('only the captioned diagram gets a figure', () => {
    expect(html.match(/<figure class="image-figure diagram-figure">/g)).toHaveLength(1);
  });
});
