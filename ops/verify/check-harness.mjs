#!/usr/bin/env node
// Keeps the working instructions one neutral set that every AI tool, and a
// person, reads the same way. The rules are written in AGENTS.md ("어떤 AI로
// 일해도 같게") and harness/README.md; this file is the part of them a
// machine can check:
//
//   1. AGENTS.md exists and is small enough for every tool to read whole.
//   2. The tool entry files (CLAUDE.md, GEMINI.md) hold one import line and
//      nothing else, so no tool reads rules the others do not.
//   3. No other instruction file, override file or tool settings folder is in
//      the repository, at any depth.
//   4. AGENTS.md and harness/ name no tool or model, use no tool-only import
//      syntax, and every relative link in them resolves.
//
// It looks at files git tracks or would add, never at ignored ones: a tool
// folder that exists on one machine and is ignored is where tool settings
// belong.
//
// The name lists below are the known ones, not all that exist. Attaching a
// tool means adding its names here (harness/adapters/README.md).
//
// Usage: node ops/verify/check-harness.mjs
//   exit 0 when everything holds, 1 with one line per finding, 2 on a usage
//   or environment error.

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, posix, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

/** The one instruction file every tool reads. */
export const INSTRUCTIONS = 'AGENTS.md';

/**
 * Codex stops reading project instructions at 32 KiB by default, the smallest
 * documented limit among the tools in harness/adapters/README.md. Half of it
 * leaves room for a tool that adds its own preamble.
 */
export const MAX_INSTRUCTIONS_BYTES = 16 * 1024;

/**
 * Entry files for tools that do not read AGENTS.md by themselves, and the
 * single line each must hold. The forms are the ones each tool documents.
 */
export const POINTER_FILES = Object.freeze({
  'CLAUDE.md': '@AGENTS.md',
  'GEMINI.md': '@./AGENTS.md',
});

/** The one document that may name tools: it says how each one attaches. */
export const TOOL_NAMES_ALLOWED_IN = Object.freeze(['harness/adapters/README.md']);

/** File names a tool reads as instructions or settings (compared in lower case). */
const INSTRUCTION_BASENAMES = new Set([
  'agents.md',
  'agents.override.md',
  'claude.md',
  'claude.local.md',
  'gemini.md',
  'copilot-instructions.md',
  '.cursorrules',
  '.windsurfrules',
  '.clinerules',
  '.aider.conf.yml',
  '.mcp.json',
  'opencode.json',
]);

/** Folders that hold one tool's settings, rules, skills or agent definitions. */
const TOOL_FOLDERS = new Set([
  '.agents',
  '.aidlc',
  '.amazonq',
  '.augment',
  '.claude',
  '.clinerules',
  '.codex',
  '.continue',
  '.cursor',
  '.devin',
  '.gemini',
  '.junie',
  '.kiro',
  '.opencode',
  '.roo',
  '.windsurf',
  'aidlc',
]);

/** Folders under .github/ that one assistant reads as instructions. */
const TOOL_FOLDERS_UNDER_GITHUB = new Set(['agents', 'chatmodes', 'instructions', 'prompts']);

const TOOL_OR_MODEL_NAME = new RegExp(
  '\\b(' +
    [
      'aider',
      'anthropic',
      'chatgpt',
      'claude',
      'codex',
      'copilot',
      'cursor',
      'deepseek',
      'fable',
      'gemini',
      'gpt',
      'grok',
      'haiku',
      'llama',
      'mistral',
      'mythos',
      'openai',
      'opencode',
      'opus',
      'sonnet',
      'windsurf',
    ].join('|') +
    ')\\b',
  'gi'
);

/** `@path` outside code: one tool expands it into more instructions, others do not. */
const IMPORT_DIRECTIVE = /(^|[\s(>])@[A-Za-z0-9_.~/-]+/g;

const MARKDOWN_LINK = /\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)/g;

/**
 * Replaces fenced code blocks and inline code spans with spaces, keeping every
 * offset and line break, so that findings point at the right line.
 */
