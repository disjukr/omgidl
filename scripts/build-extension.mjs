import { build } from 'esbuild';
import { copyFile, mkdir } from 'node:fs/promises';

const out = 'editors/vscode/dist';
await mkdir(out, { recursive: true });
const options = {
  bundle: true, platform: 'browser', format: 'cjs', target: 'es2022', external: ['vscode'],
  // The extension passes bytes from workspace.fs to initialize() on both hosts.
  define: { 'import.meta.url': 'undefined' }
};
await Promise.all([
  build({ ...options, entryPoints: ['editors/vscode/src/extension.mjs'], outfile: out + '/extension.js' }),
  build({ ...options, entryPoints: ['editors/vscode/test/web.mjs'], outfile: out + '/test.js' }),
  copyFile('bindings/js/pkg/omgidl_wasm_bg.wasm', out + '/omgidl_wasm_bg.wasm'),
  copyFile('spec/omgidl.schema.json', out + '/omgidl.schema.json')
]);
