import { parseDocument } from "yaml";
import validate from "./validate.cjs";

function configError(message, range) {
  const error = new Error(message);
  error.range = range ? [range[0], range[1]] : [0, 0];
  return error;
}

/**
 * Decode one omgidl.yaml document. Errors carry a half-open range in UTF-16
 * code units, suitable for TextDocument.positionAt in VS Code.
 * @param {string} text
 * @returns {{ version: "v1", modules: { path: string }[] }}
 */
export function parseConfig(text) {
  const doc = parseDocument(text, { schema: "core", stringKeys: true });
  const problem = doc.errors[0] ?? doc.warnings[0];
  if (problem) throw configError(problem.message, problem.pos);
  if (doc.directives.yaml.version !== "1.2") throw configError("Expected YAML 1.2.");

  let config;
  try {
    config = doc.toJS();
  } catch (error) {
    throw configError(error.message, doc.contents?.range);
  }
  if (validate(config)) return config;

  const { instancePath, schemaPath, keyword, params, message } = validate.errors[0];
  const location = instancePath || "omgidl.yaml";
  const parts = instancePath.split("/").slice(1).map(s => s.replace(/~1/g, "/").replace(/~0/g, "~"));
  let explanation = `${location} ${message}.`;
  if (schemaPath.startsWith("#/$defs/ModulePath/")) {
    explanation = `${location} must be a normalized workspace-relative directory path.`;
  } else if (schemaPath.endsWith("/unevaluatedProperties/not")) {
    explanation = `Unknown configuration property at ${location}.`;
  } else if (keyword === "uniqueItems") {
    explanation = `${location} contains a duplicate module path.`;
    parts.push(Math.max(params.i, params.j), "path");
  }
  const node = doc.getIn(parts, true);
  throw configError(explanation, node?.range ?? doc.contents?.range);
}
