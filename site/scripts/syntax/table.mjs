// Writes the table in docs/authoring/obsidian-syntax.md from the syntax
// contract (contract.mjs), so the document people read and the list the judge
// enforces cannot drift apart. The judge fails when the document is stale.
//
//   node site/scripts/syntax/table.mjs            print the table
//   node site/scripts/syntax/table.mjs --write    rewrite it in the document
//   node site/scripts/syntax/table.mjs --check    exit 1 when the document is stale
//
// Only the part between the two marker lines is written. Everything around it
// is edited by hand.

import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

import { GROUNDS, KINDS, rows } from './contract.mjs';

export const DOCUMENT = resolve(
  import.meta.dirname,
  '..',
  '..',
  '..',
  'docs',
  'authoring',
  'obsidian-syntax.md'
);

export const TABLE_START = '<!-- syntax-table:start -->';
export const TABLE_END = '<!-- syntax-table:end -->';

// From the document's folder to the notes.
const NOTES_FROM_DOCUMENT = '../../fixtures/vault/Syntax';

/** Plain text as a table cell: every character shows as written. */
function cellText(text) {
  return text.replace(/[\\`*_{}[\]()#+\-.!|<>~$^=&]/g, '\\$&');
}

/** Markdown as a table cell: only the column separator needs care. */
function cellMarkdown(markdown) {
  return markdown.replace(/\|/g, '\\|');
}

function noteLink(row) {
  return row.unjudged ? row.id : `[${row.id}](${NOTES_FROM_DOCUMENT}/${row.id}.md)`;
}

/** What the tables put after a row's name. */
function marksOf(row) {
  return (
    (row.stops ? ' (발행을 멈춤)' : '') +
    (row.restsOn ? ' (도움말 밖)' : '') +
    (row.unjudged ? ' (판정 밖)' : '')
  );
}

function familiesOf(list) {
  const families = [];
  for (const row of list) if (!families.includes(row.family)) families.push(row.family);
  return families;
}

function summary(allRows) {
  const lines = ['| 구분 | 가짓수 | 옵시디언과 같음 | 아직 다름 |', '| --- | ---: | ---: | ---: |'];
  for (const [kind, label] of Object.entries(KINDS)) {
    const ofKind = allRows.filter((row) => row.kind === kind);
    if (ofKind.length === 0) continue;
    const same = ofKind.filter((row) => row.status === 'same').length;
    lines.push(`| ${label} | ${ofKind.length} | ${same} | ${ofKind.length - same} |`);
  }
  const same = allRows.filter((row) => row.status === 'same').length;
  lines.push(`| 합계 | ${allRows.length} | ${same} | ${allRows.length - same} |`);
  return lines;
}

function gapTable(list) {
  const lines = ['| 번호 | 갈래 | 문법 | 지금 사이트에서는 |', '| --- | --- | --- | --- |'];
  for (const family of familiesOf(list)) {
    for (const row of list.filter((candidate) => candidate.family === family)) {
      lines.push(
        `| ${noteLink(row)} | ${cellText(row.family)} | ${cellText(row.name)}${marksOf(row)} | ${cellMarkdown(row.today)} |`
      );
    }
  }
  return lines;
}

function sameTable(list) {
  const lines = ['| 갈래 | 문법 |', '| --- | --- |'];
  for (const family of familiesOf(list)) {
    const cells = list
      .filter((row) => row.family === family)
      .map((row) => `${noteLink(row)} ${cellText(row.name)}${marksOf(row)}`);
    lines.push(`| ${cellText(family)} (${cells.length}) | ${cells.join('<br>')} |`);
  }
  return lines;
}

/** The rows whose expectation the help does not state, and what each rests on. */
function groundsTable(list) {
  const lines = ['| 번호 | 문법 | 지금 | 기대가 기대는 곳 |', '| --- | --- | --- | --- |'];
  for (const row of list) {
    const grounds = row.restsOn.map((ground) => GROUNDS[ground]).join(', ');
    const now = row.status === 'same' ? '같음' : '아직 다름';
    lines.push(`| ${noteLink(row)} | ${cellText(row.name)} | ${now} | ${grounds} |`);
  }
  return lines;
}

/** The text between the two markers, without them. Ends with a newline. */
export function renderTable(allRows = rows) {
  const gaps = allRows.filter((row) => row.status === 'gap');
  const same = allRows.filter((row) => row.status === 'same');
  const unjudged = allRows.filter((row) => row.unjudged);
  const beyondHelp = allRows.filter((row) => row.restsOn);

  const out = [
    '<!-- 이 구간은 site/scripts/syntax/contract.mjs에서 만듭니다. 손으로 고치지 말고 `node site/scripts/syntax/table.mjs --write`를 돌립니다. -->',
    '',
    '### 한눈에',
    '',
    ...summary(allRows),
    '',
  ];

  for (const [kind, label] of Object.entries(KINDS)) {
    const ofKind = gaps.filter((row) => row.kind === kind);
    if (ofKind.length === 0) continue;
    out.push(`### 아직 다른 것: ${label} (${ofKind.length})`, '', ...gapTable(ofKind), '');
  }

  out.push(`### 옵시디언과 같은 것 (${same.length})`, '', ...sameTable(same), '');

  if (beyondHelp.length > 0) {
    out.push(
      `### 도움말에 없는 기대 (${beyondHelp.length})`,
      '',
      '위의 표에서 "(도움말 밖)"이 붙은 줄입니다. 기대 동작이 Obsidian 도움말에 적혀 있지 않아 다른 곳에 기댔고, 어느 것도 앱에서 확인하지 않았습니다. Obsidian에서 시험 글을 열어 볼 때 이 줄부터 봅니다.',
      '',
      ...groundsTable(beyondHelp),
      ''
    );
  }

  if (unjudged.length > 0) {
    out.push(`### 판정 밖 (${unjudged.length})`, '');
    for (const row of unjudged) {
      out.push(`- ${row.id} ${cellText(row.name)}: ${row.unjudged}`);
    }
    out.push('');
  }
  return out.join('\n');
}

/** The table a document holds now, or null when the markers are missing. */
export function tableIn(documentText) {
  const start = documentText.indexOf(TABLE_START);
  const end = documentText.indexOf(TABLE_END);
  if (start === -1 || end === -1 || end < start) return null;
  return documentText.slice(start + TABLE_START.length + 1, end);
}

/** The document with its table replaced. Throws when the markers are missing. */
export function withTable(documentText, table) {
  if (tableIn(documentText) === null) {
    throw new Error(`the document has no "${TABLE_START}" … "${TABLE_END}" pair`);
  }
  const start = documentText.indexOf(TABLE_START) + TABLE_START.length + 1;
  const end = documentText.indexOf(TABLE_END);
  return documentText.slice(0, start) + table + documentText.slice(end);
}

function main(argv) {
  const table = renderTable();
  if (argv.includes('--write')) {
    writeFileSync(DOCUMENT, withTable(readFileSync(DOCUMENT, 'utf8'), table));
    console.log(`wrote the table to ${DOCUMENT}`);
    return 0;
  }
  if (argv.includes('--check')) {
    if (tableIn(readFileSync(DOCUMENT, 'utf8')) === table) return 0;
    console.error(
      `${DOCUMENT} does not match the contract: run node site/scripts/syntax/table.mjs --write`
    );
    return 1;
  }
  process.stdout.write(table);
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = main(process.argv.slice(2));
}
