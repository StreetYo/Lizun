// Updates site/widgets/catalog.json, the list behind Settings > Library.
//
//   node scripts/widget-catalog.mjs                          take the newest commit of every widget
//   node scripts/widget-catalog.mjs --add owner/repo         add a widget
//   node scripts/widget-catalog.mjs --add owner/repo/folder  add a widget kept in a folder
//
// Each widget is pinned to a commit, and Lizun installs exactly that commit: what reaches the
// users is what was looked at when this file changed. So read the changes behind the links the
// script prints before committing the file. Installed copies then update by themselves, unless
// the new version asks for more access.
import { execFile } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { promisify } from 'node:util';

const run = promisify(execFile);
const root = new URL('../', import.meta.url);
const file = new URL('site/widgets/catalog.json', root);
const catalog = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : { format: 1, widgets: [] };

const add = process.argv.indexOf('--add');
const added = [];
if (add > 0) {
  const [owner, repo, ...folder] = (process.argv[add + 1] ?? '').split('/');
  if (!owner || !repo) throw new Error('usage: --add owner/repo[/folder]');
  const entry = { repository: `${owner}/${repo}`, ...(folder.length && { folder: folder.join('/') }) };
  const same = (other) => other.repository.toLowerCase() === entry.repository.toLowerCase() && other.folder === entry.folder;
  if (catalog.widgets.some(same)) throw new Error('already in the catalog');
  added.push(entry);
}

async function refresh(entry) {
  const link = `https://github.com/${entry.repository}`;
  const { stdout } = await run('git', ['ls-remote', link, 'HEAD'], { env: { ...process.env, GIT_TERMINAL_PROMPT: '0' } });
  const commit = stdout.split(/\s/)[0];
  if (!/^[0-9a-f]{40}$/.test(commit)) throw new Error(`${entry.repository}: no commit found`);
  if (commit === entry.commit) return entry;
  const path = [entry.repository, commit, entry.folder, 'manifest.json'].filter(Boolean).join('/');
  const response = await fetch(`https://raw.githubusercontent.com/${path}`);
  if (!response.ok) throw new Error(`${entry.repository}: manifest.json answered HTTP ${response.status}`);
  const manifest = await response.json();
  const picture = `media/w-${manifest.id.split('.').pop()}.jpg`;
  const versions = entry.manifest ? `${entry.manifest.version} -> ${manifest.version}` : manifest.version;
  console.log(`${manifest.name} ${versions}: ${entry.commit ? `${link}/compare/${entry.commit}...${commit}` : `${link}/tree/${commit}`}`);
  if (entry.manifest && entry.manifest.version === manifest.version) {
    console.log('  the version is the same, so installed copies will not update');
  }
  return {
    repository: entry.repository,
    ...(entry.folder && { folder: entry.folder }),
    commit,
    ...(existsSync(new URL(`site/${picture}`, root)) && { picture }),
    manifest,
  };
}

const widgets = await Promise.all([...catalog.widgets, ...added].map(refresh));
widgets.sort((a, b) => a.manifest.name.localeCompare(b.manifest.name, 'en'));
writeFileSync(file, `${JSON.stringify({ format: 1, widgets }, null, 2)}\n`);
console.log(`${widgets.length} widgets in the catalog`);