export function blankCode(text) {
  let fence = null;
  return text
    .split('\n')
    .map((line) => {
      // A fence may sit inside a list item or a block quote.
      const body = line.replace(/^[\s>]*/, '');
      const marker = /^(`{3,}|~{3,})/.exec(body);
      if (fence !== null) {
        const closes =
          marker !== null &&
          marker[1][0] === fence[0] &&
          marker[1].length >= fence.length &&
          body.trim() === marker[1];
        if (closes) fence = null;
        return ' '.repeat(line.length);
      }
      if (marker !== null) {
        fence = marker[1];
        return ' '.repeat(line.length);
      }
      return line.replace(/(`+)[^`](?:.*?[^`])?\1(?!`)/g, (span) => ' '.repeat(span.length));
    })
    .join('\n');
}

function lineOf(text, index) {
  let line = 1;
  for (let i = 0; i < index; i += 1) if (text.charCodeAt(i) === 10) line += 1;
  return line;
}

/** @returns {string[]} findings about the instruction file and the entry files. */
export function checkEntryFiles(read) {
  const findings = [];
  const instructions = read(INSTRUCTIONS);
  if (instructions === null || instructions.trim() === '') {
    findings.push(`${INSTRUCTIONS}: missing or empty. It is the one instruction file every tool reads.`);
  } else {
    const bytes = Buffer.byteLength(instructions, 'utf8');
    if (bytes > MAX_INSTRUCTIONS_BYTES) {
      findings.push(
        `${INSTRUCTIONS}: ${bytes} bytes, over the ${MAX_INSTRUCTIONS_BYTES}-byte limit. ` +
          'Some tools stop reading past their limit: keep this file an index and move detail to harness/.'
      );
    }
  }
  for (const [name, line] of Object.entries(POINTER_FILES)) {
    const text = read(name);
    if (text === null) {
      findings.push(`${name}: missing. It must hold the single line "${line}" (harness/adapters/README.md).`);
      continue;
    }
    const normalized = text.replace(/\r\n/g, '\n');
    if (normalized !== `${line}\n` && normalized !== line) {
      findings.push(
        `${name}: must hold the single line "${line}" and nothing else. ` +
          `Rules written here would reach one tool only: put them in ${INSTRUCTIONS} or harness/.`
      );
    }
  }
  return findings;
}

/** @returns {string[]} findings about instruction and settings files that belong to one tool. */
export function findToolSpecificPaths(paths) {
  const findings = [];
  for (const path of paths) {
    const segments = path.split('/');
    const base = segments[segments.length - 1].toLowerCase();
    const folders = segments.slice(0, -1).map((segment) => segment.toLowerCase());
    const atRoot = folders.length === 0;

    if (atRoot && (path === INSTRUCTIONS || Object.hasOwn(POINTER_FILES, path))) continue;

    const toolFolder =
      folders.find((folder) => TOOL_FOLDERS.has(folder)) ??
      (folders[0] === '.github' && TOOL_FOLDERS_UNDER_GITHUB.has(folders[1])
        ? `.github/${folders[1]}`
        : undefined);
    if (toolFolder !== undefined) {
      findings.push(
        `${path}: inside ${toolFolder}/, one tool's own folder. Tool settings stay on each machine ` +
          `(.gitignore); rules go in ${INSTRUCTIONS} or harness/ so that every tool reads them.`
      );
      continue;
    }
    if (INSTRUCTION_BASENAMES.has(base)) {
      findings.push(
        `${path}: a file some tools read as instructions or settings. Only the root ${INSTRUCTIONS} ` +
          `and the one-line entry files (${Object.keys(POINTER_FILES).join(', ')}) may exist, ` +
          'so that every tool reads the same rules everywhere in the repository.'
      );
    }
  }
  return findings;
}

/**
 * @param {{ path: string, text: string }[]} documents AGENTS.md and the Markdown files under harness/
 * @param {(path: string) => boolean} exists whether a repository path is a file or a folder
 * @returns {string[]} findings
 */
