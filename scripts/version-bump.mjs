// Update every version string in the workspace.
// The root Cargo.toml is the single source of truth: the crates inherit
// [workspace.package] version, and the internal path dependencies carry the
// same version so the crates stay publishable.
// Usage: node scripts/version-bump.mjs 0.2.0
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '..');
const version = process.argv[2];

if (!/^\d+\.\d+\.\d+$/.test(version || '')) {
  console.error('usage: node scripts/version-bump.mjs <major.minor.patch>');
  process.exit(1);
}

// Each entry: file, replacement function. Only the version strings are
// touched - never dependency version requirements.
const files = [
  {
    path: 'Cargo.toml',
    replace: (text) =>
      text
        // [workspace.package] version = "..."
        .replace(/(\[workspace\.package\][\s\S]*?\nversion\s*=\s*)"\d+\.\d+\.\d+"/, `$1"${version}"`)
        // internal path dependencies: aurivo-core = { version = "...", path = ... }
        .replace(/(aurivo-(?:core|dsp|audio-engine)\s*=\s*\{[^}]*?version\s*=\s*)"\d+\.\d+\.\d+"/g, `$1"${version}"`),
  },
  {
    path: 'apps/desktop/src-tauri/tauri.conf.json',
    replace: (text) => text.replace(/"version":\s*"\d+\.\d+\.\d+"/, `"version": "${version}"`),
  },
];

for (const { path: relative, replace } of files) {
  const path = join(root, relative);
  const text = readFileSync(path, 'utf8');
  const updated = replace(text);
  if (updated === text) {
    console.warn(`no version found in ${relative}`);
    continue;
  }
  writeFileSync(path, updated);
  console.log(`updated ${relative}`);
}

console.log(`\nNext steps:\n  1. cargo check --workspace\n  2. update CHANGELOG.md\n  3. git commit -am "chore: release v${version}"\n  4. git tag -a v${version} -m "AURIVO ${version}"`);
