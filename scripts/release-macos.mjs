import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdir, mkdtemp, readFile, rm, stat, symlink, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import path from 'node:path';
import { verifyUpdaterSignature } from './verify-updater.mjs';

if (process.platform !== 'darwin') throw Error('Run on macOS');
const json = async file => JSON.parse(await readFile(file, 'utf8'));
const { version, notes } = await json('src/release.json');
const { plugins: { updater } } = await json('src-tauri/tauri.macos.conf.json');
const cargo = await readFile('src-tauri/Cargo.toml', 'utf8');
if (!/^\d+\.\d+\.\d+$/.test(version) || !notes.trim() ||
    (await json('package.json')).version !== version || (await json('src-tauri/tauri.conf.json')).version !== version ||
    !cargo.includes(`name = "codex-guard"\nversion = "${version}"`)) throw Error('Check release versions and notes');
const keyFile = process.env.GUARD_MACOS_SIGNING_KEY || path.join(homedir(), '.tauri/codex-guard-macos.key');
const keyInfo = await stat(keyFile);
if (!keyInfo.isFile() || (keyInfo.mode & 0o077)) throw Error('Updater private key must be owner-only');
const tag = `v${version}-macos`;
const output = path.resolve('release-artifacts', tag);
const artifact = name => path.join(output, name);
const cli = 'node_modules/@tauri-apps/cli/tauri.js';
const stem = `Codex-Guard-${version}-macos-arm64`;
const archive = stem + '.app.tar.gz';
const zip = stem + '.zip';
const dmg = stem + '.dmg';
const bundle = path.resolve('src-tauri/target/aarch64-apple-darwin/release/bundle/macos');
const app = 'Codex Guard.app';
const env = { ...process.env, COPYFILE_DISABLE: '1' };
function run(command, args, options = {}) {
  const result = spawnSync(command, args, { env, stdio: 'inherit', ...options });
  if (result.status !== 0) throw Error(`Command failed: ${command} (status ${result.status})`);
}
await mkdir('release-artifacts', { recursive: true });
await mkdir(output); // Never replace a previous set of release files.
run(process.execPath, [cli, 'build', '--ci', '--target', 'aarch64-apple-darwin', '--bundles', 'app'], {
  env: { ...env, RUSTFLAGS: `${env.RUSTFLAGS || ''} --remap-path-prefix=${homedir()}=/build`.trim() },
});
const executable = path.join(bundle, app, 'Contents/MacOS/codex-guard');
if ((await readFile(executable)).includes(Buffer.from(homedir() + '/'))) throw Error('Unmapped home directory in app');
run('/usr/bin/codesign', ['--verify', '--deep', '--strict', path.join(bundle, app)]);
run('/usr/bin/ditto', ['-c', '-k', '--keepParent', '--norsrc', '--noextattr', '--noacl', path.join(bundle, app), artifact(zip)]);
// Dragging via Finder gives downloaded apps a stable installation location.
const stage = await mkdtemp(path.join(tmpdir(), 'guard-dmg-'));
try {
  run('/usr/bin/ditto', ['--norsrc', '--noextattr', '--noacl', path.join(bundle, app), path.join(stage, app)]);
  run('/usr/bin/codesign', ['--verify', '--deep', '--strict', path.join(stage, app)]);
  await symlink('/Applications', path.join(stage, 'Applications'));
  run('/usr/bin/hdiutil', ['create', '-quiet', '-volname', 'Codex Guard', '-srcfolder', stage,
    '-fs', 'HFS+', '-format', 'UDZO', artifact(dmg)]);
  run('/usr/bin/hdiutil', ['verify', '-quiet', artifact(dmg)]);
} finally {
  await rm(stage, { recursive: true, force: true });
}
run('/usr/bin/tar', ['--uid', '0', '--gid', '0', '--uname', 'root', '--gname', 'wheel',
  '--no-xattrs', '--no-acls', '--no-mac-metadata', '-czf', artifact(archive), '-C', bundle, app]);
// Sign the exact archive the Mac plugin will verify and extract. Only the signer needs the key.
run(process.execPath, [cli, 'signer', 'sign', '-f', keyFile, artifact(archive)], {
  env: { ...env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.GUARD_MACOS_SIGNING_PASSWORD ?? '' },
  timeout: 30000, stdio: 'ignore',
});
const signature = (await readFile(artifact(archive + '.sig'), 'utf8')).trim();
verifyUpdaterSignature(await readFile(artifact(archive)), signature, updater.pubkey);
const url = `https://github.com/Hessel2333/codex-guard/releases/download/${tag}/${archive}`;
const feed = { version, notes, pub_date: new Date().toISOString(), platforms: { 'darwin-aarch64': { url, signature } } };
await writeFile(artifact('macos.json'), JSON.stringify(feed, null, 2) + '\n');
const sums = [];
for (const name of [dmg, zip, archive, archive + '.sig', 'macos.json']) {
  sums.push(createHash('sha256').update(await readFile(artifact(name))).digest('hex') + '  ' + name);
}
await writeFile(artifact('SHA256SUMS.txt'), sums.join('\n') + '\n');
console.log('Signed and verified Mac release in', output);
