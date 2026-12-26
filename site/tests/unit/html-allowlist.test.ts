// The owner's decision of 2026-12-26 (docs/authoring/obsidian-syntax.md,
// "소유자가 정한 것" 4): HTML written in a note passes an allowlist.
//
// The site sends no Content-Security-Policy, so the allowlist in
// src/lib/html-allowlist.ts is the only thing between a `<script>` in a note
// and a visitor's browser. These tests hold it from three sides:
//
//   1. what goes and what stays, one case each;
//   2. a list of known attack shapes, whose rendered page is parsed again
//      the way a browser would and checked by rules written here on their
//      own, not by the allowlist's lists;
//   3. what the build is told about what was taken out.
//
// The rows p04 to p14 and e21 of the syntax contract hold the same for whole
// notes that went through the real preprocessor.
import rehypeParse from 'rehype-parse';
import { unified } from 'unified';
import { visit } from 'unist-util-visit';
import { afterEach, describe, expect, test, vi } from 'vitest';
import type { Element, Root } from 'hast';

import { ALLOWLIST, keepAllowedHtml } from '../../src/lib/html-allowlist.js';
import { renderMarkdown } from '../../src/lib/render.js';

/** The rendered HTML without its line endings. */
async function render(markdown: string): Promise<string> {
  return (await renderMarkdown(markdown)).replace(/\n/g, '');
}

describe('what runs or reaches past the note goes, with what it holds', () => {
  test.each([
    ['a script', '앞\n\n<script>document.title = "x";</script>\n\n뒤\n', '<p>앞</p><p>뒤</p>'],
    ['a script in a line of text', '앞 <script>alert(1)</script> 뒤\n', '<p>앞  뒤</p>'],
    ['a script in capitals, with a source', '<SCRIPT SRC="//x.example/x.js"></SCRIPT>\n', ''],
    [
      'a script inside an element that stays',
      '<div><script>alert(1)</script>글</div>\n',
      '<div>글</div>',
    ],
    ['a style sheet', '글\n\n<style>body { display: none; }</style>\n', '<p>글</p>'],
    ['a drawing', '<svg onload="alert(1)"><script>alert(1)</script><text>글</text></svg>\n', ''],
    ['math written as HTML', '<math><mi>x</mi></math>\n', ''],
    ['a template', '<template><b>글</b></template>\n', ''],
    ['an object and an embed', '<object data="x.swf"></object><embed src="x.swf">\n', ''],
    ['a text field', '<textarea>글</textarea>\n', ''],
    ['a list to choose from', '<select><option>글</option></select>\n', ''],
    ['a comment', '앞\n\n<!-- 숨긴 말 -->\n\n뒤\n', '<p>앞</p><p>뒤</p>'],
  ])('%s', async (_name, markdown, html) => {
    expect(await render(markdown)).toBe(html);
  });
});

describe('a paragraph that held nothing else goes with what was taken out', () => {
  test.each([
    [
      'a script in a paragraph of its own',
      '앞\n\n<span></span><script>alert(1)</script>\n\n뒤\n',
      '<p>앞</p><p><span></span></p><p>뒤</p>',
    ],
    [
      'a picture that may not load',
      '앞\n\n![그림](javascript:alert(1))\n\n뒤\n',
      '<p>앞</p><p>뒤</p>',
    ],
    [
      'a drawing with a line of its own',
      '앞\n\n<svg viewBox="0 0 1 1"><text>글</text></svg>\n\n뒤\n',
      '<p>앞</p><p>뒤</p>',
    ],
  ])('%s', async (_name, markdown, html) => {
    expect(await render(markdown)).toBe(html);
  });

  test('a paragraph that was empty before stays', async () => {
    expect(await render('<p> </p>\n\n<p></p>\n')).toBe('<p> </p><p></p>');
  });
});

describe('an element the list does not know leaves its words', () => {
  test.each([
    ['a tag of the note’s own', '<my-tag attr="1">글</my-tag>\n', '<p>글</p>'],
    [
      'a form, its label and its button',
      '<form action="/x"><label for="a">이름</label><button>보내기</button></form>\n',
      '이름보내기',
    ],
    ['a moving line', '<marquee onstart="alert(1)">글</marquee>\n', '<p>글</p>'],
    [
      'what points the page elsewhere',
      '<base href="//x.example/"><link rel="stylesheet" href="//x.example/x.css"><meta http-equiv="refresh" content="0">\n\n글\n',
      '<p>글</p>',
    ],
  ])('%s', async (_name, markdown, html) => {
    expect(await render(markdown)).toBe(html);
  });

  test('HTML that such an element held as text stays text', async () => {
    const html = await render('<xmp><script>alert(1)</script></xmp>\n');
    expect(html).not.toContain('<script');
    expect(html).toContain('&#x3C;script>alert(1)&#x3C;/script>');
  });
});

