// Callouts are made by the renderer out of the quotes the Markdown parser
// reads (src/lib/callouts.ts). These tests hold the shapes a line-by-line
// reading got wrong, and the ways to write `[!type]` without a callout.
import { describe, expect, test } from 'vitest';

import { renderMarkdown } from '../../src/lib/render.js';

/** The rendered HTML on one line, so a test reads the nesting at a glance. */
async function render(markdown: string): Promise<string> {
  return (await renderMarkdown(markdown)).replace(/\n/g, '');
}

const title = (text: string): string =>
  `<div class="callout-title"><span class="callout-title-inner">${text}</span></div>`;

describe('a quote that starts with [!type] is a callout', () => {
  test('title and body', async () => {
    expect(await render('> [!info] 알림 제목\n> 알림 내용\n')).toBe(
      `<div class="callout callout-info">${title('알림 제목')}<p>알림 내용</p></div>`
    );
  });

  test('without a title, the title is the type with its first letter in upper case', async () => {
    expect(await render('> [!tip]\n> 팁 내용\n')).toBe(
      `<div class="callout callout-tip">${title('Tip')}<p>팁 내용</p></div>`
    );
    expect(await render('> [!FAQ]\n')).toBe(
      `<div class="callout callout-faq">${title('Faq')}</div>`
    );
  });

  test('a title and nothing else', async () => {
    expect(await render('> [!tip] 제목만\n')).toBe(
      `<div class="callout callout-tip">${title('제목만')}</div>`
    );
  });

  test('- folds it closed and + folds it open', async () => {
    expect(await render('> [!faq]- 접힌 질문\n> 숨은 답\n')).toBe(
      '<details class="callout callout-faq"><summary class="callout-title">' +
        '<span class="callout-title-inner">접힌 질문</span></summary><p>숨은 답</p></details>'
    );
    expect(await render('> [!faq]+ 펼친 질문\n> 보이는 답\n')).toContain(
      '<details class="callout callout-faq" open><summary class="callout-title">'
    );
    expect(await render('> [!faq]-\n> 숨은 답\n')).toContain(
      '<span class="callout-title-inner">Faq</span></summary>'
    );
  });

  test('the type is read without regard to case and may be any word', async () => {
    expect(await render('> [!INFO] 제목\n')).toContain('<div class="callout callout-info">');
    expect(await render('> [!my-custom] 내 종류\n> 내용\n')).toBe(
      `<div class="callout callout-my-custom">${title('내 종류')}<p>내용</p></div>`
    );
    expect(await render('> [!정보] 제목\n')).toContain('<div class="callout callout-정보">');
  });

  test('what follows a | inside the brackets is dropped', async () => {
    expect(await render('> [!note|wide] 제목\n')).toBe(
      `<div class="callout callout-note">${title('제목')}</div>`
    );
  });

  test('a type is one class name, whatever characters it is written with', async () => {
    expect(await render('> [!x" onclick="y] 제목\n')).toBe(
      `<div class="callout callout-x-onclick-y">${title('제목')}</div>`
    );
    // Without a title the type is shown as text, never as markup.
    expect(await render('> [!a&b] \n')).toBe(
      `<div class="callout callout-a-b">${title('A&#x26;b')}</div>`
    );
  });
});

