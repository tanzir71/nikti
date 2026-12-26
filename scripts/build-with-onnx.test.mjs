import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import {
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  rmdir,
  unlink,
  writeFile,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { withRuntime } from './build-with-onnx.mjs';

const starter = 'resources/saudi-starter-v2.zip';
const dll = 'onnxruntime.dll';

async function fixture(t) {
  const parent = await mkdtemp(join(tmpdir(), 'runtime-test-'));
  const input = join(parent, 'reviewed binary');
  const root = join(parent, 'desktop');
  await mkdir(input);
  await mkdir(root);
  const config = { bundle: { resources: { [starter]: starter } } };
  await writeFile(join(root, 'tauri.conf.json'), JSON.stringify(config));
  const sha256 = {};
  for (const name of [dll, 'LICENSE', 'ThirdPartyNotices.txt']) {
    await writeFile(join(input, name), name);
    sha256[name] = createHash('sha256').update(name).digest('hex');
  }
  const data = {
    version: 1,
    runtimeVersion: '1.2.3',
    target: 'x86_64-pc-windows-msvc',
    sha256,
  };
  await writeFile(join(input, 'runtime.json'), JSON.stringify(data));
  await writeFile(join(input, 'unrelated.txt'), 'unrelated');
  t.after(async () => {
    for (const dir of [input, root]) {
      for (const file of await readdir(dir)) await unlink(join(dir, file));
      await rmdir(dir);
    }
    await rmdir(parent);
  });
  const build = callback => withRuntime(input, root, callback, 'win32', 'x64');
  return { root, input, data, build };
}

test('keeps starter data, stages the exact reviewed files and cleans up on build failure', async t => {
  const { root, input, data, build } = await fixture(t);
  let called = false;
  await assert.rejects(
    build(async ({ target, digest, resources }) => {
      called = true;
      assert.equal(target, data.target);
      assert.equal(digest, data.sha256[dll]);
      assert.equal(resources[starter], starter);
      assert.equal(Object.keys(resources).length, 5);
      for (const name of [
        dll,
        'LICENSE',
        'ThirdPartyNotices.txt',
        'runtime.json',
      ]) {
        const source = Object.keys(resources).find(
          key => resources[key] === 'resources/onnx/' + name,
        );
        assert.match(source, /^\.local-onnx-[a-z0-9]+\//i);
        const contents = await readFile(join(root, source), 'utf8');
        if (name === 'runtime.json')
          assert.deepEqual(JSON.parse(contents), data);
        else assert.equal(contents, name);
      }
      throw Error('cancelled build');
    }),
    /cancelled build/,
  );
  assert.equal(called, true);
  assert.deepEqual(await readdir(root), ['tauri.conf.json']);
  assert.equal(await readFile(join(input, dll), 'utf8'), dll);
});

test('invalid target, missing licence and changed library cannot start a build', async t => {
  const { root, input, data, build } = await fixture(t);
  const never = () => assert.fail('unexpected build');
  await assert.rejects(
    withRuntime(input, root, never, 'win32', 'arm64'),
    /manifest/,
  );
  await writeFile(
    join(input, 'runtime.json'),
    JSON.stringify({ ...data, other: 'unexpected' }),
  );
  await assert.rejects(build(never), /manifest/);
  await writeFile(join(input, 'runtime.json'), JSON.stringify(data));
  await unlink(join(input, 'LICENSE'));
  await assert.rejects(build(never), { code: 'ENOENT' });
  await writeFile(join(input, 'LICENSE'), 'LICENSE');
  await writeFile(join(input, dll), 'changed');
  await assert.rejects(build(never), /Checksum mismatch/);
  assert.deepEqual(await readdir(root), ['tauri.conf.json']);
});