describe('an attribute the list does not name goes, and its element stays', () => {
  test.each([
    ['a handler', '<span onclick="alert(1)">글</span>\n', '<p><span>글</span></p>'],
    ['a handler in capitals', '<span ONMOUSEOVER="alert(1)">글</span>\n', '<p><span>글</span></p>'],
    [
      'a handler on a picture',
      '<img src="/assets/a.png" onerror="alert(1)">\n',
      /^<img src="\/assets\/a\.png" loading="[a-z]+"[^>]*>$/,
    ],
    [
      'a handler on what opens',
      '<details open ontoggle="alert(1)"><summary>요약</summary>글</details>\n',
      '<details open><summary>요약</summary>글</details>',
    ],
    [
      'focus and editing',
      '<span tabindex="0" contenteditable autofocus>글</span>\n',
      '<p><span>글</span></p>',
    ],
    [
      'data of the note’s own',
      '<span data-level="1" data-x="y">글</span>\n',
      '<p><span>글</span></p>',
    ],
    ['a name', '<a name="top">글</a>\n', '<p><a>글</a></p>'],
    [
      'a link that reports the click',
      '<a href="/posts/t" ping="https://t.example/">글</a>\n',
      '<p><a href="/posts/t">글</a></p>',
    ],
    [
      'a video that starts by itself',
      '<video src="/assets/v.mp4" controls autoplay></video>\n',
      '<p><video src="/assets/v.mp4" controls></video></p>',
    ],
  ])('%s', async (_name, markdown, html) => {
    if (typeof html === 'string') expect(await render(markdown)).toBe(html);
    else expect(await render(markdown)).toMatch(html);
  });

  test('other picture files for other screens', async () => {
    const html = await render('<img src="/assets/a.png" srcset="https://x.example/b.png 2x">\n');
    expect(html).not.toContain('srcset');
    expect(html).toContain('src="/assets/a.png"');
  });
});