describe('the parser decides what belongs to a callout', () => {
  test('a callout inside a callout', async () => {
    expect(await render('> [!question] 바깥 질문\n> > [!todo] 안쪽 할 일\n> > 안쪽 내용\n')).toBe(
      `<div class="callout callout-question">${title('바깥 질문')}` +
        `<div class="callout callout-todo">${title('안쪽 할 일')}<p>안쪽 내용</p></div></div>`
    );
  });

  test('a callout in a list item', async () => {
    expect(await render('- 항목\n  > [!note] 목록 안\n  > 내용\n')).toBe(
      `<ul><li>항목<div class="callout callout-note">${title('목록 안')}<p>내용</p></div></li></ul>`
    );
  });

  test('a line that goes on without its > stays in the callout, and is Markdown', async () => {
    expect(
      await render('> [!note] 알림 제목\n> 알림 내용\n이어 쓴 줄의 `<b>코드</b>` 예요.\n')
    ).toBe(
      `<div class="callout callout-note">${title('알림 제목')}` +
        '<p>알림 내용<br>이어 쓴 줄의 <code>&#x3C;b>코드&#x3C;/b></code> 예요.</p></div>'
    );
  });

  test('blocks in the body: a list right below the title, a code block, a quote', async () => {
    expect(await render('> [!note]\n> - 하나\n> - 둘\n')).toBe(
      `<div class="callout callout-note">${title('Note')}<ul><li>하나</li><li>둘</li></ul></div>`
    );
    const code = await render('> [!note] 제목\n> ```\n> > [!tip] 코드\n> ```\n');
    expect(code).toContain('callout-note');
    expect(code).not.toContain('callout-tip');
    expect(await render('> [!note] 제목\n> > 그냥 인용\n')).toBe(
      `<div class="callout callout-note">${title('제목')}<blockquote><p>그냥 인용</p></blockquote></div>`
    );
  });

  test('a blank quote line after the title starts the body', async () => {
    expect(await render('> [!note] 제목\n>\n> 본문\n')).toBe(
      `<div class="callout callout-note">${title('제목')}<p>본문</p></div>`
    );
  });

  test('> without a space, and a note with CRLF line endings', async () => {
    expect(await render('>[!note] 붙여 쓴\n>내용\n')).toBe(
      `<div class="callout callout-note">${title('붙여 쓴')}<p>내용</p></div>`
    );
    expect((await render('> [!note] 제목\r\n> 내용\r\n')).replace(/\r/g, '')).toBe(
      `<div class="callout callout-note">${title('제목')}<p>내용</p></div>`
    );
  });
});

describe('a title is inline Markdown', () => {
  test('bold text, a link and code', async () => {
    expect(
      await render(
        '> [!note] **굵은** 제목과 <a href="/posts/target-note">Target Note</a>, `<b>`\n> 내용\n'
      )
    ).toBe(
      `<div class="callout callout-note">${title(
        '<strong>굵은</strong> 제목과 <a href="/posts/target-note">Target Note</a>, <code>&#x3C;b></code>'
      )}<p>내용</p></div>`
    );
  });

  test('the title ends at the end of its line, wherever that falls', async () => {
    // A hard line break (two spaces) ends the title like any line ending.
    expect(await render('> [!note] 제목  \n> 내용\n')).toBe(
      `<div class="callout callout-note">${title('제목')}<p>내용</p></div>`
    );
    // Bold text that runs over the line ending is split, not moved.
    expect(await render('> [!note] **굵게\n> 이어서** 끝\n')).toBe(
      `<div class="callout callout-note">${title('<strong>굵게</strong>')}` +
        '<p><strong>이어서</strong> 끝</p></div>'
    );
  });

  test('an abbreviation that spells the type does not hide the marker', async () => {
    const html = await render('*[FAQ]: Frequently Asked Questions\n\n> [!FAQ] FAQ 모음\n> 내용\n');
    expect(html).toBe(
      `<div class="callout callout-faq">${title(
        '<abbr title="Frequently Asked Questions">FAQ</abbr> 모음'
      )}<p>내용</p></div>`
    );
  });
});

describe('[!type] written as text is not a callout', () => {
  test('an escaped bracket', async () => {
    expect(await render('> \\[!note] 글자\n> 내용\n')).toBe(
      '<blockquote><p>[!note] 글자<br>내용</p></blockquote>'
    );
  });

  test('a character reference', async () => {
    expect(await render('> &#91;!note] 글자\n')).toBe(
      '<blockquote><p>[!note] 글자</p></blockquote>'
    );
  });

  test('not on the first line of the quote', async () => {
    expect(await render('> 첫 줄\n> [!note] 둘째 줄\n')).toBe(
      '<blockquote><p>첫 줄<br>[!note] 둘째 줄</p></blockquote>'
    );
  });

  test('a quote written as HTML', async () => {
    expect(await render('<blockquote><p>[!note] 날 HTML</p></blockquote>\n')).toBe(
      '<blockquote><p>[!note] 날 HTML</p></blockquote>'
    );
  });

  test('brackets that the parser reads as a link', async () => {
    const html = await render('> [!note](https://example.com) 링크\n');
    expect(html).toContain('<blockquote>');
    expect(html).not.toContain('callout');
  });

  test('an empty type', async () => {
    expect(await render('> [!] 글자\n')).toBe('<blockquote><p>[!] 글자</p></blockquote>');
  });

  test('outside a quote', async () => {
    expect(await render('[!note] 문단\n')).toBe('<p>[!note] 문단</p>');
  });
});
