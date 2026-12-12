#!/usr/bin/env node
// Checks for this repo's agent-facing payload.
//
// Every rule here exists because the equivalent sentence of prose could not be
// trusted to stay true: numeric specs drift between files, a renamed file leaves
// a dangling link, a new reference file is added but never routed to, a README
// tree stops matching the tree on disk.
//
// Run: node scripts/check-skill.mjs   (exit code 1 = failure)

import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { dirname, join, resolve, relative, posix } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const PAYLOAD_MARKDOWN = ['SKILL.md', 'README.md', 'README.zh-CN.md', ...readdirSync(join(ROOT, 'references')).filter((f) => f.endsWith('.md')).map((f) => `references/${f}`)];
const REFERENCE_FILES = readdirSync(join(ROOT, 'references')).filter((f) => f.endsWith('.md')).map((f) => `references/${f}`);

const failures = [];
const fail = (check, file, line, message) => failures.push({ check, file, line, message });

const read = (rel) => readFileSync(join(ROOT, rel), 'utf8');
const lines = (rel) => read(rel).split('\n');

// ---------------------------------------------------------------- markdown --

function frontmatter(text) {
  const m = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text);
  if (!m) return null;
  const data = {};
  for (const raw of m[1].split('\n')) {
    const mm = /^([A-Za-z0-9_-]+):\s*(.*)$/.exec(raw);
    if (mm) data[mm[1]] = mm[2].trim().replace(/^["']|["']$/g, '');
  }
  return { data, bodyStart: m[0].split('\n').length };
}

const isSeparatorRow = (cells) => cells.every((c) => /^:?-{2,}:?$/.test(c));

// Returns [{ header, rows:[{line, cells}], startLine }]
function tables(text) {
  const out = [];
  let cur = null;
  text.split('\n').forEach((raw, i) => {
    const t = raw.trim();
    if (t.startsWith('|') && t.endsWith('|') && t.length > 1) {
      const cells = t.slice(1, -1).split('|').map((c) => c.trim());
      if (isSeparatorRow(cells)) return;
      if (!cur) cur = { header: cells, rows: [], startLine: i + 1 };
      else cur.rows.push({ line: i + 1, cells });
    } else if (cur) {
      out.push(cur);
      cur = null;
    }
  });
  if (cur) out.push(cur);
  return out;
}

function isTableLine(text, index) {
  return text.split('\n')[index].trim().startsWith('|');
}

// Links that point at a sibling file in this repo.
function relativeLinks(text) {
  const out = [];
  const re = /\[([^\]]*)\]\(([^)\s]+)\)/g;
  let m;
  while ((m = re.exec(text))) out.push({ target: m[2], index: m.index });
  return out;
}

const lineOfIndex = (text, index) => text.slice(0, index).split('\n').length;

const PLATFORM_ALIASES = { 'iOS, iPadOS': 'iOS/iPadOS', 'iOS/iPadOS': 'iOS/iPadOS' };

function parsePlatform(label) {
  const key = label.trim();
  return PLATFORM_ALIASES[key] ?? key;
}

function parsePt(cell) {
  const m = /^(\d+(?:\.\d+)?)\s*(?:pt|×\s*\d+\s*pt)?$/.exec(cell.trim());
  return m ? Number(m[1]) : null;
}

function parseSize(cell) {
  const m = /^(\d+)\s*[×x]\s*(\d+)\s*pt$/.exec(cell.trim());
  return m ? [Number(m[1]), Number(m[2])] : null;
}

function parseRatio(cell) {
  const m = /^(\d+(?:\.\d+)?)\s*:\s*1\b/.exec(cell.trim());
  return m ? Number(m[1]) : null;
}

const sizeKey = (s) => `${s[0]}×${s[1]}`;
const specs = JSON.parse(read('specs.json'));

// ------------------------------------------------------------------ checks --

// 1. SKILL.md frontmatter is valid and agrees with the plugin manifest.
{
  const check = 'frontmatter';
  const fm = frontmatter(read('SKILL.md'));
  if (!fm) {
    fail(check, 'SKILL.md', 1, 'missing YAML frontmatter');
  } else {
    const { name, description } = fm.data;
    if (!name) fail(check, 'SKILL.md', 2, 'frontmatter has no `name`');
    else {
      if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(name)) fail(check, 'SKILL.md', 2, `name "${name}" must be lowercase kebab-case`);
      if (name.length > 64) fail(check, 'SKILL.md', 2, `name is ${name.length} chars (limit 64)`);
    }
    if (!description) fail(check, 'SKILL.md', 3, 'frontmatter has no `description`');
    else if (description.length > 1024) fail(check, 'SKILL.md', 3, `description is ${description.length} chars (limit 1024)`);

    const plugin = JSON.parse(read('.claude-plugin/plugin.json'));
    if (name && plugin.name !== name) fail(check, '.claude-plugin/plugin.json', 2, `plugin name "${plugin.name}" != SKILL.md name "${name}"`);
  }
}

