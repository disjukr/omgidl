import * as vscode from 'vscode';

function assert(condition, message) { if (!condition) throw new Error(message); }

async function waitFor(fn, message) {
  for (let i = 0; i < 80; i++) {
    if (await fn()) return;
    await new Promise(resolve => setTimeout(resolve, 50));
  }
  throw new Error(message);
}

async function checkStandaloneWatcher() {
  const file = vscode.Uri.parse('omgidl-watch-test:/standalone/main.idl');
  const header = vscode.Uri.joinPath(file, '..', 'types.idl');
  const encoder = new TextEncoder();
  const source = '#include "types.idl"\ntypedef Point Shape;';
  const files = new Map([[file.path, source], [header.path, 'struct Point {};']]);
  const changes = new vscode.EventEmitter();
  const readonly = () => { throw vscode.FileSystemError.NoPermissions(); };
  const provider = vscode.workspace.registerFileSystemProvider(file.scheme, {
    onDidChangeFile: changes.event,
    watch: () => vscode.Disposable.from(),
    readFile(uri) {
      if (!files.has(uri.path)) throw vscode.FileSystemError.FileNotFound(uri);
      return encoder.encode(files.get(uri.path));
    },
    stat(uri) {
      const directory = uri.path === '/' || uri.path === '/standalone';
      if (!directory && !files.has(uri.path)) throw vscode.FileSystemError.FileNotFound(uri);
      return { type: directory ? vscode.FileType.Directory : vscode.FileType.File,
        ctime: 0, mtime: 0, size: files.get(uri.path)?.length ?? 0 };
    },
    readDirectory: uri => uri.path === '/' ? [['standalone', vscode.FileType.Directory]] : [
      ['main.idl', vscode.FileType.File], ['types.idl', vscode.FileType.File]],
    writeFile: readonly, createDirectory: readonly, delete: readonly, rename: readonly
  }, { isReadonly: true });
  try {
    assert(!vscode.workspace.getWorkspaceFolder(file), 'Expected an out-of-workspace file');
    const doc = await vscode.workspace.openTextDocument(file);
    const find = () => vscode.commands.executeCommand('vscode.executeDefinitionProvider',
      file, doc.positionAt(source.lastIndexOf('Point') + 1));
    assert((await find()).some(location => location.uri.toString() === header.toString()),
      'A standalone file must resolve adjacent includes');
    files.set(header.path, 'struct Vertex {};');
    changes.fire([{ type: vscode.FileChangeType.Changed, uri: header }]);
    await waitFor(async () => (await find()).length === 0,
      'A changed include outside the workspace must invalidate standalone definitions');
  } finally {
    provider.dispose();
    changes.dispose();
  }
}

export async function run() {
  const folder = vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, 'examples', 'workspace');
  const file = vscode.Uri.joinPath(folder, 'api', 'shapes.idl');
  const target = vscode.Uri.joinPath(folder, 'shared', 'types.idl');
  const doc = await vscode.workspace.openTextDocument(file);
  await vscode.window.showTextDocument(doc);
  assert(doc.languageId === 'omg-idl', 'Expected the .idl language contribution');
  if (vscode.env.uiKind === vscode.UIKind.Web) {
    assert(file.scheme !== 'file', 'Expected a virtual workspace in the web host');
  }
  await vscode.extensions.getExtension('disjukr.vscode-omgidl').activate();
  const offset = doc.getText().indexOf('Point');
  async function definitions() {
    return vscode.commands.executeCommand('vscode.executeDefinitionProvider', file, doc.positionAt(offset + 1));
  }
  for (const column of [10, 15, 17]) {
    const links = await vscode.commands.executeCommand('vscode.executeDefinitionProvider', file, new vscode.Position(0, column));
    assert(links.some(link => link.targetUri?.toString() === target.toString() &&
      link.originSelectionRange && doc.getText(link.originSelectionRange) === '<types.idl>'),
      'The include operand must be a single definition link, including its dot');
  }
  const locations = await definitions();
  const match = locations.find(location => location.uri?.toString() === target.toString());
  assert(match, 'Go to definition must follow <types.idl> through configured module roots');
  const header = await vscode.workspace.openTextDocument(target);
  assert(header.getText(match.range) === 'Point', 'Definition range must select the declared identifier');

  const list = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', file, doc.positionAt(offset));
  assert(list.items.some(item => item.label === 'Point'), 'Qualified completion must include Point');

  const edit = new vscode.WorkspaceEdit();
  edit.replace(target, match.range, 'Vertex');
  assert(await vscode.workspace.applyEdit(edit), 'Expected an in-memory edit to the included document');
  assert((await definitions()).length === 0, 'Definition cache must reflect unsaved edits in an included file');

  const joinContext = new vscode.WorkspaceEdit();
  joinContext.insert(file, new vscode.Position(0, 0),
    '#define HOST_CONTEXT\nmodule ParentTypes { struct Kind {}; };\n');
  joinContext.insert(target, new vscode.Position(0, 0),
    '#ifndef HOST_CONTEXT\n#error standalone header\n#endif\ntypedef ParentTypes::Kind ChildType;\n');
  assert(await vscode.workspace.applyEdit(joinContext), 'Expected unsaved parent and header edits');
  const kindOffset = header.getText().indexOf('Kind');
  const fromHeader = await vscode.commands.executeCommand('vscode.executeDefinitionProvider',
    target, header.positionAt(kindOffset + 1));
  assert(fromHeader.some(loc => loc.uri.toString() === file.toString() && doc.getText(loc.range) === 'Kind'),
    'F12 from an included file must see declarations supplied by its open parent');
  const inHeader = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider',
    target, header.positionAt(kindOffset));
  assert(inHeader.items.some(item => item.label === 'Kind'), 'Header completion must use its parent scope');
  await waitFor(() => !vscode.languages.getDiagnostics(target).some(d => d.message.includes('standalone header')),
    'Standalone diagnostics must not override the active include context');

  const broken = await vscode.workspace.openTextDocument({ language: 'omg-idl', content: 'struct Broken { long ; };\nstruct Later { long n; };\ntypedef Later T;' });
  await vscode.window.showTextDocument(broken);
  await waitFor(() => vscode.languages.getDiagnostics(broken.uri).some(d => d.source === 'omgidl'), 'Expected diagnostics in an unsaved document');
  const afterError = await vscode.commands.executeCommand('vscode.executeDefinitionProvider', broken.uri, new vscode.Position(2, 10));
  assert(afterError.some(location => location.range.start.line === 1), 'A malformed field must preserve later definitions');

  const config = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(folder, 'omgidl.yaml'));
  const invalid = new vscode.WorkspaceEdit();
  invalid.replace(config.uri, new vscode.Range(0, 9, 0, 11), 'v2');
  assert(await vscode.workspace.applyEdit(invalid), 'Expected a config edit');
  await waitFor(() => vscode.languages.getDiagnostics(config.uri).some(d => d.source === 'omgidl'), 'Expected a schema diagnostic for version v2');
  await checkStandaloneWatcher();
  console.log('OMG IDL editor integration passed on ' + vscode.version);
}
