// Addresses that no longer have a page, and the tag page that takes each one
// over. The list is site/config/retired-addresses.json:
//
//   { "version": 1, "addresses": [{ "from": "/posts/<old slug>", "tag": "<tag>" }] }
//
// A hub had two addresses, /hubs/<slug> and /posts/<slug>, so it takes two rows.
// The target is given as a tag, not as an address: tag-urls.mjs alone writes tag
// addresses.
//
// Two kinds of trouble, two answers:
// - a badly written list throws here. The unit tests read the committed list
//   through this parser, so a bad row fails the pull request and the nightly
//   Verify stage, both before a publish date is stamped into the vault. (`just
//   deploy` by hand has no Verify step: an unchecked edit fails it after.)
// - a row that today's posts make useless is dropped and counted, never an
//   error. A post published under the old address wins over the rule (the
//   server matches rules before files, so the rule would hide it), and a tag
//   that lost its last post leaves the address a plain 404. Neither may stop
//   the night's publish.

import { readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';

import { tagPath } from '../../src/lib/tag-urls.mjs';
import { checkRedirectPath } from '../redirect-table.mjs';

const LIST_FILE = new URL('../../config/retired-addresses.json', import.meta.url);
const LIST_VERSION = 1;
/**
 * The form of a hub's or a post's address: one segment in the preprocessor's
 * slug alphabet (`slugify_heading`). A pasted title, with its capitals, spaces
 * and marks, was never an address and would redirect nothing.
 */
const RETIRED_FROM = /^\/(?:hubs|posts)\/[\p{Alphabetic}\p{N}-]+$/u;

function invalid(detail) {
  return Object.assign(new Error(`RETIRED_ADDRESS_INVALID ${detail}`), {
    code: 'RETIRED_ADDRESS_INVALID',
  });
}

const isComposed = (text) => text === text.normalize('NFC');

function checkedFrom(from, where) {
  if (
    typeof from !== 'string' ||
    !RETIRED_FROM.test(from) ||
    from !== from.toLowerCase() ||
    !isComposed(from)
  ) {
    throw invalid(
      `${where}.from is not /hubs/<slug> or /posts/<slug> in lower case and NFC: ${JSON.stringify(from)}`
    );
  }
  return from;
}

/** The tag page's address. Tags are read from notes in NFC, so a page is too. */
function checkedTarget(tag, where) {
  if (typeof tag !== 'string' || !isComposed(tag)) {
    throw invalid(`${where}.tag is not a string in NFC: ${JSON.stringify(tag)}`);
  }
  let to;
  try {
    to = tagPath(tag);
  } catch (error) {
    throw invalid(`${where}.tag is not a tag: ${error.message}`);
  }
  const condition = checkRedirectPath(to);
  if (condition !== null) throw invalid(`${where}.tag breaks ${condition}: ${tag}`);
  return to;
}

/** The list's rows as `{ from, to, tag }`, or RETIRED_ADDRESS_INVALID. */
export function parseRetiredAddresses(value) {
  if (value?.version !== LIST_VERSION || !Array.isArray(value.addresses)) {
    throw invalid(`the list is not { "version": ${LIST_VERSION}, "addresses": [...] }`);
  }
  const seen = new Set();
  return value.addresses.map((row, index) => {
    const where = `addresses[${index}]`;
    const from = checkedFrom(row?.from, where);
    if (seen.has(from)) throw invalid(`${where}.from is listed twice: ${from}`);
    seen.add(from);
    return Object.freeze({ from, to: checkedTarget(row.tag, where), tag: row.tag });
  });
}

/** The committed list. `listFile` is a test seam. */
export async function readRetiredAddresses(listFile = LIST_FILE) {
  return parseRetiredAddresses(JSON.parse(await readFile(listFile, 'utf8')));
}

async function isBuiltPage(outDir, address) {
  return stat(join(outDir, ...address.split('/'), 'index.html')).then(
    (info) => info.isFile(),
    () => false
  );
}

/**
 * The spellings one old address was reachable under. Slugs are composed (NFC)
 * since 2026-12-24; before that, a note named in decomposed Korean was linked in
 * that form. The server compares exactly, so each form needs its own rule.
 */
function publishedForms(from) {
  return [...new Set([from, from.normalize('NFD')])];
}

/**
 * The rows that hold for this build (`kept`, and the `rules` they make), and
 * those that do not: `taken` have a page of their own again, `orphaned` name a
 * tag without a page.
 */
export async function resolveRetiredAddresses(outDir, rows) {
  const kept = [];
  const taken = [];
  const orphaned = [];
  for (const row of rows) {
    if (await isBuiltPage(outDir, row.from)) taken.push(row);
    else if (!(await isBuiltPage(outDir, row.to))) orphaned.push(row);
    else kept.push(row);
  }
  const rules = kept.flatMap(({ from, to }) =>
    publishedForms(from).map((form) => ({ from: form, to }))
  );
  return { kept, rules, taken, orphaned };
}

/**
 * One line for the build log. A mistyped tag shows here and nowhere else, and
 * only in the build of the real vault (the nightly Build Site stage): a build of
 * the fixture vault drops every tag the fixtures do not use.
 */
export function describeRetiredAddresses({ kept, taken, orphaned }) {
  const parts = [`${kept.length} redirected`, `${taken.length} dropped (a page exists)`];
  const tags = [...new Set(orphaned.map((row) => row.tag))];
  parts.push(
    `${orphaned.length} dropped (no page for the tag${tags.length > 0 ? `: ${tags.join(', ')}` : ''})`
  );
  return `retired addresses: ${parts.join(', ')}`;
}