describe('an address has no scheme or one the list names', () => {
  test.each([
    ['a Markdown link', '[글](javascript:alert(1))\n'],
    ['a Markdown link in capitals', '[글](JAVASCRIPT:alert(1))\n'],
    ['a Markdown link in angle brackets', '[글](<javascript:alert(1)>)\n'],
    ['a Markdown link whose colon is written as a reference', '[글](javascript&colon;alert(1))\n'],
    ['a reference link', '[글][주소]\n\n[주소]: javascript:alert(1)\n'],
    ['an HTML link', '<a href="javascript:alert(1)">글</a>\n'],
    ['mixed capitals', '<a href="JaVaScRiPt:alert(1)">글</a>\n'],
    ['white space in front', '<a href="  javascript:alert(1)">글</a>\n'],
    ['a control character in front', '<a href="&#14;javascript:alert(1)">글</a>\n'],
    ['a tab inside the scheme', '<a href="jav&#x09;ascript:alert(1)">글</a>\n'],
    ['a line ending inside the scheme', '<a href="jav&#x0A;ascript:alert(1)">글</a>\n'],
    ['a data address', '<a href="data:text/html,<script>alert(1)</script>">글</a>\n'],
    ['another script language', '<a href="vbscript:msgbox(1)">글</a>\n'],
    ['a file on the reader’s disk', '<a href="file:///etc/passwd">글</a>\n'],
  ])('a link loses its address: %s', async (_name, markdown) => {
    expect(await render(markdown)).toBe('<p><a>글</a></p>');
  });

  test.each([
    ['https', 'https://example.com/a?b=c#d'],
    ['http', 'http://example.com/'],
    ['mail', 'mailto:someone@example.com'],
    ['telephone', 'tel:+82-2-000-0000'],
    ['a path', '/posts/target-note'],
    ['a path next to the page', 'other/page'],
    ['a place on the page', '#section'],
    ['a query', '?q=a:b'],
    ['a path with a colon behind its first slash', '/wiki/Category:Name'],
    ['a host without a scheme', '//example.com/a'],
    ['the Obsidian app, until the owner decides (row d23)', 'obsidian://open?vault=V'],
  ])('a link keeps its address: %s', async (_name, address) => {
    expect(await render(`<a href="${address}">글</a>\n`)).toBe(
      `<p><a href="${address.replace(/&/g, '&#x26;')}">글</a></p>`
    );
  });

  test.each([
    ['a Markdown image', '앞 ![그림](javascript:alert(1)) 뒤\n'],
    ['an HTML image', '앞 <img src="javascript:alert(1)" alt="그림"> 뒤\n'],
    ['a data image', '앞 <img src="data:image/svg+xml,<svg onload=alert(1)>" alt="그림"> 뒤\n'],
    ['an image from a mail address', '앞 <img src="mailto:a@example.com" alt="그림"> 뒤\n'],
  ])('a picture without an address it may load goes: %s', async (_name, markdown) => {
    expect(await render(markdown)).toBe('<p>앞  뒤</p>');
  });

  test('white space around an address the list names is not part of it, as in a browser', async () => {
    expect(await render('<a href="  https://example.com/ ">글</a>\n')).toBe(
      '<p><a href="  https://example.com/ ">글</a></p>'
    );
  });

  test('a quote keeps the page it cites, not a script', async () => {
    expect(await render('<q cite="https://example.com/">글</q>\n')).toBe(
      '<p><q cite="https://example.com/">글</q></p>'
    );
    expect(await render('<q cite="javascript:alert(1)">글</q>\n')).toBe('<p><q>글</q></p>');
  });

  test('an address in angle brackets that is no web address is no link to it', async () => {
    expect(await render('<javascript:alert(1)>\n')).not.toMatch(/href="javascript/);
  });
});

describe('a frame shows another site’s page, or nothing', () => {
  test('a page over https stays, with its size', async () => {
    expect(
      await render(
        '<iframe src="https://example.com/embed" width="560" height="315" allowfullscreen></iframe>\n'
      )
    ).toBe(
      '<iframe src="https://example.com/embed" width="560" height="315" allowfullscreen></iframe>'
    );
  });

  test.each([
    ['a page of the note’s own', '<iframe srcdoc="<script>alert(1)</script>"></iframe>\n'],
    ['a script as its address', '<iframe src="javascript:alert(1)"></iframe>\n'],
    ['a data address', '<iframe src="data:text/html,<script>alert(1)</script>"></iframe>\n'],
    ['no address', '<iframe></iframe>\n'],
  ])('%s: the frame goes', async (_name, markdown) => {
    expect(await render(markdown)).toBe('');
  });

  test('its own page and the rights it asks for go, the frame stays', async () => {
    expect(
      await render(
        '<iframe src="https://example.com/" srcdoc="<b>x</b>" allow="camera; microphone" name="n" sandbox="allow-scripts">대신 보일 글</iframe>\n'
      )
    ).toBe('<iframe src="https://example.com/" sandbox="allow-scripts"></iframe>');
  });
});

describe('a style sets how its own element looks, and nothing else', () => {
  test.each([
    ['the help’s own example', 'font-family: cursive'],
    ['colors', 'color: #c00; background-color: rgb(255, 240, 240)'],
    ['a size and an edge', 'width: 50%; border: 1px solid red; padding: 0 4px'],
    ['a page break for printing', 'page-break-after: always;'],
    ['capitals and !important', 'COLOR: red !important'],
  ])('stays as written: %s', async (_name, style) => {
    expect(await render(`<span style="${style}">글</span>\n`)).toBe(
      `<p><span style="${style}">글</span></p>`
    );
  });

  test.each([
    ['a place over the page', 'position: fixed; top: 0; left: 0; z-index: 9999', null],
    ['a place over the page, next to a color', 'color: red; position: absolute', 'color: red'],
    ['a picture to load', 'background: url(https://t.example/p.gif)', null],
    [
      'a picture to load, under a property that may stay',
      'background-color: url(https://t.example/p.gif)',
      null,
    ],
    ['a picture to load, spelled with an escape', 'color: \\75rl(x)', null],
    ['a script as a value', 'width: expression(alert(1))', null],
    ['text put before the element', 'content: "x"', null],
    ['a declaration hidden behind a comment', 'color: red /* ; */; position: fixed', null],
    ['two declarations run together', 'color: red position: fixed', null],
    ['a property of the note’s own', '--x: 1; color: blue', 'color: blue'],
  ])('goes: %s', async (_name, style, kept) => {
    expect(await render(`<span style="${style.replace(/"/g, '&quot;')}">글</span>\n`)).toBe(
      kept === null ? '<p><span>글</span></p>' : `<p><span style="${kept}">글</span></p>`
    );
  });
});

describe('what Markdown, the preprocessor and plain HTML make stays as it was', () => {
  test.each([
    [
      'inline tags',
      '<u>밑줄</u> <kbd>Ctrl</kbd> x<sup>2</sup> H<sub>2</sub>O <s>지움</s>\n',
      '<p><u>밑줄</u> <kbd>Ctrl</kbd> x<sup>2</sup> H<sub>2</sub>O <s>지움</s></p>',
    ],
    [
      'a class and an id',
      '<div class="mine" id="here">글</div>\n',
      '<div class="mine" id="here">글</div>',
    ],
    [
      'centered and colored text of older HTML',
      '<center><font color="red" size="4">글</font></center>\n',
      '<center><font color="red" size="4">글</font></center>',
    ],
    [
      'what folds',
      '<details><summary>요약</summary>숨은 내용</details>\n',
      '<details><summary>요약</summary>숨은 내용</details>',
    ],
    [
      'a link the preprocessor wrote',
      '<a href="/posts/target-note" title="Target Note">대상</a>\n',
      '<p><a href="/posts/target-note" title="Target Note">대상</a></p>',
    ],
    [
      'a link that opens a new tab',
      '<a href="https://example.com/" target="_blank" rel="noopener noreferrer">글</a>\n',
      '<p><a href="https://example.com/" target="_blank" rel="noopener noreferrer">글</a></p>',
    ],
    [
      'a colored highlight',
      '<mark class="hl-red">형광</mark>\n',
      '<p><mark class="hl-red">형광</mark></p>',
    ],
    [
      'the place of a block id',
      '<div id="^abc"></div>\n\n글 <span id="^def"></span>\n',
      '<div id="^abc"></div><p>글 <span id="^def"></span></p>',
    ],
    [
      'a date',
      '<time class="hub-child-date" datetime="2026-01-02">1월 2일</time>\n',
      '<p><time class="hub-child-date" datetime="2026-01-02">1월 2일</time></p>',
    ],
    [
      'a paragraph centered the way older HTML does it',
      '<p align="center">글</p>\n',
      '<p align="center">글</p>',
    ],
    [
      'the widths of a table written as HTML',
      '<table width="100%"><tr><td width="50%">칸</td></tr></table>\n',
      '<div class="table-wrapper"><table width="100%"><tbody><tr><td width="50%">칸</td></tr></tbody></table></div>',
    ],
    [
      'a table written as HTML',
      '<table><tr><th scope="col" colspan="2">머리</th></tr><tr><td align="right" rowspan="1">칸</td></tr></table>\n',
      '<div class="table-wrapper"><table><tbody><tr><th scope="col" colspan="2">머리</th></tr><tr><td align="right" rowspan="1">칸</td></tr></tbody></table></div>',
    ],
    [
      'a video with its controls',
      '<video controls width="320" poster="/assets/p.png"><source src="/assets/v.webm" type="video/webm"></video>\n',
      '<p><video controls width="320" poster="/assets/p.png"><source src="/assets/v.webm" type="video/webm"></video></p>',
    ],
  ])('%s', async (_name, markdown, html) => {
    expect(await render(markdown)).toBe(html);
  });

  test('a pair of diagram pictures', async () => {
    const html = await render(
      '<div class="diagram-container"><img src="/assets/d-light.svg" alt="" class="diagram diagram-d2 diagram-light"><img src="/assets/d-dark.svg" alt="" class="diagram diagram-d2 diagram-dark"></div>\n'
    );
    expect(html).toMatch(/^<div class="diagram-container"><img src="\/assets\/d-light\.svg"/);
    expect(html).toContain('class="diagram diagram-d2 diagram-light"');
    expect(html).toContain('class="diagram diagram-d2 diagram-dark"');
  });

  test('a footnote, with the marks its links carry', async () => {
    const html = await render('글[^1]\n\n[^1]: 각주\n');
    expect(html).toContain('data-footnote-ref');
    expect(html).toContain('aria-describedby="footnote-label"');
    expect(html).toContain('<section data-footnotes="" class="footnotes">');
    expect(html).toContain('data-footnote-backref');
    expect(html).toContain('aria-label="본문의 1번 각주 위치로 돌아가기"');
  });

  test('a task, and no other input', async () => {
    expect(await render('- [x] 한 일\n')).toBe(
      '<ul class="contains-task-list"><li class="task-list-item"><input type="checkbox" checked disabled> 한 일</li></ul>'
    );
    expect(
      await render('<input type="checkbox" checked> <input type="text" value="글"> 끝\n')
    ).toBe('<p><input type="checkbox" checked>  끝</p>');
  });

  test('code with its language, and a table’s alignment', async () => {
    const code = await render('```js\nconst a = 1;\n```\n');
    expect(code).toContain('<pre class="shiki shiki-themes xcode-light xcode-dark"');
    expect(code).toContain('data-language="js"');
    expect(await render('| 가 | 나 |\n| :-: | -: |\n| 1 | 2 |\n')).toContain(
      '<th align="center">가</th><th align="right">나</th>'
    );
  });
});

describe('a tree made from a note’s text a second time passes the list too', () => {
  test('a link in the words under a picture', async () => {
    const html = await render('![\\[누르기\\](javascript:alert(1))](/assets/a.png)\n');
    expect(html).toContain('<figcaption><a>누르기</a></figcaption>');
    expect(html.replace(/alt="[^"]*"/g, '')).not.toContain('javascript:');
  });

  test('a picture in the words under a picture', async () => {
    const html = await render('![\\!\\[속\\](javascript:alert(1))](/assets/a.png)\n');
    // The picture goes; the caption is then no paragraph and stays the text it was.
    expect(html).toMatch(/<figcaption>!\[속\]\(javascript:alert\(1\)\)<\/figcaption>/);
    expect(html.match(/<img /g)).toHaveLength(1);
  });

  test('a link in a caption the preprocessor wrote for a diagram', async () => {
    const html = await render(
      '<figure class="image-figure diagram-figure"><div class="diagram-container"></div><figcaption>[누르기](javascript:alert(1)) 와 [갈 곳](https://example.com/)</figcaption></figure>\n'
    );
    expect(html).toContain(
      '<figcaption><a>누르기</a> 와 <a href="https://example.com/">갈 곳</a></figcaption>'
    );
  });
});

describe('math stays math', () => {
  test('a link command in a formula makes no link', async () => {
    const html = await render('$$\\href{javascript:alert(1)}{x}$$\n');
    expect(html).not.toMatch(/<a [^>]*href/);
  });

  test('a formula that asks for a class, an id or a style gets none', async () => {
    const html = await render('$$\\htmlStyle{position: fixed}{x} \\htmlId{here}{y}$$\n');
    expect(html).not.toMatch(/style="[^"]*position/);
    expect(html).not.toMatch(/ id="here"/);
  });
});

/** Attack shapes, one note each. Each renders to a page with nothing that runs. */
const ATTACKS: readonly string[] = [
  '<script>alert(1)</script>',
  '<SCRIPT SRC=//x.example/x.js></SCRIPT>',
  '<scr<script>ipt>alert(1)</scr</script>ipt>',
  '<img src=x onerror=alert(1)>',
  '<img src="javascript:alert(1)">',
  '<img src=x:alert(1) onerror=eval(src)>',
  '<img """><script>alert(1)</script>">',
  '<svg onload=alert(1)>',
  '<svg><script>alert(1)</script></svg>',
  '<svg><a xlink:href="javascript:alert(1)"><text y="20">x</text></a></svg>',
  '<svg><foreignObject><iframe srcdoc="<script>alert(1)</script>"></iframe></foreignObject></svg>',
  '<math><mtext><table><mglyph><style><!--</style><img title="--&gt;&lt;img src=1 onerror=alert(1)&gt;">',
  '<math href="javascript:alert(1)">x</math>',
  '<iframe srcdoc="<script>alert(1)</script>"></iframe>',
  '<iframe src="javascript:alert(1)"></iframe>',
  '<iframe src="https://example.com/"></iframe><script>alert(1)</script>',
  '<iframe src="https://example.com/"><script>alert(1)</script></iframe>',
  '<a href="javascript:alert(1)">x</a>',
  '<a href="JaVaScRiPt:alert(1)">x</a>',
  '<a href=" &#14; javascript:alert(1)">x</a>',
  '<a href="jav&#x09;ascript:alert(1)">x</a>',
  '<a href="jav&#x0A;ascript:alert(1)">x</a>',
  '<a href="jav&#x0D;ascript:alert(1)">x</a>',
  '<a href="javascript&colon;alert(1)">x</a>',
  '<a href="data:text/html,<script>alert(1)</script>">x</a>',
  '<a href="vbscript:msgbox(1)">x</a>',
  '<a xlink:href="javascript:alert(1)">x</a>',
  '<a href="x" target="_blank" onclick="alert(1)">x</a>',
  '[x](javascript:alert(1))',
  '[x](JAVASCRIPT:alert(1))',
  '[x](<javascript:alert(1)>)',
  '[x](javascript&colon;alert(1))',
  '[x](data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==)',
  '![x](javascript:alert(1))',
  '<javascript:alert(1)>',
  '[x][r]\n\n[r]: javascript:alert(1)',
  '<form action="javascript:alert(1)"><input type=submit></form>',
  '<button formaction="javascript:alert(1)">x</button>',
  '<input onfocus=alert(1) autofocus>',
  '<input type="checkbox" onchange="alert(1)">',
  '<details open ontoggle=alert(1)>x</details>',
  '<body onload=alert(1)>',
  '<object data="javascript:alert(1)"></object>',
  '<embed src="javascript:alert(1)">',
  '<link rel=stylesheet href="//x.example/x.css">',
  '<meta http-equiv="refresh" content="0;url=javascript:alert(1)">',
  '<base href="//x.example/">',
  '<style>@import url(//x.example/x.css);</style>',
  '<style>body{display:none}</style>',
  '<div style="background:url(javascript:alert(1))">x</div>',
  '<div style="background-image: url(https://t.example/p.gif)">x</div>',
  '<div style="position:fixed;top:0;left:0;width:100%;height:100%">x</div>',
  '<div style="width: expression(alert(1))">x</div>',
  '<div style="color: red; POSITION: fixed">x</div>',
  '<div style="color:red;\\70osition:fixed">x</div>',
  '<p style="color:red;position:absolute">x</p>',
  '<video src=x onerror=alert(1)></video>',
  '<audio src=x onerror=alert(1)></audio>',
  '<video><source onerror=alert(1) src=x></video>',
  '<video poster="javascript:alert(1)"></video>',
  '<marquee onstart=alert(1)>x</marquee>',
  '<noscript><p title="</noscript><img src=x onerror=alert(1)>"></noscript>',
  '<textarea><script>alert(1)</script></textarea>',
  '<title><script>alert(1)</script></title>',
  '<xmp><script>alert(1)</script></xmp>',
  '<plaintext><script>alert(1)</script>',
  '<template><script>alert(1)</script></template>',
  '<span id="x" tabindex="0" onfocus="alert(1)">x</span>',
  '<isindex type=image src=1 onerror=alert(1)>',
  '<table background="javascript:alert(1)"><tr><td>x</td></tr></table>',
  '<q cite="javascript:alert(1)">x</q>',
  '<blockquote cite="javascript:alert(1)">x</blockquote>',
  '<del cite="javascript:alert(1)">x</del>',
  '<a href="/x" ping="https://t.example/">x</a>',
  '<img src="/a.png" srcset="https://t.example/p.gif 2x">',
  '<img src="/a.png" usemap="#m"><map name="m"><area href="javascript:alert(1)" shape="rect" coords="0,0,9,9"></map>',
  '<div data-level="1" data-title="<img src=x onerror=alert(1)>">x</div>',
  '> [!note] <img src=x onerror=alert(1)>\n> <script>alert(1)</script>',
  '![\\[x\\](javascript:alert(1))](/assets/a.png)',
  '![\\!\\[x\\](javascript:alert(1))](/assets/a.png)',
  '<figure><figcaption>[x](javascript:alert(1))</figcaption></figure>',
  '| a |\n| --- |\n| <img src=x onerror=alert(1)> |',
  '- <script>alert(1)</script>\n- [x](javascript:alert(1))',
  '# 제목 <img src=x onerror=alert(1)>',
  '글[^1]\n\n[^1]: <script>alert(1)</script> [x](javascript:alert(1))',
  '*[HTML]: <script>alert(1)</script>\n\nHTML',
  '용어\n: <a href="javascript:alert(1)">x</a>',
];

const WEB = /^(https?:|mailto:|tel:|obsidian:)/i;
const NO_SCHEME = /^[^:]*$|^[^:]*[/?#]/;

/** Rules for a page that runs nothing, written without the allowlist's lists. */
function whatWouldRun(html: string): string[] {
  const tree = unified().use(rehypeParse, { fragment: true }).parse(html) as Root;
  const found: string[] = [];
  visit(tree, 'element', (node: Element) => {
    const tag = node.tagName;
    if (
      [
        'script',
        'style',
        'object',
        'embed',
        'template',
        'form',
        'button',
        'select',
        'textarea',
      ].includes(tag) ||
      [
        'svg',
        'math',
        'link',
        'meta',
        'base',
        'frame',
        'frameset',
        'applet',
        'area',
        'map',
      ].includes(tag)
    ) {
      found.push(`<${tag}>`);
    }
    if (tag === 'input' && node.properties.type !== 'checkbox')
      found.push('<input> that is no checkbox');
    for (const [name, value] of Object.entries(node.properties)) {
      const text = Array.isArray(value) ? value.join(' ') : String(value);
      // An address as a browser reads it: without control characters and spaces.
      // eslint-disable-next-line no-control-regex
      const address = text.replace(/[\u0000-\u0020\u007f-\u009f]/g, '');
      if (/^on/i.test(name)) found.push(`${name} on <${tag}>`);
      if (
        [
          'srcDoc',
          'srcSet',
          'ping',
          'formAction',
          'action',
          'background',
          'xLinkHref',
          'autoPlay',
          'allow',
          'name',
          'useMap',
        ].includes(name)
      ) {
        found.push(`${name} on <${tag}>`);
      }
      if (name.startsWith('data') && !name.startsWith('dataFootnote') && name !== 'dataLanguage') {
        found.push(`${name} on <${tag}>`);
      }
      if (['href', 'cite'].includes(name) && !NO_SCHEME.test(address) && !WEB.test(address)) {
        found.push(`${name}="${text}" on <${tag}>`);
      }
      if (
        ['src', 'poster'].includes(name) &&
        !NO_SCHEME.test(address) &&
        !/^https?:/i.test(address)
      ) {
        found.push(`${name}="${text}" on <${tag}>`);
      }
      if (
        name === 'style' &&
        /position|url\s*\(|expression|@import|\\|z-index|background\s*:|content\s*:/i.test(text)
      ) {
        found.push(`style="${text}" on <${tag}>`);
      }
    }
  });
  return found;
}

describe('known attack shapes', () => {
  test('the rules of this test find what runs in a page that was not cleaned', () => {
    expect(
      whatWouldRun('<p onclick="x">글</p><script>1</script><a href="javascript:x">a</a>')
    ).toEqual(['onClick on <p>', '<script>', 'href="javascript:x" on <a>']);
    expect(
      whatWouldRun('<p><a href="/posts/a">글</a> <img src="https://example.com/a.png"></p>')
    ).toEqual([]);
  });

  test.each(ATTACKS.map((attack, at) => [at + 1, attack] as const))(
    'shape %i renders to a page that runs nothing: %s',
    async (_at, attack) => {
      for (const markdown of [
        `${attack}\n`,
        `앞 글 ${attack} 뒷글\n`,
        `> ${attack.replace(/\n/g, '\n> ')}\n`,
      ]) {
        const html = await renderMarkdown(markdown);
        expect(whatWouldRun(html), html).toEqual([]);
      }
    }
  );
});

describe('the lists are these and no wider', () => {
  // A second copy of the lists in html-allowlist.ts, on purpose. Widening a
  // list there fails here until this copy is widened too, and a changed
  // expectation is named in the pull request (AGENTS.md, "테스트").
  const sorted = (names: Iterable<string>): string[] => [...names].sort();

  test('the elements that pass, each with the attributes of its own', () => {
    expect(ALLOWLIST.elements).toEqual({
      a: ['href', 'rel', 'target', 'download', 'dataFootnoteRef', 'dataFootnoteBackref'],
      abbr: [],
      b: [],
      bdi: [],
      bdo: [],
      big: [],
      br: [],
      cite: [],
      code: [],
      del: ['cite', 'dateTime'],
      dfn: [],
      em: [],
      font: ['color', 'size', 'face'],
      i: [],
      ins: ['cite', 'dateTime'],
      kbd: [],
      mark: [],
      q: ['cite'],
      rp: [],
      rt: [],
      ruby: [],
      s: [],
      samp: [],
      small: [],
      span: [],
      strike: [],
      strong: [],
      sub: [],
      sup: [],
      time: ['dateTime'],
      tt: [],
      u: [],
      var: [],
      wbr: [],
      blockquote: ['cite'],
      center: [],
      dd: [],
      details: ['open'],
      div: [],
      dl: [],
      dt: [],
      figcaption: [],
      figure: [],
      h1: [],
      h2: [],
      h3: [],
      h4: [],
      h5: [],
      h6: [],
      hr: [],
      li: ['value'],
      ol: ['start', 'reversed', 'type'],
      p: [],
      pre: [],
      section: ['dataFootnotes'],
      summary: [],
      ul: [],
      caption: [],
      col: ['span', 'width'],
      colgroup: ['span'],
      table: ['width'],
      tbody: [],
      td: ['colSpan', 'rowSpan', 'headers', 'width'],
      tfoot: [],
      th: ['colSpan', 'rowSpan', 'headers', 'scope', 'width'],
      thead: [],
      tr: [],
      img: ['src', 'alt', 'width', 'height'],
      audio: ['src', 'controls', 'loop', 'muted', 'preload'],
      video: [
        'src',
        'controls',
        'loop',
        'muted',
        'preload',
        'poster',
        'width',
        'height',
        'playsInline',
      ],
      source: ['src', 'type'],
      track: ['src', 'kind', 'srcLang', 'label', 'default'],
      iframe: [
        'src',
        'width',
        'height',
        'allowFullScreen',
        'loading',
        'referrerPolicy',
        'sandbox',
        'frameBorder',
      ],
      input: ['type', 'checked', 'disabled'],
    });
  });

  test('the attributes any element may carry', () => {
    expect(sorted(ALLOWLIST.anyElement)).toEqual([
      'align',
      'ariaDescribedBy',
      'ariaHidden',
      'ariaLabel',
      'ariaLabelledBy',
      'className',
      'dir',
      'id',
      'lang',
      'style',
      'title',
    ]);
  });

  test('the elements that go with what they hold, and those that need a source', () => {
    expect(sorted(ALLOWLIST.droppedWithContent)).toEqual([
      'applet',
      'canvas',
      'embed',
      'frame',
      'frameset',
      'head',
      'iframe',
      'math',
      'noscript',
      'object',
      'script',
      'select',
      'style',
      'svg',
      'template',
      'textarea',
      'title',
    ]);
    expect(sorted(ALLOWLIST.needsSource)).toEqual(['iframe', 'img', 'source', 'track']);
  });

  test('the schemes of an address', () => {
    expect(sorted(ALLOWLIST.linkSchemes)).toEqual(['http', 'https', 'mailto', 'obsidian', 'tel']);
    expect(sorted(ALLOWLIST.sourceSchemes)).toEqual(['http', 'https']);
  });

  test('the properties and functions of a style', () => {
    expect(sorted(ALLOWLIST.styleProperties)).toEqual([
      'background-color',
      'border',
      'border-bottom',
      'border-collapse',
      'border-color',
      'border-left',
      'border-radius',
      'border-right',
      'border-spacing',
      'border-style',
      'border-top',
      'border-width',
      'break-after',
      'break-before',
      'break-inside',
      'clear',
      'color',
      'display',
      'float',
      'font-family',
      'font-size',
      'font-style',
      'font-variant',
      'font-weight',
      'height',
      'letter-spacing',
      'line-height',
      'list-style-type',
      'margin',
      'margin-bottom',
      'margin-left',
      'margin-right',
      'margin-top',
      'max-height',
      'max-width',
      'min-height',
      'min-width',
      'opacity',
      'overflow-wrap',
      'padding',
      'padding-bottom',
      'padding-left',
      'padding-right',
      'padding-top',
      'page-break-after',
      'page-break-before',
      'page-break-inside',
      'text-align',
      'text-decoration',
      'text-decoration-color',
      'text-decoration-line',
      'text-decoration-style',
      'text-indent',
      'text-transform',
      'vertical-align',
      'white-space',
      'width',
      'word-break',
      'word-spacing',
    ]);
    expect(sorted(ALLOWLIST.styleFunctions)).toEqual([
      'calc',
      'clamp',
      'hsl',
      'hsla',
      'max',
      'min',
      'rgb',
      'rgba',
      'var',
    ]);
  });

  test('only a frame is in both lists: it passes with a source and goes whole without', () => {
    const both = sorted(ALLOWLIST.droppedWithContent).filter((tag) =>
      Object.hasOwn(ALLOWLIST.elements, tag)
    );
    expect(both).toEqual(['iframe']);
  });
});

describe('the step itself', () => {
  const element = (
    tagName: string,
    properties: Element['properties'] = {},
    children: Element['children'] = []
  ): Element => ({
    type: 'element',
    tagName,
    properties,
    children,
  });
  const text = (value: string) => ({ type: 'text' as const, value });
  const root = (...children: Root['children']): Root => ({ type: 'root', children });

  test('a tag name is looked up as a name of the list, not of the language', () => {
    const tree = root(
      element('constructor', {}, [text('가')]),
      element('__proto__', {}, [text('나')]),
      element('toString', { onClick: 'x' }, [text('다')])
    );
    expect(keepAllowedHtml(tree).children).toEqual([text('가'), text('나'), text('다')]);
  });

  test('a tag in capitals is the same tag', () => {
    expect(
      keepAllowedHtml(
        root(element('SCRIPT', {}, [text('alert(1)')]), element('B', {}, [text('글')]))
      ).children
    ).toEqual([element('B', {}, [text('글')])]);
  });

  test('HTML that was never parsed, a comment and a doctype go', () => {
    const tree = root(
      { type: 'raw', value: '<script>alert(1)</script>' } as unknown as Root['children'][number],
      { type: 'comment', value: '숨긴 말' },
      { type: 'doctype' },
      text('글')
    );
    expect(keepAllowedHtml(tree).children).toEqual([text('글')]);
  });

  test('an address that is not text is no address', () => {
    const tree = root(
      element('a', { href: ['javascript:alert(1)'] as unknown as string }, [text('글')])
    );
    expect(keepAllowedHtml(tree).children).toEqual([element('a', {}, [text('글')])]);
  });

  test('what an element carries besides its attributes is left alone', () => {
    const carried = { meta: 'title="a.js"' };
    const code = element('code', { className: ['language-js'] }, [text('a')]);
    code.data = carried as Element['data'];
    expect(keepAllowedHtml(root(element('pre', {}, [code]))).children).toEqual([
      element('pre', {}, [code]),
    ]);
    expect(code.data).toBe(carried);
  });

  test('cleaning a cleaned tree changes nothing and takes nothing out', () => {
    const tree = root(
      element('div', { className: ['a'], style: 'color: red; position: fixed', onClick: 'x' }, [
        element('script', {}, [text('1')]),
        element('my-tag', {}, [
          element('a', { href: 'javascript:x', title: '제목' }, [text('글')]),
        ]),
        element('iframe', { src: 'https://example.com/', srcDoc: 'x' }, [text('대신')]),
      ])
    );
    const once = structuredClone(keepAllowedHtml(tree));
    const removed: string[] = [];
    expect(keepAllowedHtml(tree, (what) => removed.push(what))).toEqual(once);
    expect(removed).toEqual([]);
  });

  test('what was taken out is told in fixed words and plain names', () => {
    const removed: string[] = [];
    keepAllowedHtml(
      root(
        element('script', {}, [text('비밀 글')]),
        element('my-tag', {}, [text('글')]),
        element('o:p', {}, [text('글')]),
        element(
          'span',
          { onClick: '비밀', 'data-비밀': 'x', style: 'position: fixed', dataLevel: '1' },
          []
        ),
        element('a', { href: 'javascript:비밀()' }, []),
        element('img', { src: 'data:비밀' }, []),
        element('input', { type: 'text', value: '비밀' }, []),
        { type: 'comment', value: '비밀' }
      ),
      (what) => removed.push(what)
    );
    expect(removed).toEqual([
      '<script>',
      '<my-tag> (its content stays)',
      '<…> (its content stays)',
      'onclick on <span>',
      '… on <span>',
      'style on <span> (some of it)',
      'datalevel on <span>',
      'href on <a> (its address)',
      'src on <img> (its address)',
      '<img>',
      '<input>',
      '<!-- -->',
    ]);
    expect(removed.join(' ')).not.toContain('비밀');
  });
});

describe('what the build is told', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  test('one line for a note, with what was taken out and how often', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    await renderMarkdown(
      '<span onclick="비밀()">가</span> <span onclick="비밀()">나</span>\n\n<script>비밀()</script>\n\n![\\[글\\](javascript:비밀())](/assets/a.png)\n',
      { source: 'posts/some-note' }
    );
    expect(warn.mock.calls).toEqual([
      [
        'html-allowlist: posts/some-note: took out <script>, href on <a> (its address), onclick on <span> (2 times)',
      ],
    ]);
  });

  test('nothing for a note that lost nothing, and nothing without a name for the note', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    await renderMarkdown('<u>밑줄</u> [글](https://example.com/)\n', { source: 'posts/some-note' });
    await renderMarkdown('<script>alert(1)</script>\n');
    expect(warn).not.toHaveBeenCalled();
  });
});
