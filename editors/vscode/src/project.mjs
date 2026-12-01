import * as vscode from 'vscode';
import { analyze } from '../../../bindings/js/index.mjs';
import { parseConfig } from '../../../spec/config.mjs';

const { Uri, workspace } = vscode;
const decoder = new TextDecoder();
const defaultModules = [{ path: '.' }];

async function readText(uri) {
  const id = uri.toString();
  const open = workspace.textDocuments.find(doc => doc.uri.toString() === id);
  if (open) return open.getText();
  try {
    return decoder.decode(await workspace.fs.readFile(uri));
  } catch (e) {
    if (['FileNotFound', 'FileIsADirectory', 'FileNotADirectory'].includes(e.code)) return undefined;
    throw e;
  }
}

export function isConfig(uri) {
  return uri.path.endsWith('/omgidl.yaml');
}

function positionAt(text, offset) {
  const lines = text.slice(0, offset).split(/\r\n|\r|\n/);
  return { line: lines.length - 1, character: lines.at(-1).length };
}

export function configuration(text, uri) {
  try {
    return { modules: parseConfig(text).modules, issues: [] };
  } catch (e) {
    const [start, end] = e.range ?? [0, 0];
    return { modules: [], issues: [{
      file: uri.toString(), message: e.message,
      range: { start: positionAt(text, start), end: positionAt(text, end) }
    }] };
  }
}

export async function analyzeProject(doc, observe, signal) {
  const folder = workspace.getWorkspaceFolder(doc.uri);
  const root = folder?.uri ?? Uri.joinPath(doc.uri, '..');
  let configDir = root;
  let config = { modules: defaultModules, issues: [] };
  const readCache = new Map();
  function read(uri) {
    const id = uri.toString();
    observe(uri);
    if (!readCache.has(id)) readCache.set(id, readText(uri));
    return readCache.get(id);
  }
  if (!doc.isUntitled && (folder || workspace.fs.isWritableFileSystem(doc.uri.scheme) !== undefined)) {
    let dir = Uri.joinPath(doc.uri, '..');
    for (;;) {
      signal.throwIfAborted();
      const candidate = Uri.joinPath(dir, 'omgidl.yaml');
      const text = await read(candidate);
      if (text !== undefined) {
        configDir = dir;
        config = configuration(text, candidate);
        break;
      }
      const parent = Uri.joinPath(dir, '..');
      if (dir.path === folder?.uri.path || parent.path === dir.path || /^\/[A-Za-z]:\/?$/.test(dir.path)) break;
      dir = parent;
    }
  }
  const { modules, issues } = config;
  const roots = modules.map(module => Uri.joinPath(configDir, module.path));
  const boundary = folder?.uri ?? configDir;
  async function resolveInclude(from, target, angled) {
    if (doc.isUntitled || !target || /^(?:\/|[A-Za-z]:)|[\\\x00]/.test(target)) return;
    const bases = angled ? roots : [Uri.joinPath(Uri.parse(from), '..'), ...roots];
    for (const base of bases) {
      const uri = Uri.joinPath(base, target);
      const prefix = boundary.path.endsWith('/') ? boundary.path : boundary.path + '/';
      if (!uri.path.startsWith(prefix)) continue;
      signal.throwIfAborted();
      const source = await read(uri);
      if (source !== undefined) return { file: uri.toString(), source };
    }
  }
  const unit = await analyze({ file: doc.uri.toString(), source: doc.getText(), resolveInclude, signal });
  return { unit, issues: issues.concat(unit.diagnostics()) };
}
