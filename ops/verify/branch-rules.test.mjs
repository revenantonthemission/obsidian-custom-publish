// The branch rules live in GitHub's settings, where only the owner can change
// them. The files under docs/ops/rulesets/ are what the owner imports
// (docs/ops/branch-rules.md). These tests keep those files in step with the
// workflows they name, because a required check that no job reports blocks
// every merge.

import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const RULESETS = join(ROOT, 'docs', 'ops', 'rulesets');
const WORKFLOWS = join(ROOT, '.github', 'workflows');

// GitHub Actions, as the app that reports a check. Pinning it means a status
// posted under the same name by a person or by another app does not count. A
// workflow in this repository still reports as GitHub Actions: see the known
// limits in docs/ops/branch-rules.md.
const GITHUB_ACTIONS_APP = 15368;

const rulesets = readdirSync(RULESETS)
  .filter((name) => name.endsWith('.json'))
  .sort()
  .map((name) => ({ name, body: JSON.parse(readFileSync(join(RULESETS, name), 'utf8')) }));

const rule = (body, type) => body.rules.find((item) => item.type === type);
const requiredChecks = (body) => rule(body, 'required_status_checks')?.parameters.required_status_checks ?? [];

/** Every job of every workflow: the name it reports under, and its own lines. */
function workflowJobs() {
  const found = [];
  for (const file of readdirSync(WORKFLOWS).filter((name) => /\.ya?ml$/.test(name)).sort()) {
    const text = readFileSync(join(WORKFLOWS, file), 'utf8');
    const jobsAt = text.search(/^jobs:\s*$/m);
    assert.ok(jobsAt >= 0, `${file} has no jobs`);
    // A job starts at a key two spaces deep and runs to the next one.
    for (const block of text.slice(jobsAt).split(/^(?= {2}[\w-]+:\s*$)/m).slice(1)) {
      const id = block.match(/^ {2}([\w-]+):/)[1];
      const name = block.match(/^ {4}name: (.+)$/m)?.[1].trim() ?? id;
      found.push({ file, text, id, name, block });
    }
  }
  return found;
}

function jobNames() {
  return new Map(workflowJobs().map((job) => [job.name, job]));
}

test('there are two rule sets, in the order they are turned on', () => {
  assert.deepEqual(
    rulesets.map((item) => item.name),
    ['01-develop-main-base.json', '02-develop-main-protected-paths.json']
  );
});

test('every rule set covers develop and main, has no bypass, and arrives switched off', () => {
  for (const { name, body } of rulesets) {
    assert.equal(body.target, 'branch', name);
    assert.deepEqual(body.conditions.ref_name.include, ['refs/heads/develop', 'refs/heads/main'], name);
    assert.deepEqual(body.conditions.ref_name.exclude, [], name);
    // Nobody skips the rules, the owner included. The way out is to switch
    // the rule set off, which leaves a trace.
    assert.deepEqual(body.bypass_actors, [], name);
    // Importing must not start enforcing by itself: the owner switches a rule
    // set on at the step docs/ops/branch-rules.md names.
    assert.equal(body.enforcement, 'disabled', name);
  }
});

test('the base rule set blocks direct pushes, force pushes and deletion', () => {
  const { body } = rulesets[0];
  assert.ok(rule(body, 'deletion'));
  assert.ok(rule(body, 'non_fast_forward'));
  const pull = rule(body, 'pull_request').parameters;
  // The author of a pull request cannot approve it, and some tools open pull
  // requests as the owner, so a required approval would lock the owner out.
  assert.equal(pull.required_approving_review_count, 0);
  assert.equal(pull.require_code_owner_review, false);
});

test('merges are merge commits only', () => {
  // site/scripts/post-deploy-check.mjs rolls a bad publish back by reverting
  // the latest merge commit. A squash or rebase merge leaves none, and the
  // rollback would revert an older, unrelated change.
  assert.deepEqual(rule(rulesets[0].body, 'pull_request').parameters.allowed_merge_methods, ['merge']);
  const rollback = readFileSync(join(ROOT, 'site', 'scripts', 'post-deploy-check.mjs'), 'utf8');
  assert.match(rollback, /'--merges'/);
  assert.match(rollback, /'revert', '-m', '1'/);
});

test('every required check is a job that reports on every pull request', () => {
  const jobs = jobNames();
  const required = rulesets.flatMap(({ body }) => requiredChecks(body));
  assert.deepEqual(
    required.map((check) => check.context).sort(),
    ['protected-paths', 'verify-linux']
  );
  for (const check of required) {
    assert.equal(check.integration_id, GITHUB_ACTIONS_APP, check.context);
    const job = jobs.get(check.context);
    assert.ok(job, `no workflow job is named ${check.context}`);
    // A path filter skips the workflow, and a check that never reports blocks
    // the merge for good.
    assert.ok(!/^\s+paths(-ignore)?:/m.test(job.text), `${job.file} filters by path`);
    assert.match(job.text, /branches: \[develop, main\]/, `${job.file} must run for develop and main`);
  }
});

test('no two jobs report under the same name', () => {
  // GitHub tells checks apart by name. A second job under the name of a
  // required check makes the result ambiguous.
  const names = workflowJobs().map((job) => job.name);
  assert.deepEqual(names.filter((name, index) => names.indexOf(name) !== index), []);
});

test('a required check cannot end as skipped', () => {
  // GitHub counts a skipped job as passed. A job is skipped when its `if` is
  // false or when a job it needs did not succeed, and `!cancelled()` is false
  // in a cancelled run. So a required job has no condition and needs nothing,
  // or it and each of its steps run on `always()` and decide for themselves.
  const jobs = jobNames();
  for (const check of rulesets.flatMap(({ body }) => requiredChecks(body))) {
    const job = jobs.get(check.context);
    assert.ok(job, `no workflow job is named ${check.context}`);
    const { block } = job;
    const condition = block.match(/^ {4}if: (.*)$/m)?.[1];
    if (condition === undefined) {
      assert.ok(!/^ {4}needs:/m.test(block), `${check.context} needs another job, so it must run on always()`);
      continue;
    }
    assert.equal(condition, '${{ always() }}', check.context);
    const steps = block.match(/^ {6}- /gm) ?? [];
    const always = block.match(/^ {8}if: \$\{\{ always\(\) \}\}$/gm) ?? [];
    assert.ok(steps.length > 0 && always.length === steps.length, `${check.context}: every step runs on always()`);
  }
});

test('the path check is required separately, so it can be switched on last', () => {
  assert.deepEqual(requiredChecks(rulesets[0].body).map((check) => check.context), ['verify-linux']);
  assert.deepEqual(requiredChecks(rulesets[1].body).map((check) => check.context), ['protected-paths']);
  assert.equal(rulesets[1].body.rules.length, 1);
});
