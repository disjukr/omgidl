import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import test from "node:test";
import onig from "vscode-oniguruma";
import textmate from "vscode-textmate";

const require = createRequire(import.meta.url);
await onig.loadWASM(await readFile(require.resolve("vscode-oniguruma/release/onig.wasm")));
const source = await readFile(new URL("./omg-idl.tmLanguage.json", import.meta.url), "utf8");
const registry = new textmate.Registry({
  onigLib: Promise.resolve({
    createOnigScanner: patterns => new onig.OnigScanner(patterns),
    createOnigString: text => new onig.OnigString(text),
  }),
  loadGrammar: async name => name === "source.omg-idl" ? JSON.parse(source) : null,
});
const grammar = await registry.loadGrammar("source.omg-idl");

function tokens(lines) {
  let state = textmate.INITIAL;
  return lines.map(line => {
    const result = grammar.tokenizeLine(line, state);
    state = result.ruleStack;
    return result.tokens.map(t => ({
      text: line.slice(t.startIndex, t.endIndex),
      scopes: t.scopes,
    }));
  });
}

function has(line, text, expected) {
  assert.ok(line.some(t => t.text === text && t.scopes.includes(expected + ".omg-idl")),
    `Expected ${JSON.stringify(text)} to have scope ${expected} in ${JSON.stringify(line)}`);
}

test("type names, operations and typedefs in nested type expressions", () => {
  const [mod, split, type, alias, op, attribute, mask, annotation] = tokens([
    "module World {",
    "  struct /* new type */",
    "    _struct {};",
    "  typedef map<World::Key, sequence<uint16>> Names, Other[2];",
    "  void get(in Names names, out uint64 count) raises (Error);",
    "  readonly attribute string title;",
    "  bitmask Colors { red, green };",
    "  @annotation Unit { string name; }; @::World::Unit(\"m\")",
  ]);
  has(mod, "World", "entity.name.namespace");
  has(split, " new type ", "comment.block");
  has(type, "_struct", "entity.name.type");
  has(alias, "World", "entity.name.namespace");
  has(alias, "::", "punctuation.accessor.scope-resolution");
  has(alias, "uint16", "storage.type.primitive");
  has(alias, "Names", "entity.name.type.alias");
  has(alias, "Other", "entity.name.type.alias");
  has(op, "get", "entity.name.function");
  has(op, "names", "variable.parameter");
  has(op, "count", "variable.parameter");
  has(attribute, "title", "variable.other.property");
  has(mask, "red", "variable.other.enummember");
  has(annotation, "Unit", "entity.name.type.annotation");
  has(annotation, "::World::Unit", "entity.name.function.annotation");
});

test("strings, character escapes, comments and IDL numeric forms", () => {
  const [line, chars, nums, recovery, resumed] = tokens([
    String.raw`const wstring S = L"// /* \u03bb" "tail"; // real comment`,
    String.raw`const wchar W = L'\x20'; const char C = '\q';`,
    "const fixed<4,2> R = .50D + 007 * 0xAF - 3.1e-2 / 2;",
    "const string S = \"unterminated",
    "struct Recovered {};",
  ]);
  has(line, "S", "variable.other.constant");
  has(line, "L", "storage.type.string.encoding");
  has(line, "// /* ", "string.quoted.double");
  has(line, "\\u03bb", "constant.character.escape");
  has(line, "//", "punctuation.definition.comment");
  has(chars, "\\x20", "constant.character.escape");
  has(chars, "\\q", "invalid.illegal.escape");
  has(nums, ".50D", "constant.numeric.fixed");
  has(nums, "007", "constant.numeric.octal");
  has(nums, "0xAF", "constant.numeric.hex");
  has(nums, "3.1e-2", "constant.numeric.float");
  has(recovery, "unterminated", "string.quoted.double");
  has(resumed, "Recovered", "entity.name.type");
});

test("directive scopes span continuations and end before the next declaration", () => {
  const [include, quote, define, continuation, cond, code] = tokens([
    "  # include <vendor/base.idl>",
    '#include "nearby.idl"',
    "#define JOIN(A,B) A ## B " + "\\",
    "  + 0x10",
    "#if defined(JOIN) && 1",
    "module Next {};",
  ]);
  has(include, "include", "keyword.control.directive");
  has(include, "vendor/base.idl", "string.quoted.other.lt-gt.include");
  has(quote, "nearby.idl", "string.quoted.double.include");
  has(define, "JOIN", "entity.name.function.preprocessor");
  has(define, "A", "variable.parameter.preprocessor");
  has(define, "##", "keyword.operator.preprocessor");
  has(continuation, "0x10", "meta.preprocessor.macro");
  has(cond, "defined", "keyword.operator.preprocessor");
  has(cond, "&&", "keyword.operator.preprocessor");
  has(code, "Next", "entity.name.namespace");
  assert.ok(code.every(t => !t.scopes.some(s => s.startsWith("meta.preprocessor"))));
});

test("split enum declarations and record fields retain their declaration scopes", () => {
  const [header, members, , fields, after] = tokens([
    "enum Choice",
    "{ @value(1) Alpha, Beta };",
    "struct Report : Base",
    "{ sequence<Choice> values; long code, backup[2]; };",
    "typedef struct Inline { long field; } Alias;",
  ]);
  has(header, "Choice", "entity.name.type.enum");
  has(members, "Alpha", "variable.other.enummember");
  has(members, "Beta", "variable.other.enummember");
  for (const name of ["values", "code", "backup"]) has(fields, name, "variable.other.property");
  has(after, "Inline", "entity.name.type");
  has(after, "field", "variable.other.property");
  has(after, "Alias", "entity.name.type.alias");
});
