// Build a SHA-256 manifest for release artifacts.
// Usage: node scripts/release-manifest.mjs <artifacts-dir> [output-file]
// The manifest is plain "hex  filename" lines, compatible with `sha256sum -c`.

import { readdir, readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { join, resolve, basename } from 'node:path';

async function main() {
  const [dirArg, outArg] = process.argv.slice(2);
  if (!dirArg) {
    console.error('usage: node scripts/release-manifest.mjs <artifacts-dir> [output-file]');
    process.exitCode = 2;
    return;
  }
  const dir = resolve(dirArg);
  const out = resolve(outArg || join(dir, 'SHA256SUMS.txt'));
  const entries = await readdir(dir, { withFileTypes: true });
  const files = entries
    .filter((entry) => entry.isFile())
    .map((entry) => entry.name)
    .filter((name) => name !== basename(out))
    .sort();

  if (files.length === 0) {
    console.error(`no files found in ${dir}`);
    process.exitCode = 1;
    return;
  }

  const lines = [];
  for (const name of files) {
    const bytes = await readFile(join(dir, name));
    const digest = createHash('sha256').update(bytes).digest('hex');
    lines.push(`${digest}  ${name}`);
  }
  await writeFile(out, lines.join('\n') + '\n', 'utf8');
  console.log(`wrote ${lines.length} checksums to ${out}`);
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
