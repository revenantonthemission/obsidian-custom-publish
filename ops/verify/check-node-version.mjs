#!/usr/bin/env node
// Fails fast when the running Node is not the version pinned in `.node-version`.
//
// Why exact: the manual accessibility review record is bound to the exact Node
// version (the review-subject digest hashes it), so `npm run test:e2e` fails
// closed under any other Node — even another patch release. Stopping here, with
// the reason, is cheaper than a fifteen-minute run that ends in a digest
// mismatch. `.node-version` is the only place the value is written; raising it
// is a change-window task (docs/ops/verification.md).
//
// Usage:
//   node ops/verify/check-node-version.mjs               exact match or exit 1
//   node ops/verify/check-node-version.mjs --strict      same; ignores the override
//   node ops/verify/check-node-version.mjs --overridable
//       exact match, or — outside CI only — VERIFY_NODE_MISMATCH=warn turns
//       the failure into a warning for an exploratory run that is not a verdict.

import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const EXACT_VERSION = /^\d+\.\d+\.\d+$/;

/** Reads the pinned version; rejects anything but one exact `x.y.z`. */
export function parsePinnedVersion(text) {
  const lines = text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== '' && !line.startsWith('#'));
  if (lines.length !== 1) {
    throw new Error(`.node-version must hold exactly one version, found ${lines.length} lines`);
  }
  const version = lines[0].replace(/^v/, '');
  if (!EXACT_VERSION.test(version)) {
    throw new Error(`.node-version must be an exact x.y.z version, found "${lines[0]}"`);
  }
  return version;
}

/**
 * Decides the outcome. `overridable` and `env` are inputs so that the decision
 * is a pure function of its arguments.
 *
 * @returns {{ ok: boolean, verdict: boolean, message: string }}
 *   `ok` is the exit status; `verdict` is false when a mismatch was waved through.
 */
export function checkNodeVersion({ pinned, running, overridable = false, env = {} }) {
  const actual = running.replace(/^v/, '');
  if (actual === pinned) {
    return { ok: true, verdict: true, message: `node ${actual} matches .node-version` };
  }
  const reason =
    `node ${actual} is running, but .node-version pins ${pinned}. ` +
    'The accessibility review record is bound to the exact Node version, ' +
    'so test:e2e fails closed under any other. ' +
    `Switch to ${pinned} (for example: nvm install ${pinned} && nvm use ${pinned}).`;
  const waved = overridable && !env.CI && env.VERIFY_NODE_MISMATCH === 'warn';
  if (waved) {
    return {
      ok: true,
      verdict: false,
      message: `WARNING: ${reason} Continuing because VERIFY_NODE_MISMATCH=warn: this run is not a verdict.`,
    };
  }
  return { ok: false, verdict: false, message: `ERROR: ${reason}` };
}

function main(argv) {
  const known = new Set(['--strict', '--overridable']);
  const unknown = argv.filter((arg) => !known.has(arg));
  if (unknown.length > 0) {
    console.error(`check-node-version: unknown argument ${unknown.join(' ')}`);
    return 2;
  }
  const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
  let pinned;
  try {
    pinned = parsePinnedVersion(readFileSync(resolve(repoRoot, '.node-version'), 'utf8'));
  } catch (error) {
    console.error(`check-node-version: ${error.message}`);
    return 2;
  }
  const result = checkNodeVersion({
    pinned,
    running: process.versions.node,
    overridable: argv.includes('--overridable') && !argv.includes('--strict'),
    env: process.env,
  });
  (result.ok && result.verdict ? console.log : console.error)(`check-node-version: ${result.message}`);
  return result.ok ? 0 : 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = main(process.argv.slice(2));
}
