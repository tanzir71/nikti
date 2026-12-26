// Private, opt-in desktop build. The native library is supplied by the builder,
// independently of any OCR or speech models a workspace may import.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createReadStream, createWriteStream } from 'node:fs';
import {
  lstat,
  mkdtemp,
  readFile,
  rmdir,
  unlink,
  writeFile,
} from 'node:fs/promises';
import { basename, join, resolve } from 'node:path';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';

const project = fileURLToPath(new URL('../', import.meta.url));
const MiB = 1024 * 1024;

function hostTarget(platform, arch) {
  const cpu = { x64: 'x86_64', arm64: 'aarch64' }[arch];
  if (cpu && platform === 'linux')
    return [cpu + '-unknown-linux-gnu', 'libonnxruntime.so'];
  if (cpu && platform === 'win32')
    return [cpu + '-pc-windows-msvc', 'onnxruntime.dll'];
  if (cpu && platform === 'darwin')
    return ['universal-apple-darwin', 'libonnxruntime.dylib'];
  throw Error('No native CPU runtime target is configured for this host.');
}

async function regularFile(file, limit) {
  const info = await lstat(file);
  if (!info.isFile() || info.size < 1 || info.size > limit) {
    throw Error(
      'Expected a non-empty regular file within the size limit for ' +
        basename(file),
    );
  }
}

function exactKeys(value, keys) {
  return (
    value &&
    typeof value === 'object' &&
    !Array.isArray(value) &&
    Object.keys(value).length === keys.length &&
    keys.every(key => Object.hasOwn(value, key))
  );
}

async function stage(source, dest, limit, expected) {
  await regularFile(source, limit);
  const hash = createHash('sha256');
  let bytes = 0;
  await pipeline(
    createReadStream(source),
    async function* (chunks) {
      for await (const chunk of chunks) {
        bytes += chunk.length;
        if (bytes > limit)
          throw Error('Runtime input exceeded the size limit.');
        hash.update(chunk);
        yield chunk;
      }
    },
    createWriteStream(dest, { flags: 'wx' }),
  );
  if (!bytes || hash.digest('hex') !== expected)
    throw Error('Checksum mismatch for ' + basename(source));
}

// The CLI only ever receives paths within the temporary resource directory.
export async function withRuntime(
  input,
  tauriDir,
  build,
  platform = process.platform,
  arch = process.arch,
) {
  const [target, library] = hostTarget(platform, arch);
  const files = [library, 'LICENSE', 'ThirdPartyNotices.txt'];
  const manifest = join(input, 'runtime.json');
  await regularFile(manifest, 8192);
  const data = JSON.parse(await readFile(manifest, 'utf8'));
  if (
    !exactKeys(data, ['version', 'runtimeVersion', 'target', 'sha256']) ||
    data.version !== 1 ||
    typeof data.runtimeVersion !== 'string' ||
    !/^\d+\.\d+\.\d+$/.test(data.runtimeVersion) ||
    data.target !== target ||
    !exactKeys(data.sha256, files) ||
    files.some(
      file =>
        typeof data.sha256[file] !== 'string' ||
        !/^[a-f0-9]{64}$/.test(data.sha256[file]),
    )
  ) {
    throw Error(
      'Expected a reviewed version 1 runtime manifest for ' +
        target +
        ' with checksums for ' +
        files.join(', '),
    );
  }
  const config = JSON.parse(
    await readFile(join(tauriDir, 'tauri.conf.json'), 'utf8'),
  );
  const resources = { ...config.bundle.resources };
  const staged = await mkdtemp(join(tauriDir, '.local-onnx-'));
  const names = [...files, 'runtime.json'];
  try {
    for (const name of files) {
      await stage(
        join(input, name),
        join(staged, name),
        (name === library ? 512 : 4) * MiB,
        data.sha256[name],
      );
    }
    await writeFile(
      join(staged, 'runtime.json'),
      JSON.stringify(data, null, 2) + '\n',
      { flags: 'wx' },
    );
    for (const name of names) {
      resources[basename(staged) + '/' + name] = 'resources/onnx/' + name;
    }
    return await build({ target, resources, digest: data.sha256[library] });
  } finally {
    for (const name of names) {
      await unlink(join(staged, name)).catch(error => {
        if (error.code !== 'ENOENT') throw error;
      });
    }
    await rmdir(staged);
  }
}

async function main(args) {
  const [input, option] = args;
  if (
    !input ||
    input.startsWith('-') ||
    args.length > 2 ||
    (option !== undefined && option !== '--agent-voice')
  ) {
    throw Error(
      'Usage: pnpm desktop:build:onnx <reviewed-directory> [--agent-voice]',
    );
  }
  const cli = join(project, 'node_modules', '@tauri-apps', 'cli', 'tauri.js');
  await withRuntime(
    resolve(input),
    join(project, 'src-tauri'),
    ({ target, resources, digest }) => {
      const features = option ? 'pp-ocr,agent-voice' : 'pp-ocr';
      const result = spawnSync(
        process.execPath,
        [
          cli,
          'build',
          '--target',
          target,
          '--features',
          features,
          '--config',
          JSON.stringify({ bundle: { resources } }),
        ],
        {
          cwd: project,
          env: { ...process.env, DESKTOP_ORT_SHA256: digest },
          stdio: 'inherit',
        },
      );
      if (result.error) throw result.error;
      process.exitCode = result.status ?? 1;
    },
  );
}

if (
  process.argv[1] &&
  pathToFileURL(resolve(process.argv[1])).href === import.meta.url
) {
  main(process.argv.slice(2)).catch(error => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
