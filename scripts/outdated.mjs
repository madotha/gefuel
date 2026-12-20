// Part of `./dev outdated` (runs in the Node.js container, from the repository root as /work).
// Lists newer versions of the base images and GitHub actions that the repository pins. Read-only:
// it only asks Docker Hub and the GitHub API and prints; it never edits a file. Best effort: a
// source that cannot be reached is reported and skipped. No dependencies (Node.js built-ins only).
import { readFileSync, readdirSync, statSync, existsSync } from 'node:fs';
import { join } from 'node:path';

const COOLDOWN_DAYS = 7;
const root = process.argv[2] ?? '.';
const DAY = 86_400_000;

// Files that can pin images or actions.
function walk(dir, out = []) {
	for (const name of readdirSync(dir)) {
		if (['.git', 'node_modules', 'target', 'build', '.svelte-kit'].includes(name)) continue;
		const path = join(dir, name);
		if (statSync(path).isDirectory()) walk(path, out);
		else out.push(path);
	}
	return out;
}
const files = walk(root).filter(
	(f) => /(^|\/)(dev|Dockerfile|[^/]*\.Dockerfile|compose[^/]*\.ya?ml|[^/]*\.sh)$/.test(f) || /\.github\/workflows\/[^/]*\.ya?ml$/.test(f)
);

const imageRe = /([a-z0-9][a-z0-9._/-]*):([0-9][A-Za-z0-9._-]*)@sha256:[0-9a-f]{64}/g;
const actionRe = /uses:\s*([A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+)(?:\/[^@\s]*)?@[0-9a-f]{40}\s*#\s*(v?[0-9][0-9A-Za-z.]*)/g;
const images = new Map(); // "name:tag" -> files
const actions = new Map(); // "owner/repo@version" -> files
for (const f of files) {
	const text = readFileSync(f, 'utf8');
	for (const m of text.matchAll(imageRe)) {
		const key = `${m[1]}:${m[2]}`;
		images.set(key, [...(images.get(key) ?? []), f]);
	}
	for (const m of text.matchAll(actionRe)) {
		const key = `${m[1]}@${m[2]}`;
		actions.set(key, [...(actions.get(key) ?? []), f]);
	}
}

async function getJson(url) {
	const res = await fetch(url, { headers: { 'user-agent': 'gefuel-dev-outdated', accept: 'application/json' } });
	if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
	return res.json();
}

const parts = (v) => v.replace(/^v/, '').split('.').map((n) => parseInt(n, 10));
function compare(a, b) {
	const x = parts(a), y = parts(b);
	for (let i = 0; i < Math.max(x.length, y.length); i++) {
		const d = (x[i] ?? 0) - (y[i] ?? 0);
		if (d !== 0) return d;
	}
	return 0;
}
const age = (iso) => Math.floor((Date.now() - Date.parse(iso)) / DAY);

// Prints "pinned -> proposed", and a younger newest version separately (cooldown).
function report(label, pinned, candidates, suffix = '') {
	// candidates: [{ version, date }] newer than pinned, any order
	candidates.sort((a, b) => compare(b.version, a.version));
	if (candidates.length === 0) return console.log(`  ok       ${label} ${pinned}${suffix}`);
	const proposed = candidates.find((c) => age(c.date) >= COOLDOWN_DAYS);
	const young = candidates.filter((c) => age(c.date) < COOLDOWN_DAYS);
	if (proposed) console.log(`  update   ${label} ${pinned}${suffix} -> ${proposed.version}${suffix} (${age(proposed.date)} days old)`);
	else console.log(`  ok       ${label} ${pinned}${suffix} (newer versions are younger than ${COOLDOWN_DAYS} days)`);
	for (const c of young) console.log(`  too new  ${label} ${c.version}${suffix} (${age(c.date)} days old, not proposed yet)`);
}

console.log('Base images (same variant, newest tags of the same kind; major upgrades are shown too):');
for (const key of [...images.keys()].sort()) {
	const [name, tag] = [key.slice(0, key.lastIndexOf(':')), key.slice(key.lastIndexOf(':') + 1)];
	const m = /^([0-9]+(?:\.[0-9]+)*)(.*)$/.exec(tag);
	const first = name.split('/')[0];
	if (!m || (first.includes('.') && first !== 'docker.io')) {
		console.log(`  skipped  ${key} (not on Docker Hub or unusual tag; check by hand)`);
		continue;
	}
	const [, version, suffix] = m;
	const dots = version.split('.').length;
	const repo = name.includes('/') ? name : `library/${name}`;
	try {
		const found = [];
		let url = `https://hub.docker.com/v2/repositories/${repo}/tags?page_size=100&ordering=last_updated${suffix ? `&name=${encodeURIComponent(suffix)}` : ''}`;
		for (let page = 0; page < 5 && url; page++) {
			const body = await getJson(url);
			for (const t of body.results) {
				const tm = /^([0-9]+(?:\.[0-9]+)*)(.*)$/.exec(t.name);
				if (tm && tm[2] === suffix && tm[1].split('.').length === dots && compare(tm[1], version) > 0)
					found.push({ version: tm[1], date: t.tag_last_pushed ?? t.last_updated });
			}
			url = body.next;
		}
		const same = found.filter((c) => c.version.split('.')[0] === version.split('.')[0]);
		const other = found.filter((c) => c.version.split('.')[0] !== version.split('.')[0]);
		report(name, version, same, suffix);
		for (const c of other.sort((a, b) => compare(b.version, a.version)).slice(0, 1))
			console.log(`  major    ${name} ${c.version}${suffix} exists (a major upgrade, decide on purpose)`);
	} catch (e) {
		console.log(`  skipped  ${key} (${e.message})`);
	}
}

console.log('\nGitHub actions (pinned by SHA; newest release of each):');
for (const key of [...actions.keys()].sort()) {
	const [repo, version] = key.split('@');
	try {
		const rel = await getJson(`https://api.github.com/repos/${repo}/releases/latest`);
		const latest = rel.tag_name;
		if (compare(latest, version) > 0) report(repo, version, [{ version: latest, date: rel.published_at }]);
		else console.log(`  ok       ${repo} ${version}`);
	} catch (e) {
		console.log(`  skipped  ${repo} ${version} (${e.message})`);
	}
}
console.log(
	`\nCooldown: only versions at least ${COOLDOWN_DAYS} days old are proposed. Read-only; nothing was changed.\n` +
		'Pin updated actions and images by SHA or digest, apply them on a local branch and run ./dev ci.'
);
