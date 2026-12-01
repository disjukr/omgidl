# omgidl

JavaScript bindings for the Rust OMG IDL parser and editor queries. Run `mise run package:js` in the workspace to build the installable tarball.

```js
import { readFile } from 'node:fs/promises';
import { analyze, initialize } from 'omgidl';

await initialize(await readFile(new URL(import.meta.resolve('omgidl/wasm'))));
const unit = await analyze({ file: 'main.idl', source: 'struct Point { long x; };' });
try {
  console.log(unit.completions('main.idl', { line: 0, character: 0 }));
} finally {
  unit.dispose();
}
```

For HTTP-served browser modules, `await initialize()` loads the WASM adjacent to the generated ES module. A bundler or virtual filesystem can supply WASM bytes directly.

Pass `resolveInclude(from, target, angled)` to supply includes. Return `{ file, source }`, or `undefined` for a missing file. Resolution may be asynchronous. Use a stable ID for each file. Diagnostics and definitions carry the original file ID and a zero-based UTF-16 range. For syntax-only use, `parseSyntax(source)` returns tokens, syntax nodes, declarations and diagnostics with UTF-8 byte spans.
