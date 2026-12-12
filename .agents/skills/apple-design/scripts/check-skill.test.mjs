#!/usr/bin/env node
// Mutation test for scripts/check-skill.mjs.
//
// A checker that never fails is worthless, so this deliberately breaks one
// invariant at a time in a throwaway copy of the repo and asserts that the
// matching check fires. Run: node scripts/check-skill.test.mjs

import { cpSync, mkdtempSync, readFileSync, writeFileSync, rmSync, mkdirSync, unlinkSync, renameSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');

const MUTATIONS = [
  {
    name: 'a spec value drifts from specs.json',
    expect: 'spec-tables',
    apply: (dir) => {
      const p = join(dir, 'references/accessibility.md');
      writeFileSync(p, readFileSync(p, 'utf8').replace('| iOS, iPadOS | 44×44pt | 28×28pt |', '| iOS, iPadOS | 40×40pt | 28×28pt |'));
    },
  },
  {
    name: 'a condensed spec table is reintroduced with a mislabelled row',
    expect: 'spec-tables',
    apply: (dir) => {
      const p = join(dir, 'SKILL.md');
      const table = [
        '',
        '| Spec | iOS/iPadOS | macOS | tvOS | watchOS | visionOS |',
        '|---|---|---|---|---|---|',
        '| Minimum text size | 17pt | 10pt | 23pt | 12pt | 12pt |',
        '',
      ].join('\n');
      writeFileSync(p, readFileSync(p, 'utf8') + table);
    },
  },
  {
    name: 'a relative link points at a missing file',
    expect: 'links',
    apply: (dir) => {
      const p = join(dir, 'SKILL.md');
      writeFileSync(p, readFileSync(p, 'utf8').replace('(references/principles.md)', '(references/priciples.md)'));
    },
  },
  {
    name: 'a reference file exists but is missing from the index',
    expect: 'ref-index',
    apply: (dir) => {
      mkdirSync(join(dir, 'references'), { recursive: true });
      writeFileSync(join(dir, 'references/extra.md'), '# Extra\n');
    },
  },
  {
    name: 'the README tree stops matching the payload',
    expect: 'readme-tree',
    apply: (dir) => {
      const p = join(dir, 'README.md');
      writeFileSync(p, readFileSync(p, 'utf8').replace('    ├── principles.md', '    ├── principles-old.md'));
    },
  },
  {
    name: 'the plugin manifest and SKILL.md disagree on the skill name',
    expect: 'frontmatter',
    apply: (dir) => {
      const p = join(dir, '.claude-plugin/plugin.json');
      const j = JSON.parse(readFileSync(p, 'utf8'));
      j.name = 'apple-design-v2';
      writeFileSync(p, JSON.stringify(j, null, 2));
    },
  },
  {
    name: 'the marketplace and plugin manifests disagree on the version',
    expect: 'manifests',
    apply: (dir) => {
      const p = join(dir, '.claude-plugin/marketplace.json');
      const j = JSON.parse(readFileSync(p, 'utf8'));
      j.plugins[0].version = '9.9.9';
      writeFileSync(p, JSON.stringify(j, null, 2));
    },
  },
  {
    name: 'prose quotes a minimum control size as a design target',
    expect: 'control-size-prose',
    apply: (dir) => {
      const p = join(dir, 'references/components.md');
      writeFileSync(p, readFileSync(p, 'utf8').replace('Hit target at least **44×44pt**', 'Hit target at least **20×20pt**'));
    },
  },
  {
    name: 'a reference file cites a HIG slug that does not exist',
    expect: 'provenance',
    apply: (dir) => {
      const p = join(dir, 'references/layout.md');
      writeFileSync(p, readFileSync(p, 'utf8').replace('Source: `.../layout`', 'Source: `.../layuot`'));
    },
  },
];

function runCheck(dir) {
  try {
    const out = execFileSync(process.execPath, [join(dir, 'scripts/check-skill.mjs')], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
    return { code: 0, out };
  } catch (e) {
    return { code: e.status ?? 1, out: `${e.stdout ?? ''}${e.stderr ?? ''}` };
  }
}

let failed = 0;
for (const m of MUTATIONS) {
  const dir = mkdtempSync(join(tmpdir(), 'check-skill-test-'));
  try {
    cpSync(ROOT, dir, { recursive: true, filter: (src) => !src.includes('/.git/') && !src.includes('/node_modules/') });
    m.apply(dir);
    const { code, out } = runCheck(dir);
    if (code === 0) {
      console.log(`FAIL  ${m.name}: checker passed, expected the "${m.expect}" check to fail`);
      failed++;
    } else if (!out.includes(`[${m.expect}]`)) {
      console.log(`FAIL  ${m.name}: checker failed but not with "${m.expect}"\n${out}`);
      failed++;
    } else {
      console.log(`ok    ${m.name}`);
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

// The unmutated repo must pass.
{
  const dir = mkdtempSync(join(tmpdir(), 'check-skill-test-'));
  try {
    cpSync(ROOT, dir, { recursive: true, filter: (src) => !src.includes('/.git/') && !src.includes('/node_modules/') });
    const { code, out } = runCheck(dir);
    if (code !== 0) {
      console.log(`FAIL  unmutated repo: checker failed\n${out}`);
      failed++;
    } else {
      console.log('ok    unmutated repo passes every check');
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

console.log(failed === 0 ? '\ncheck-skill.test: all mutations detected' : `\ncheck-skill.test: ${failed} failure(s)`);
process.exit(failed === 0 ? 0 : 1);
