// Prints one version's CHANGELOG.md notes as plain text, for latest.json, which Settings → About
// shows to people on an older version. The app shows them as they are, so Markdown is taken
// out: links keep their text ("See [the guide](…)." goes), and bold, italics and code marks go.
//
//   node .github/scripts/update-notes.mjs 0.2.1
//
// Fails if CHANGELOG.md has no notes under a "## 0.2.1" heading, so a release can't go out
// without them. In GitHub Actions it also sets the step's `text` output to the notes.

import { appendFileSync, readFileSync } from 'node:fs';
import { randomBytes } from 'node:crypto';

const version = (process.argv[2] ?? '').replace(/^v/, '');
const fail = (message) => {
  console.log(`::error file=CHANGELOG.md::${message}`);
  process.exit(1);
};
if (!/^\d+\.\d+\.\d+\S*$/.test(version)) fail(`"${version}" isn't a version number`);

const lines = readFileSync(new URL('../../CHANGELOG.md', import.meta.url), 'utf8').replace(/\r\n?/g, '\n').split('\n');
const start = lines.findIndex((line) => line.startsWith('## ') && line.slice(3).trim().split(/\s/)[0] === version);
if (start === -1) fail(`No "## ${version}" heading. Move the Unreleased notes under one before tagging.`);
const end = lines.findIndex((line, i) => i > start && line.startsWith('## '));
const section = lines.slice(start + 1, end === -1 ? undefined : end);

const plain = section
  .map((line) =>
    line
      .replace(/\s*See \[[^\]]*\]\([^)]*\)\./g, '') // "See [the guide](…)." means nothing without the link
      .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1') // [text](link) → text
      .replace(/\*\*([^*]+)\*\*/g, '$1') // **bold**
      .replace(/(^|[^\w*])[*_]([^*_\s][^*_]*)[*_](?=$|[^\w*])/g, '$1$2') // *italics*, _italics_
      .replace(/`([^`]*)`/g, '$1') // `code`
      .replace(/^\s*[-*] /, '• ')
      .trimEnd(),
  )
  .join('\n')
  .replace(/\n{3,}/g, '\n\n')
  .trim();
if (!plain) fail(`The "## ${version}" heading has no notes under it.`);

if (process.env.GITHUB_OUTPUT) {
  // A delimiter no changelog line can match.
  const delimiter = `NOTES_${randomBytes(16).toString('hex')}`;
  appendFileSync(process.env.GITHUB_OUTPUT, `text<<${delimiter}\n${plain}\n${delimiter}\n`);
}
console.log(plain);
