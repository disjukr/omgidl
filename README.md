# omgidl

omgidl provides a Rust language core, JavaScript/WASM bindings, and a VS Code extension for editing OMG IDL 4.2. The desktop and web extension hosts load the same WASM module. [OMG IDL 4.2 specification](https://www.omg.org/spec/IDL/4.2/PDF)

## Build and run

Run these commands from the repository root. mise manages Rust, the WASM target, Node.js, pnpm, and wasm-pack. The pnpm lockfile pins JavaScript dependencies.

```sh
mise trust
mise install
mise run package
```

Install the generated `vscode-omgidl.vsix` using **Extensions: Install from VSIX…** in VS Code. Open the repository root, then open `examples/workspace/api/shapes.idl`. Press F12 on `Common::Point` to jump to its declaration in `shared/types.idl`. Request completions after `Common::` to see the declarations in that module.

| Task | Result |
| --- | --- |
| `mise run wasm` | Build the ES module and WASM binary in `bindings/js/pkg`. |
| `mise run schema` | Generate the JSON Schema and configuration validator from TypeSpec. |
| `mise run build` | Bundle the desktop and web extension in `editors/vscode/dist`. |
| `mise run check` | Check Rust formatting, run Clippy, and verify that generated files match the TypeSpec source. |
| `mise run test` | Run the Rust, JS/WASM, configuration, and TextMate tests. |
| `mise run test:web` | Test the VS Code web extension in Chromium with a virtual workspace. |
| `mise run package:js` | Package the JavaScript bindings and WASM binary in an npm tarball. |

Browse the examples by language feature using the [example index](examples/README.md).

## Publish the VS Code extension

Tag the release commit with `vscode-v<major>.<minor>.<patch>` and push the tag.
For example, to publish extension version `0.1.1`, run:

```sh
git tag vscode-v0.1.1
git push origin vscode-v0.1.1
```

The workflow sets the extension's package version from the tag in the runner's
checkout and runs the tests. It builds one VSIX and publishes it to Visual
Studio Marketplace and Open VSX in separate jobs. Both registries use Trusted
Publishing for repository `disjukr/omgidl` and workflow `publish-vscode.yml`,
with the environment field empty. Register the Open VSX policy under the
`disjukr` namespace for extension `vscode-omgidl`.

## Workspace configuration

Starting beside the entry IDL file, the extension searches upward to the workspace root for the nearest `omgidl.yaml`. The `modules` list sets the include search order. Quoted includes search the including file’s directory first. Angle-bracket includes start with the first module. Without a configuration file, the workspace folder is the default include root. [Version 1 configuration specification](spec/README.md)

```yaml
version: v1
modules:
  - path: api
  - path: shared
```

## Language core and bindings

`omgidl::parse` runs the Logos lexer and recursive-descent parser on preprocessed source. It returns tokens, a syntax tree with child indices, declarations grouped by scope, and diagnostics. The parser resumes at boundaries such as semicolons and closing braces so editor queries can find declarations after an incomplete one. Rust spans are half-open UTF-8 byte ranges.

`omgidl::preprocessor` reads files through a synchronous or asynchronous resolver supplied by the caller. As it evaluates conditionals, expands object-like and function-like macros, and processes includes, it maps offsets back to the original files. The editor uses this map to place diagnostics.

In JavaScript, call `initialize` once to load WASM, then call `analyze`. Editor positions use zero-based lines and UTF-16 columns. The same bindings run in browsers and Node.js.

```js
import { analyze, initialize } from './bindings/js/index.mjs';

await initialize(); // Load the adjacent WASM binary in the browser.
const unit = await analyze({
  file: 'main.idl',
  source: '#include "types.idl"\ntypedef Point Origin;',
  resolveInclude: async (_from, target) => {
    if (target === 'types.idl') {
      return { file: 'types.idl', source: 'struct Point { double x; double y; };' };
    }
  }
});
try {
  console.log(unit.definition('main.idl', { line: 1, character: 9 }));
} finally {
  unit.dispose();
}
```

In Node.js, pass the WASM bytes to `initialize`, for example with `initialize(await readFile(new URL('./bindings/js/pkg/omgidl_wasm_bg.wasm', import.meta.url)))`. Use `parseSyntax(source)` for syntax-only queries. Its spans use UTF-8 byte offsets, just like the Rust API.

## Language support

The parser handles modules, structures, unions, enumerations, typedefs, constants, collections, interfaces and operations, value types, components, template modules, bit types, and annotations. Go to definition and completion search local scopes and inherited declarations within the translation unit formed by active includes. When an open file includes a header, queries inside the header can use the parent translation unit’s scope. The TextMate grammar distinguishes preprocessor directives and line continuations, declarations and members, types, literals, and escapes. The parser recognizes `import`. The preprocessor loads files through `#include`. The preprocessor supports `__FILE__`, `__LINE__`, `#line`, and `#pragma once`.

## License

All project source code, including tests, examples, and build scripts, is available under either the MIT License or the Apache License, Version 2.0, at your option. See [LICENSE](LICENSE) for both license texts. The VS Code extension icon uses [Microsoft’s Fluent UI Emoji MIT license](editors/vscode/assets/fluentui-emoji-LICENSE.txt).
