#!/usr/bin/env node
// Builds an adblock Resource library from a uBlock Origin checkout.
// Node standard library only. Does not copy uBlock Origin sources into this repo.

import { execFileSync } from 'node:child_process';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const MIN_RESOURCES = 50;

const MIME = {
  '.css': 'text/css',
  '.gif': 'image/gif',
  '.html': 'text/html',
  '.js': 'application/javascript',
  '.json': 'application/json',
  '.mp3': 'audio/mp3',
  '.mp4': 'video/mp4',
  '.png': 'image/png',
  '.txt': 'text/plain',
  '.xml': 'text/xml',
};

function usage() {
  console.error('usage: node tools/resources/build.mjs <uBlock checkout> <output directory>');
  process.exit(1);
}

function mimeOf(name) {
  return MIME[path.extname(name).toLowerCase()] || 'text/plain';
}

function aliasesOf(value) {
  if (value == null) return [];
  return Array.isArray(value) ? value : [value];
}

function git(checkout, args) {
  return execFileSync('git', ['-C', checkout, ...args], { encoding: 'utf8' }).trim();
}

function refuse(message) {
  console.error(message);
  process.exit(1);
}

const checkout = process.argv[2];
const outDir = process.argv[3];
if (!checkout || !outDir) usage();

const { builtinScriptlets } = await import(
  pathToFileURL(path.join(checkout, 'src/js/resources/scriptlets.js')).href
);
const redirects = (
  await import(pathToFileURL(path.join(checkout, 'src/js/redirect-resources.js')).href)
).default;

const resources = [];
const names = new Map();

function remember(name, kind) {
  if (names.has(name)) {
    refuse(`duplicate name or alias ${name} (${names.get(name)} and ${kind})`);
  }
  names.set(name, kind);
}

for (const entry of builtinScriptlets) {
  remember(entry.name, 'scriptlet');
  for (const alias of entry.aliases || []) remember(alias, `alias of ${entry.name}`);
  resources.push({
    name: entry.name,
    aliases: entry.aliases || [],
    kind: { mime: 'application/javascript' },
    content: Buffer.from(entry.fn.toString(), 'utf8').toString('base64'),
    dependencies: entry.dependencies || [],
    permission: entry.requiresTrust ? 1 : 0,
  });
}

let redirectCount = 0;
for (const [name, info] of redirects) {
  if (info.params) continue;
  remember(name, 'redirect');
  for (const alias of aliasesOf(info.alias)) remember(alias, `alias of ${name}`);
  const bytes = await readFile(path.join(checkout, 'src/web_accessible_resources', name));
  resources.push({
    name,
    aliases: aliasesOf(info.alias),
    kind: { mime: mimeOf(name) },
    content: bytes.toString('base64'),
    dependencies: [],
    permission: info.requiresTrust ? 1 : 0,
  });
  redirectCount += 1;
}

const known = new Set(resources.map((entry) => entry.name));
for (const entry of resources) {
  for (const dep of entry.dependencies) {
    if (!known.has(dep)) refuse(`dependency ${dep} of ${entry.name} does not exist`);
  }
}

if (resources.length < MIN_RESOURCES) {
  refuse(`library has ${resources.length} entries, fewer than MIN_RESOURCES ${MIN_RESOURCES}`);
}

let tag = 'unknown';
let commit = 'unknown';
try {
  commit = git(checkout, ['rev-parse', 'HEAD']);
  tag = git(checkout, ['describe', '--tags', '--exact-match']);
} catch {
  try {
    commit = git(checkout, ['rev-parse', 'HEAD']);
  } catch {
    /* a checkout without git metadata still builds */
  }
}

await mkdir(outDir, { recursive: true });
await writeFile(path.join(outDir, 'resources.json'), `${JSON.stringify(resources)}\n`);
await writeFile(
  path.join(outDir, 'resources.meta.json'),
  `${JSON.stringify(
    {
      ublock_tag: tag,
      ublock_commit: commit,
      built: new Date().toISOString(),
      scriptlets: builtinScriptlets.length,
      redirects: redirectCount,
    },
    null,
    2,
  )}\n`,
);
await writeFile(path.join(outDir, 'LICENSE.txt'), await readFile(path.join(checkout, 'LICENSE.txt')));
console.log(
  `wrote ${resources.length} resources (${builtinScriptlets.length} scriptlets, ${redirectCount} redirects)`,
);
