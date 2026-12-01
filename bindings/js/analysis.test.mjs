import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { initialize, analyze, parseSyntax } from './index.mjs';

await initialize(await readFile(new URL('./pkg/omgidl_wasm_bg.wasm', import.meta.url)));

test('public syntax API exposes byte spans, a tree and diagnostics after recovery', () => {
  const source = '/* UTF-8 ☀☁ */ module M { const long broken = ; struct Good { long n; }; };';
  const parsed = parseSyntax(source);
  assert.ok(parsed.diagnostics.length && parsed.roots.length);
  const good = parsed.symbols.find(s => s.name === 'Good');
  assert.deepEqual(good.scope, ['M']);
  assert.equal(Buffer.from(source).subarray(good.nameSpan.start, good.nameSpan.end).toString(), 'Good');
});

test('expanded transitive includes retain definition locations and UTF-16 columns', async () => {
  const source = '#include "a.idl"\r\n/*🙂☀*/ typedef ::Lib::Thing ShapeData;';
  const header = '/*🙂☀*/ module Lib { struct Thing { long n; }; };';
  const files = { 'a.idl': '#define HEADER <b.idl>\n#include HEADER', 'b.idl': header };
  const requests = [];
  const unit = await analyze({ file: 'main', source, async resolveInclude(from, target, angled) {
    requests.push([from, target, angled]);
    return { file: target, source: files[target] };
  } });
  try {
    assert.deepEqual(requests, [['main', 'a.idl', false], ['a.idl', 'b.idl', true]]);
    assert.deepEqual(unit.diagnostics(), []);
    const line = source.split('\r\n')[1];
    const definition = unit.definition('main', { line: 1, character: line.indexOf('Thing') + 2 });
    assert.deepEqual(definition, { file: 'b.idl', range: {
      start: { line: 0, character: header.indexOf('Thing') }, end: { line: 0, character: header.indexOf('Thing') + 5 }
    } });
    assert.deepEqual(unit.completions('main', { line: 1, character: line.indexOf('Thing') }), [{ label: 'Thing', kind: 'struct' }]);
    assert.equal(unit.definition('main', { line: 0, character: 12 }).file, 'a.idl');
  } finally { unit.dispose(); }
});

test('missing and inactive includes, scoped shadowing and a forward declaration', async () => {
  const source = '#if 0\n#include "off"\n#endif\n#include "missing"\n' +
    'struct Item; struct Item { long f; }; module M { struct Item { short x; }; typedef Item InnerItem; typedef ::Item Global; };';
  const requests = [];
  const unit = await analyze({ file: 'main', source, resolveInclude(_from, target) { requests.push(target); } });
  try {
    const line = source.split('\n').at(-1);
    assert.deepEqual(requests, ['missing']);
    assert.equal(unit.diagnostics().length, 1);
    const locate = query => unit.definition('main', { line: 4, character: line.indexOf(query) + 1 }).range.start.character;
    assert.equal(locate('Item InnerItem'), line.indexOf('Item { short'));
    assert.equal(locate('Item Global'), line.indexOf('Item { long'));
  } finally { unit.dispose(); }
});

test('headers affect following conditionals before the resolver sees another request', async () => {
  const source = '#include "features.idl"\n#ifndef FEATURE\n#include "unneeded.idl"\n#endif';
  const unit = await analyze({ file: 'main', source, async resolveInclude(_from, target) {
    assert.equal(target, 'features.idl');
    return { file: target, source: '#define FEATURE 1' };
  } });
  try {
    assert.deepEqual(unit.diagnostics(), []);
    assert.equal(unit.containsFile('features.idl'), true);
    assert.equal(unit.containsFile('unneeded.idl'), false);
  } finally { unit.dispose(); }

  await assert.rejects(analyze({ file: 'main', source, resolveInclude() { throw new Error('I/O failure'); } }), /I\/O failure/);
});
