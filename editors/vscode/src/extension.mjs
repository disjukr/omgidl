import * as vscode from 'vscode';
import { initialize } from '../../../bindings/js/index.mjs';
import { analyzeProject, configuration, isConfig } from './project.mjs';

const { workspace, languages, Uri, CompletionItemKind: Kind } = vscode;
const language = 'omg-idl';
const kinds = {
  keyword: Kind.Keyword, module: Kind.Module, struct: Kind.Struct, union: Kind.Struct,
  interface: Kind.Interface, enum: Kind.Enum, enumerator: Kind.EnumMember, const: Kind.Constant,
  operation: Kind.Method, field: Kind.Field, attribute: Kind.Property, parameter: Kind.Variable,
  typedef: Kind.TypeParameter, templateParameter: Kind.TypeParameter, factory: Kind.Constructor
};

function range({ start, end }) {
  return new vscode.Range(start.line, start.character, end.line, end.character);
}

export function activate(context) {
  const collection = languages.createDiagnosticCollection(language);
  const output = vscode.window.createOutputChannel('OMG IDL');
  const cached = new Map();
  const configs = new Map();
  const outsideWatchers = new Map();
  let ready, timer;

  // A file opened on its own can also be an include fragment whose syntax and
  // names depend on the parent. Retain independent roots, including one entry
  // point for a group of mutually including files.
  function translationRoots() {
    let candidates = [...cached.entries()].filter(([, entry]) => entry.result);
    const selected = [];
    while (candidates.length) {
      const roots = candidates.filter(([file]) =>
        !candidates.some(([other, entry]) => other !== file && entry.result.unit.containsFile(file)));
      if (!roots.length) roots.push(candidates[0]);
      selected.push(...roots.map(([, entry]) => entry.result));
      candidates = candidates.filter(([file]) =>
        !roots.some(([, entry]) => entry.result.unit.containsFile(file)));
    }
    return selected;
  }

  function publish() {
    const grouped = new Map();
    function add(issues) {
      for (const issue of issues) {
        if (!grouped.has(issue.file)) grouped.set(issue.file, new Map());
        const diagnostic = new vscode.Diagnostic(range(issue.range), issue.message, vscode.DiagnosticSeverity.Error);
        diagnostic.source = 'omgidl';
        grouped.get(issue.file).set(JSON.stringify([issue.range, issue.message]), diagnostic);
      }
    }
    for (const issues of configs.values()) add(issues);
    for (const result of translationRoots()) add(result.issues);
    collection.clear();
    collection.set(Array.from(grouped, ([id, ds]) => [Uri.parse(id), [...ds.values()]]));
  }

  function observe(entry, uri) {
    entry.watched.add(uri.toString());
    if (uri.scheme === 'untitled' || workspace.getWorkspaceFolder(uri)) return;
    // Monitor only directories actually read outside the workspace. Opening
    // an IDL file in the home directory must not start a recursive home watch.
    const folder = Uri.joinPath(uri, '..');
    const id = folder.toString();
    if (entry.directories.has(id)) return;
    let shared = outsideWatchers.get(id);
    if (!shared) {
      shared = { watcher: watch(new vscode.RelativePattern(folder, '*')), count: 0 };
      outsideWatchers.set(id, shared);
    }
    shared.count++;
    entry.directories.add(id);
  }

  function get(doc) {
    const file = doc.uri.toString();
    if (cached.has(file)) return cached.get(file).promise;
    const entry = { watched: new Set(), directories: new Set(), controller: new AbortController() };
    observe(entry, doc.uri);
    cached.set(file, entry);
    ready ??= workspace.fs.readFile(Uri.joinPath(context.extensionUri, 'dist', 'omgidl_wasm_bg.wasm'))
      .then(bytes => initialize(bytes)).catch(e => { ready = undefined; throw e; });
    entry.promise = (async () => {
      try {
        await ready;
        entry.controller.signal.throwIfAborted();
        const result = await analyzeProject(doc, uri => observe(entry, uri), entry.controller.signal);
        if (entry.controller.signal.aborted) { result.unit.dispose(); return; }
        entry.result = result;
        publish();
        return result.unit;
      } catch (error) {
        if (entry.controller.signal.aborted) return;
        discard(file);
        throw error;
      }
    })();
    return entry.promise;
  }

  function refresh() {
    for (const doc of workspace.textDocuments) {
      if (doc.languageId === language && !doc.isClosed) {
        get(doc).catch(e => output.appendLine(String(e)));
      }
    }
  }

  function discard(file) {
    const entry = cached.get(file);
    entry.controller.abort();
    entry.result?.unit.dispose();
    for (const id of entry.directories) {
      const shared = outsideWatchers.get(id);
      if (--shared.count === 0) {
        shared.watcher.dispose();
        outsideWatchers.delete(id);
      }
    }
    cached.delete(file);
  }

  function changed(uri) {
    const key = uri?.toString();
    for (const [file, entry] of cached) {
      if (!key || entry.watched.has(key)) discard(file);
    }
    publish();
    clearTimeout(timer);
    timer = setTimeout(refresh, 75);
  }

  function documentChanged(doc) {
    const file = doc.uri.toString();
    if (isConfig(doc.uri)) configs.set(file, configuration(doc.getText(), doc.uri).issues);
    if (doc.languageId === language || configs.has(file) || [...cached.values()].some(e => e.watched.has(file))) {
      changed(doc.uri);
    }
  }

  function fileChanged(uri) {
    const id = uri.toString();
    if ([...cached.values()].some(entry => entry.watched.has(id))) changed(uri);
  }

  function watch(pattern) {
    const watcher = workspace.createFileSystemWatcher(pattern);
    watcher.onDidCreate(fileChanged);
    watcher.onDidChange(fileChanged);
    watcher.onDidDelete(fileChanged);
    return watcher;
  }

  function opened(doc) {
    if (doc.isDirty) return documentChanged(doc);
    if (isConfig(doc.uri)) {
      configs.set(doc.uri.toString(), configuration(doc.getText(), doc.uri).issues);
      publish();
    }
    if (doc.languageId === language) get(doc).catch(e => output.appendLine(String(e)));
  }

  async function queryContexts(doc, token, query) {
    const file = doc.uri.toString();
    const folder = workspace.getWorkspaceFolder(doc.uri)?.uri.toString();
    // Rebuild parent contexts before answering a query immediately after an
    // edit. Reads for the same open document share the in-flight analysis.
    const related = workspace.textDocuments.filter(open => open.languageId === language && !open.isClosed &&
      workspace.getWorkspaceFolder(open.uri)?.uri.toString() === folder);
    await Promise.all(related.map(open => get(open).catch(e => output.appendLine(String(e)))));
    if (token.isCancellationRequested || doc.isClosed) return [];
    return translationRoots().flatMap(({ unit }) => unit.containsFile(file) ? (query(unit, file) ?? []) : []);
  }

  context.subscriptions.push(collection, output, watch('**/*'),
    workspace.onDidOpenTextDocument(opened),
    workspace.onDidChangeTextDocument(e => { if (e.contentChanges.length) documentChanged(e.document); }),
    workspace.onDidCloseTextDocument(doc => {
      configs.delete(doc.uri.toString());
      fileChanged(doc.uri);
      publish();
    }),
    workspace.onDidChangeWorkspaceFolders(() => {
      configs.clear();
      for (const doc of workspace.textDocuments) {
        if (isConfig(doc.uri)) configs.set(doc.uri.toString(), configuration(doc.getText(), doc.uri).issues);
      }
      changed();
    }),
    languages.registerDefinitionProvider(language, {
      async provideDefinition(doc, position, token) {
        const locations = new Map();
        const results = await queryContexts(doc, token, (unit, file) => {
          const target = unit.definition(file, position);
          if (target) return { target, origin: unit.includeOrigin(file, position) };
        });
        for (const { target, origin } of results) {
          const targetUri = Uri.parse(target.file);
          const targetRange = range(target.range);
          locations.set(JSON.stringify([target, origin]), origin
            ? { originSelectionRange: range(origin), targetUri, targetRange, targetSelectionRange: targetRange }
            : new vscode.Location(targetUri, targetRange));
        }
        return [...locations.values()];
      }
    }),
    languages.registerCompletionItemProvider(language, {
      async provideCompletionItems(doc, position, token) {
        const items = new Map();
        const results = await queryContexts(doc, token, (unit, file) => unit.completions(file, position));
        for (const { label, kind } of results) {
          if (!items.has(label)) items.set(label, new vscode.CompletionItem(label, kinds[kind] ?? Kind.Class));
        }
        return [...items.values()];
      }
    }, ':'),
    { dispose() {
      clearTimeout(timer);
      for (const file of cached.keys()) discard(file);
    } }
  );
  for (const doc of workspace.textDocuments) if (isConfig(doc.uri)) opened(doc);
  refresh();
}
