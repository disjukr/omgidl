import assert from "node:assert/strict";
import test from "node:test";
import { parseConfig } from "./config.mjs";

function workspace(paths) {
  return JSON.stringify({ version: "v1", modules: paths.map(path => ({ path })) });
}

test("preserves declared order and treats paths as literals", () => {
  const paths = [".", "idl/v1", ".internal", "vendor/[draft]", "회사/IDL"];
  assert.deepEqual(parseConfig(workspace(paths)).modules.map(m => m.path), paths);
  assert.deepEqual(parseConfig("# two module roots\nversion: v1\nmodules:\n  - path: api\n  - path: types\n"),
    { version: "v1", modules: [{ path: "api" }, { path: "types" }] });
});

test("accepts only normalized workspace-relative paths and highlights the scalar", () => {
  for (const path of ["", "..", "./", "/etc", "a/.", "./a", "a/./b", "../include",
    "a/../b", "a/..", "a/", "a//b", "c:/idl", "c:\\idl", "a\\b", "a\0b", "x\ny"]) {
    const text = workspace(["한글", path]);
    assert.throws(() => parseConfig(text), e => {
      assert.match(e.message, /modules\/1\/path must be a normalized/);
      assert.equal(text.slice(...e.range), JSON.stringify(path));
      return true;
    });
  }
});

test("versioned model is closed and reports duplicate directories at the second path", () => {
  const duplicate = "version: v1\nmodules:\n  - path: api\n  - path: api\n";
  assert.throws(() => parseConfig(duplicate), e => {
    assert.match(e.message, /duplicate/);
    assert.equal(e.range[0], duplicate.lastIndexOf("api"));
    return true;
  });
  for (const text of [
    "", "version: v2\nmodules: [{path: .}]", "modules: [{path: .}]", "version: v1",
    workspace([]), workspace([true]), workspace([null]), "version: v1\nmodules: [{}]",
    "version: v1\nextra: true\nmodules: [{path: .}]", "version: v1\nmodules: [{path: ., typo: yes}]",
    "version: v1\nversion: v1\nmodules: [{path: .}]", workspace(["ok"]) + "\n---\nnull",
    "%YAML 1.1\n---\nversion: v1\nmodules: [{path: .}]",
  ]) assert.throws(() => parseConfig(text));
});
