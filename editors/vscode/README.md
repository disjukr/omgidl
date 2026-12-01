# OMG IDL

OMG Interface Definition Language support for VS Code on the desktop and in a browser. Open an `.idl` file to get TextMate highlighting, syntax diagnostics, completions and go to definition. Unsaved edits are included in the analysis.

The nearest ancestor `omgidl.yaml` configures include roots for the entry file and its transitive includes. Discovery starts beside the entry file and stops at the workspace folder.

```yaml
version: v1
modules:
  - path: api
  - path: shared
```

With this configuration, `#include <types.idl>` searches `api` and then `shared`. Quoted includes first search the directory containing the directive. Without a configuration file, the workspace folder is the default include root.