// 2. The two manifests agree with each other.
{
  const check = 'manifests';
  const plugin = JSON.parse(read('.claude-plugin/plugin.json'));
  const market = JSON.parse(read('.claude-plugin/marketplace.json'));
  const entry = market.plugins?.find((p) => p.name === plugin.name);
  if (!entry) fail(check, '.claude-plugin/marketplace.json', 1, `no marketplace entry named "${plugin.name}"`);
  else {
    if (entry.version !== plugin.version) fail(check, '.claude-plugin/marketplace.json', 1, `marketplace version "${entry.version}" != plugin version "${plugin.version}"`);
    if (entry.author?.name !== plugin.author?.name) fail(check, '.claude-plugin/marketplace.json', 1, `marketplace author "${entry.author?.name}" != plugin author "${plugin.author?.name}"`);
  }
  if (market.owner?.name !== plugin.author?.name) fail(check, '.claude-plugin/marketplace.json', 1, `marketplace owner "${market.owner?.name}" != plugin author "${plugin.author?.name}"`);
}

// 3. Every relative link in the payload resolves.
{
  const check = 'links';
  for (const rel of PAYLOAD_MARKDOWN) {
    const text = read(rel);
    for (const { target, index } of relativeLinks(text)) {
      if (/^(https?:|mailto:|#)/.test(target)) continue;
      const clean = target.split('#')[0];
      if (!clean) continue;
      const abs = resolve(dirname(join(ROOT, rel)), clean);
      if (!existsSync(abs)) {
        fail(check, rel, lineOfIndex(text, index), `link target does not exist: ${target}`);
      }
    }
  }
}

// 4. SKILL.md's reference index lists exactly the files in references/.
{
  const check = 'ref-index';
  const text = read('SKILL.md');
  const section = /^##\s+Reference file index\b([\s\S]*?)(?=^##\s|\Z)/m.exec(text);
  if (!section) {
    fail(check, 'SKILL.md', 1, 'no "## Reference file index" section');
  } else {
    const listed = new Set();
    for (const { target } of relativeLinks(section[1])) {
      const m = /^references\/([\w.-]+\.md)$/.exec(target);
      if (m) listed.add(m[1]);
    }
    const onDisk = new Set(REFERENCE_FILES.map((f) => f.replace('references/', '')));
    for (const f of onDisk) if (!listed.has(f)) fail(check, 'SKILL.md', 1, `references/${f} exists but is not listed in the reference index`);
    for (const f of listed) if (!onDisk.has(f)) fail(check, 'SKILL.md', 1, `reference index lists references/${f}, which does not exist`);
  }
}

// 5. The README tree lists exactly the payload files, in both languages.
{
  const check = 'readme-tree';
  const payload = new Set([
    'SKILL.md',
    '.claude-plugin/marketplace.json',
    '.claude-plugin/plugin.json',
    ...REFERENCE_FILES,
  ]);
  const trees = new Map();
  for (const rel of ['README.md', 'README.zh-CN.md']) {
    const text = read(rel);
    const blocks = [...text.matchAll(/```[a-z]*\n([\s\S]*?)```/g)];
    const block = blocks.find((b) => /[├└]/.test(b[1]));
    if (!block) {
      fail(check, rel, 1, 'no directory-tree code block found');
      continue;
    }
    const found = new Set();
    const stack = [];
    for (const raw of block[1].split('\n')) {
      const m = /^(.*?)(├──|└──)\s*(.+?)\s*(?:#.*)?$/.exec(raw);
      if (!m) continue;
      const depth = m[1].length / 4;
      const name = m[3];
      if (name.endsWith('/')) {
        stack[depth] = name.replace(/\/$/, '');
        continue;
      }
      const path = [...stack.slice(0, depth), name].join('/');
      found.add(path.replace(/^apple-design\//, ''));
    }
    trees.set(rel, found);
    for (const f of found) if (!payload.has(f)) fail(check, rel, 1, `tree lists "${f}", which is not part of the skill payload`);
    for (const f of payload) if (!found.has(f)) fail(check, rel, 1, `tree does not list payload file "${f}"`);
  }
  const [a, b] = [...trees.values()];
  if (a && b) {
    for (const f of a) if (!b.has(f)) fail(check, 'README.zh-CN.md', 1, `tree lists "${f}" but README.md does not`);
    for (const f of b) if (!a.has(f)) fail(check, 'README.md', 1, `tree lists "${f}" but README.zh-CN.md does not`);
  }
}

// 6. The two READMEs stay structurally in sync.
{
  const check = 'readme-parity';
  const stat = (rel) => {
    const text = read(rel);
    const headings = (text.match(/^##\s+/gm) ?? []).length;
    const fences = (text.match(/^```/gm) ?? []).length;
    const links = new Set(
      relativeLinks(text)
        .map((l) => l.target)
        .filter((t) => !/^(https?:|mailto:|#)/.test(t) && !/^README(\.zh-CN)?\.md$/.test(t))
    );
    return { headings, fences, links };
  };
  const en = stat('README.md');
  const zh = stat('README.zh-CN.md');
  if (en.headings !== zh.headings) fail(check, 'README.zh-CN.md', 1, `section count ${zh.headings} != README.md ${en.headings}`);
  if (en.fences !== zh.fences) fail(check, 'README.zh-CN.md', 1, `code-block count ${zh.fences} != README.md ${en.fences}`);
  for (const l of en.links) if (!zh.links.has(l)) fail(check, 'README.zh-CN.md', 1, `relative link "${l}" is missing from the Chinese README`);
  for (const l of zh.links) if (!en.links.has(l)) fail(check, 'README.md', 1, `relative link "${l}" is missing from the English README`);
}

// 7. Every spec table in the payload matches specs.json exactly.
//    Two shapes are recognised: platform-per-row (authoritative tables) and
//    platform-per-column (condensed tables). A row label decides which spec it
//    carries, so a mislabelled row ("minimum" holding the default value) fails.
{
  const check = 'spec-tables';
  const seen = { textSize: 0, controlSize: 0, contrast: 0 };
  const isPlatform = (label) => Boolean(specs.textSize[parsePlatform(label)]);

  const checkRow = (rel, line, label, cells, platform) => {
    const lower = label.toLowerCase();
    const kind = lower.includes('contrast')
      ? 'contrast'
      : lower.includes('control') || lower.includes('hit target')
        ? 'controlSize'
        : lower.includes('text') || lower.includes('font') || lower.includes('type')
          ? 'textSize'
          : null;
    if (!kind) return false;
    const want = kind === 'contrast' ? specs.contrast : specs[kind];
    if (kind === 'contrast') {
      const expected = /18\s*pt/.test(label) ? specs.contrast['18pt'] : specs.contrast.atMost17pt;
      const v = parseRatio(cells);
      if (v !== expected) fail(check, rel, line, `${platform} "${label}" ${cells} != specs.json ${expected}:1`);
    } else if (kind === 'textSize') {
      const expected = lower.startsWith('minimum') || lower.includes('minimum') ? want[platform].minimum : want[platform].default;
      const v = parsePt(cells);
      if (v !== expected) fail(check, rel, line, `${platform} "${label}" ${cells} != specs.json ${expected}pt`);
    } else {
      const expected = lower.includes('minimum') ? want[platform].minimum : want[platform].default;
      const v = parseSize(cells);
      if (!v || sizeKey(v) !== sizeKey(expected)) fail(check, rel, line, `${platform} "${label}" ${cells} != specs.json ${sizeKey(expected)}pt`);
    }
    return true;
  };

  for (const rel of PAYLOAD_MARKDOWN) {
    const text = read(rel);
    for (const table of tables(text)) {
      const h = table.header;
      const h1 = (h[1] ?? '').toLowerCase();
      // Shape A: one platform per row.
      if (h[0] === 'Platform' && h1.includes('default') && (h[2] ?? '').toLowerCase().includes('minimum')) {
        const kind = h1.includes('control') || h1.includes('hit target') ? 'controlSize' : 'textSize';
        seen[kind]++;
        for (const row of table.rows) {
          const platform = parsePlatform(row.cells[0]);
          const want = specs[kind][platform];
          if (!want) { fail(check, rel, row.line, `unknown platform "${row.cells[0]}" in ${kind} table`); continue; }
          const d = kind === 'textSize' ? parsePt(row.cells[1]) : parseSize(row.cells[1]);
          const m = kind === 'textSize' ? parsePt(row.cells[2]) : parseSize(row.cells[2]);
          const dk = kind === 'textSize' ? String(d) : sizeKey(d ?? []);
          const mk = kind === 'textSize' ? String(m) : sizeKey(m ?? []);
          const wd = kind === 'textSize' ? String(want.default) : sizeKey(want.default);
          const wm = kind === 'textSize' ? String(want.minimum) : sizeKey(want.minimum);
          if (dk !== wd) fail(check, rel, row.line, `${platform} default ${kind} ${row.cells[1]} != specs.json ${wd}`);
          if (mk !== wm) fail(check, rel, row.line, `${platform} minimum ${kind} ${row.cells[2]} != specs.json ${wm}`);
        }
        continue;
      }
      // Shape A': contrast, platform per row.
      if (h[0] === 'Text size' && h[1] === 'Weight' && h[2] === 'Minimum contrast ratio') {
        seen.contrast++;
        const want = [specs.contrast.atMost17pt, specs.contrast['18pt'], specs.contrast.bold];
        table.rows.forEach((row, i) => {
          const r = parseRatio(row.cells[2]);
          if (r !== want[i]) fail(check, rel, row.line, `contrast ratio ${row.cells[2]} != specs.json ${want[i]}:1`);
        });
        continue;
      }
      // Shape B: one platform per column.
      if (h.length > 1 && h.slice(1).filter(isPlatform).length >= 2) {
        const platforms = h.slice(1).map(parsePlatform);
        for (const row of table.rows) {
          let carry = null;
          for (let i = 0; i < platforms.length; i++) {
            const cell = row.cells[i + 1];
            const platform = platforms[i];
            if (!specs.textSize[platform]) continue;
            if (/^same$/i.test(cell)) {
              if (carry === null) { fail(check, rel, row.line, `row "${row.cells[0]}" uses "same" with no preceding value`); continue; }
              if (!checkRow(rel, row.line, row.cells[0], carry, platform)) continue;
              continue;
            }
            const handled = checkRow(rel, row.line, row.cells[0], cell, platform);
            if (handled && carry === null) carry = cell;
          }
        }
      }
    }
  }
  if (seen.textSize === 0) fail(check, 'references/accessibility.md', 1, 'no text-size table found anywhere in the payload');
  if (seen.controlSize === 0) fail(check, 'references/accessibility.md', 1, 'no control-size table found anywhere in the payload');
  if (seen.contrast === 0) fail(check, 'references/accessibility.md', 1, 'no contrast table found anywhere in the payload');
}

// 8. Outside accessibility.md, prose may only quote a *default* control size.
//    The minimum sizes are absolute floors, not design targets, so a user must
//    never be handed one as the size to design to.
{
  const check = 'control-size-prose';
  const defaults = new Set(Object.values(specs.controlSize).map((v) => sizeKey(v.default)));
  for (const rel of PAYLOAD_MARKDOWN) {
    if (rel === 'references/accessibility.md') continue;
    const text = read(rel);
    text.split('\n').forEach((raw, i) => {
      if (raw.trim().startsWith('|')) return; // tables are checked by spec-tables
      for (const m of raw.matchAll(/(\d+)\s*[×x]\s*(\d+)\s*pt\b/g)) {
        const key = `${m[1]}×${m[2]}`;
        if (!defaults.has(key)) {
          fail(check, rel, i + 1, `quotes control size ${key}pt, which is not any platform's default control size`);
        }
      }
    });
  }
}

// 9. Every reference file cites a `Source:` line, and every `.../slug` it cites
//    exists in the HIG sitemap. (The sitemap is the source index itself.)
{
  const check = 'provenance';
  const sitemap = read('references/hig-sitemap.md');
  const known = new Set([...sitemap.matchAll(/`([a-z0-9-]+)`/g)].map((m) => m[1]));
  for (const rel of REFERENCE_FILES) {
    if (rel === 'references/hig-sitemap.md') continue;
    const text = read(rel);
    const srcLine = text.split('\n').find((l) => l.startsWith('Source:'));
    if (!srcLine) {
      fail(check, rel, 1, 'no `Source:` line citing the official HIG page');
      continue;
    }
    let cited = 0;
    for (const m of srcLine.matchAll(/`\.\.\.\/([a-z0-9-]+)`/g)) {
      cited++;
      if (!known.has(m[1])) fail(check, rel, 1, `Source cites HIG slug "${m[1]}", which is not in references/hig-sitemap.md`);
    }
    if (cited === 0 && !srcLine.includes('developer.apple.com')) {
      fail(check, rel, 1, '`Source:` line cites nothing recognisable');
    }
  }
}

// ------------------------------------------------------------------ report --

const asJson = process.argv.includes('--json');
if (asJson) {
  console.log(JSON.stringify({ ok: failures.length === 0, failures }, null, 2));
} else if (failures.length === 0) {
  console.log('check-skill: all checks passed');
} else {
  for (const f of failures) console.log(`${f.file}:${f.line}: [${f.check}] ${f.message}`);
  console.log(`\ncheck-skill: ${failures.length} failure(s)`);
}
process.exit(failures.length === 0 ? 0 : 1);