export function checkNeutralDocuments(documents, exists) {
  const findings = [];
  for (const { path, text } of documents) {
    const prose = blankCode(text);

    for (const match of prose.matchAll(MARKDOWN_LINK)) {
      const target = match[1];
      if (/^(?:[a-z][a-z0-9+.-]*:|#)/i.test(target)) continue;
      const file = target.split('#')[0];
      if (file === '') continue;
      const resolved = posix.normalize(posix.join(posix.dirname(path), file)).replace(/\/$/, '');
      if (resolved.startsWith('..') || !exists(resolved)) {
        findings.push(
          `${path}:${lineOf(prose, match.index)}: link to ${target} does not resolve. ` +
            'A tool that follows the index must not reach a dead end.'
        );
      }
    }

    // Link targets are addresses, not prose: a vendor's documentation URL is
    // not a rule that names the vendor.
    const sentences = prose.replace(MARKDOWN_LINK, (link) => ' '.repeat(link.length));

    for (const match of sentences.matchAll(IMPORT_DIRECTIVE)) {
      // match[1] is the character before the "@", which may be the line break.
      findings.push(
        `${path}:${lineOf(sentences, match.index + match[1].length)}: "${match[0].trim()}" reads as an import to some tools ` +
          'and as plain text to others. Use a Markdown link, or put it in backticks.'
      );
    }

    if (TOOL_NAMES_ALLOWED_IN.includes(path)) continue;
    for (const match of sentences.matchAll(TOOL_OR_MODEL_NAME)) {
      findings.push(
        `${path}:${lineOf(sentences, match.index)}: names a tool or model ("${match[0]}"). ` +
          'Rules and procedures are the same for every tool and model: say it without the name. ' +
          `How one tool attaches goes in ${TOOL_NAMES_ALLOWED_IN[0]}.`
      );
    }
  }
  return findings;
}

/** Runs every check against a working copy. */
export function checkRepository(root, paths) {
  const read = (path) => {
    const absolute = resolve(root, path);
    return existsSync(absolute) ? readFileSync(absolute, 'utf8') : null;
  };
  const known = new Set(paths);
  const folders = new Set();
  for (const path of paths) {
    let folder = posix.dirname(path);
    while (folder !== '.' && !folders.has(folder)) {
      folders.add(folder);
      folder = posix.dirname(folder);
    }
  }
  const documents = paths
    .filter((path) => path === INSTRUCTIONS || (path.startsWith('harness/') && path.endsWith('.md')))
    .map((path) => ({ path, text: read(path) ?? '' }));
  return {
    documents: documents.length,
    findings: [
      ...checkEntryFiles(read),
      ...findToolSpecificPaths(paths),
      ...checkNeutralDocuments(documents, (path) => known.has(path) || folders.has(path)),
    ],
  };
}

/** Files git tracks or would add, as repository paths; files deleted in the working copy are left out. */
export function listRepositoryPaths(root) {
  const output = execFileSync('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard'], {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  return [...new Set(output.split('\0').filter((path) => path !== ''))]
    .filter((path) => existsSync(resolve(root, path)))
    .sort();
}

function main(argv) {
  if (argv.length > 0) {
    console.error(`check-harness: unknown argument ${argv.join(' ')}`);
    return 2;
  }
  const root = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
  let paths;
  try {
    paths = listRepositoryPaths(root);
  } catch (error) {
    console.error(`check-harness: could not list the repository's files with git: ${error.message}`);
    return 2;
  }
  const { documents, findings } = checkRepository(root, paths);
  if (findings.length > 0) {
    for (const finding of findings) console.error(`check-harness: ${finding}`);
    console.error(
      `check-harness: ${findings.length} finding(s). Why these rules exist: harness/README.md, harness/adapters/README.md`
    );
    return 1;
  }
  console.log(
    `check-harness: ok. ${INSTRUCTIONS} and ${documents - 1} harness documents are tool-neutral; ` +
      `entry files ${Object.keys(POINTER_FILES).join(', ')} hold one import line each.`
  );
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = main(process.argv.slice(2));
}
