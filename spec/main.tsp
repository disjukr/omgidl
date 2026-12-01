import "@typespec/json-schema";

using TypeSpec.JsonSchema;

namespace OmgIdl;

/** Configuration for one OMG IDL workspace folder. */
@jsonSchema("urn:omgidl:config:v1")
model Workspace {
  /** Selects the configuration format. */
  version: "v1";

  /** Module directories in include search order. */
  @minItems(1)
  @uniqueItems
  modules: Module[];
}

/** An include search root relative to the workspace folder. */
model Module {
  path: ModulePath;
}

/** A literal directory path. Use "." for the workspace directory itself. */
@pattern("^[^/:\\\\\\x00-\\x1f\\x7f]+(/[^/:\\\\\\x00-\\x1f\\x7f]+)*$")
@extension("not", #{ pattern: "(^|/)\\.\\.(/|$)|(^|/)\\./|/\\.$" })
scalar ModulePath extends string;
