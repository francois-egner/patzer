#!/usr/bin/env node

const fs = require('fs');
const path = require('path');

/**
 * Compares two version strings (e.g., "1.2.3" vs "1.2.4")
 * Returns: -1 if v1 < v2, 0 if v1 === v2, 1 if v1 > v2
 */
function compareVersions(v1, v2) {
  const parts1 = v1.split('.').map(Number);
  const parts2 = v2.split('.').map(Number);

  for (let i = 0; i < Math.max(parts1.length, parts2.length); i++) {
    const part1 = parts1[i] || 0;
    const part2 = parts2[i] || 0;

    if (part1 < part2) return -1;
    if (part1 > part2) return 1;
  }

  return 0;
}

/**
 * GitHub rejects release bodies over 125,000 characters. The workflow adds the download,
 * compare and changelog-link sections after these notes, so the notes keep a margin.
 */
const DEFAULT_MAX_CHARS = 110000;

/**
 * Keeps whole version blocks, newest first, while they fit in maxChars. Dropped (older)
 * blocks are replaced by one line naming their range; the release body links CHANGELOG.md.
 *
 * @param {string[]} blocks version blocks in CHANGELOG order (newest first)
 * @param {number} maxChars character budget for the joined notes
 * @returns {string} the notes, at most maxChars characters long
 */
function fitBlocks(blocks, maxChars) {
  const kept = [];
  let size = 0;
  for (let i = 0; i < blocks.length; i++) {
    const add = blocks[i].length + (kept.length ? 2 : 0);
    if (size + add > maxChars - 300) {
      const omitted = blocks.slice(i);
      const first = omitted[omitted.length - 1].match(/^##\s+\[([\d.]+)\]/)[1];
      const last = omitted[0].match(/^##\s+\[([\d.]+)\]/)[1];
      kept.push(
        `## Older changes\n\n${omitted.length} older entries (${first} – ${last}) did not fit into the release notes; see CHANGELOG.md.`
      );
      return kept.join('\n\n');
    }
    kept.push(blocks[i]);
    size += add;
  }
  return kept.join('\n\n');
}

/**
 * Parses CHANGELOG.md and returns every version block where
 * lastVersion < version <= currentVersion, verbatim, capped at maxChars.
 */
function parseChangelog(currentVersion, lastVersion, maxChars = DEFAULT_MAX_CHARS) {
  const changelogPath = path.join(__dirname, '../../CHANGELOG.md');

  if (!fs.existsSync(changelogPath)) {
    console.error('CHANGELOG.md not found');
    process.exit(1);
  }

  const content = fs.readFileSync(changelogPath, 'utf-8');
  const blocks = [];
  let current = null;
  let including = false;

  for (const raw of content.split('\n')) {
    const line = raw.replace(/\r$/, '');
    const m = line.match(/^##\s+\[([\d.]+)\]/);

    if (m) {
      const v = m[1];
      const newerThanLast =
        lastVersion === '0.0.0' || compareVersions(v, lastVersion) > 0;
      const currentOrOlder = compareVersions(v, currentVersion) <= 0;
      including = newerThanLast && currentOrOlder;
      current = including ? [] : null;
      if (current) {
        blocks.push(current);
      }
    }

    if (including && current) {
      current.push(line);
    }
  }

  const result = fitBlocks(blocks.map((b) => b.join('\n').trim()), maxChars).trim();
  return (
    result ||
    `## Changes\n\nNo changelog entries found between v${lastVersion} and v${currentVersion}.`
  );
}

const currentVersion = process.argv[2];
const lastVersion = process.argv[3] || '0.0.0';

if (!currentVersion) {
  console.error('Usage: node parse-changelog.js <currentVersion> [lastVersion] [maxChars]');
  process.exit(1);
}

const maxChars = Number(process.argv[4]) || DEFAULT_MAX_CHARS;

console.log(parseChangelog(currentVersion, lastVersion, maxChars));
