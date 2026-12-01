# omgidl.yaml v1

Starting in the directory of the entry IDL file, search each ancestor up to and including the workspace folder. The first `omgidl.yaml` found applies to the entire translation unit, including nested includes. For a file outside the workspace, search up to the filesystem root. If no configuration is found, use a single module with `path: "."`, relative to the workspace folder or, for a standalone file, the entry file’s directory.

```yaml
version: v1
modules:
  - path: api
  - path: vendor/common
```

## Fields

The configuration must be a single UTF-8 YAML 1.2 document. Decode it using the YAML core schema. The resulting value must satisfy the [JSON Schema](./omgidl.schema.json). Keys within a mapping must be unique.

| Field | Requirement |
| --- | --- |
| `version` | Required string. The current value is `v1`. |
| `modules` | Required array of at least one module. Array order determines include search order. |
| `modules[].path` | Required string. The module directory is relative to the directory containing the configuration file. |

The root and module objects accept only the fields listed above. Module paths are literal strings with `/` as the directory separator. A path of `.` selects the configuration directory itself. Other paths must have no empty, `.`, or `..` segments. Paths must not contain backslashes, colons, or ASCII control characters (U+0000–001F and U+007F). For example, `.internal/types` is valid. Paths such as `./types`, `api//v1`, `api/`, and `../types` are invalid. Each module path string must be unique.

## Include resolution

`#include "path"` searches the including file’s directory first, then each module directory in declaration order. `#include <path>` searches the module directories in declaration order. The first matching file wins. With the configuration above, if both `api/common.idl` and `vendor/common/common.idl` exist, `#include <common.idl>` selects `api/common.idl`. Include paths must be relative and, within a workspace, must resolve inside the workspace folder.

## Updating the specification

Edit the field definitions and constraints in [main.tsp](./main.tsp). Run `mise run schema` to emit JSON Schema from TypeSpec and generate the browser validator from that schema. Run `node spec/build.mjs --check` to verify that the generated files match their source.
