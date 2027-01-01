// The size of an image is read at the end of its text, behind a bar
// (src/lib/image-size-syntax.ts): `![글|100](주소)`. The preprocessor writes
// an embedded image file the same way, as a Markdown image, so these tests
// also hold what that form must give: the text read back letter for letter,
// and a next line that is still Markdown.
import { describe, expect, test } from 'vitest';

import { renderMarkdown } from '../../src/lib/render.js';

/** The rendered HTML on one line. */
async function render(markdown: string): Promise<string> {
  return (await renderMarkdown(markdown)).replace(/\n/g, '');
}

/** The first `<img …>` tag of the rendered HTML. */
async function image(markdown: string): Promise<string> {
  const tag = /<img\b[^>]*>/.exec(await render(markdown));
  if (tag === null) throw new Error('no image');
  return tag[0];
}

describe('a size at the end of an image text', () => {
  test('a width', async () => {
    const tag = await image('![바깥 그림|100](https://example.com/a.png)\n');
    expect(tag).toContain('alt="바깥 그림"');
    expect(tag).toContain('width="100"');
    expect(tag).not.toContain('height=');
  });

  test('a width and a height', async () => {
    const tag = await image('![|100x145](https://example.com/a.png)\n');
    expect(tag).toContain('alt=""');
    expect(tag).toContain('width="100"');
    expect(tag).toContain('height="145"');
  });

  test('the caption is the text without the size', async () => {
    expect(await render('![그림 설명 |300](https://example.com/a.png)\n')).toMatch(
      /^<figure class="image-figure"><img [^>]*alt="그림 설명"[^>]*width="300"[^>]*><figcaption>그림 설명<\/figcaption><\/figure>$/
    );
  });

  test('an image with a size and no text gets no caption', async () => {
    expect(await render('![|100](https://example.com/a.png)\n')).toMatch(
      /^<p><img [^>]*alt=""[^>]*width="100"[^>]*><\/p>$/
    );
  });

  test('in a table the bar carries a backslash', async () => {
    const html = await render('| 열 |\n| --- |\n| ![\\|50](https://example.com/a.png) |\n');
    expect(html).toMatch(/<td><img [^>]*alt=""[^>]*width="50"[^>]*><\/td>/);
  });

  test('an image written by reference', async () => {
    const tag = await image('![글|120][그림]\n\n[그림]: https://example.com/a.png\n');
    expect(tag).toContain('alt="글"');
    expect(tag).toContain('width="120"');
  });

  test('a number is a size whatever its digits, as in the preprocessor', async () => {
    // `IMAGE_SIZE_RE` of the preprocessor takes `0` and `007` for sizes and
    // writes them behind the bar. Read otherwise here, `|0` would be a caption.
    const zero = await image('![값|0](https://example.com/a.png)\n');
    expect(zero).toContain('alt="값"');
    expect(zero).toContain('width="0"');
    const padded = await image('![\\|007x010](https://example.com/a.png)\n');
    expect(padded).toContain('alt=""');
    expect(padded).toContain('width="7"');
    expect(padded).toContain('height="10"');
  });

  test('a linked image', async () => {
    expect(await render('[![글|80](https://example.com/a.png)](https://example.com/)\n')).toMatch(
      /^<p><a href="https:\/\/example\.com\/"><img [^>]*alt="글"[^>]*width="80"[^>]*><\/a><\/p>$/
    );
  });
});

describe('what is not a size stays in the text', () => {
  test.each([
    ['a word behind the bar', '![값|크게](https://example.com/a.png)\n', '값|크게'],
    ['a unit behind the number', '![값|100px](https://example.com/a.png)\n', '값|100px'],
    ['a number without a bar', '![100](https://example.com/a.png)\n', '100'],
    ['a bar that is not the last one', '![100|값](https://example.com/a.png)\n', '100|값'],
  ])('%s', async (_name, markdown, alt) => {
    const tag = await image(markdown);
    expect(tag).toContain(`alt="${alt}"`);
    expect(tag).not.toContain('width=');
  });

  test('an <img> tag written in a note keeps its alt', async () => {
    const tag = await image('<img src="https://example.com/a.png" alt="값|100">\n');
    expect(tag).toContain('alt="값|100"');
    expect(tag).not.toContain('width=');
  });
});

describe('an image file the preprocessor wrote as a Markdown image', () => {
  test('the next line is still Markdown', async () => {
    const html = await render('![](/assets/a.png)\n그림 바로 다음 줄의 `<b>코드</b>` 예요.\n');
    expect(html).toContain('<code>&#x3C;b>코드&#x3C;/b></code>');
    expect(html).not.toContain('<b>코드</b>');
    expect(html).toMatch(/^<p><img [^>]*src="\/assets\/a\.png"[^>]*>/);
  });

  test('a text with a backslash before every punctuation mark is read back as written', async () => {
    // What `markdown_text` of the preprocessor writes for the caption
    // `*별* [대괄호] `백틱` $5$ <b> a|b \ 끝`.
    const written = '\\*별\\* \\[대괄호\\] \\`백틱\\` \\$5\\$ \\<b\\> a\\|b \\\\ 끝';
    const html = await render(`![${written}](/assets/a.png)\n`);
    // The caption is rendered as Markdown of its own (render-captions.test.ts),
    // so the text is read here from `alt`, its character references resolved.
    const alt = /<img [^>]*alt="([^"]*)"/
      .exec(html)?.[1]
      ?.replace(/&#x([0-9a-f]+);/gi, (_reference, hex: string) =>
        String.fromCodePoint(Number.parseInt(hex, 16))
      );
    expect(alt).toBe('*별* [대괄호] `백틱` $5$ <b> a|b \\ 끝');
  });

  test('a file name with punctuation is written with percent signs', async () => {
    const tag = await image('![](/assets/my%20shot%20%281%29.png#invert)\n');
    expect(tag).toContain('src="/assets/my%20shot%20%281%29.png#invert"');
  });
});
