#!/usr/bin/env node
// Verify that relative links in Markdown files resolve to existing paths.
// Usage: node scripts/check-links.mjs [root]
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';

const root = resolve(process.argv[2] || '.');
const skip = new Set(['.git', 'target', 'node_modules', 'gen']);
const files = [];

function walk(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (skip.has(entry.name)) continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walk(full);
    else if (entry.name.endsWith('.md')) files.push(full);
  }
}

walk(root);

const linkPattern = /\[[^\]]*\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g;
let failures = 0;

for (const file of files) {
  const text = readFileSync(file, 'utf8');
  for (const match of text.matchAll(linkPattern)) {
    const target = match[1];
    if (/^[a-z][a-z0-9+.-]*:/i.test(target) || target.startsWith('#')) continue;
    const pathPart = decodeURIComponent(target.split('#')[0].split('?')[0]);
    if (!pathPart) continue;
    const resolved = resolve(dirname(file), pathPart);
    try {
      statSync(resolved);
    } catch {
      failures += 1;
      console.error(`${relative(root, file)}: missing link target ${target}`);
    }
  }
}

if (failures > 0) {
  console.error(`${failures} broken link(s)`);
  process.exit(1);
}
console.log(`checked ${files.length} Markdown files: all relative links resolve`);
