import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { compile, logDiagnostics, NodeHost } from "@typespec/compiler";
import Ajv2020 from "ajv/dist/2020.js";
import standaloneCode from "ajv/dist/standalone/index.js";

const spec = new URL("./", import.meta.url);
const temp = await mkdtemp(join(tmpdir(), "omgidl-schema-"));
const lib = "@typespec/json-schema";
const check = process.argv.includes("--check");

async function output(name, text) {
  const file = new URL(name, spec);
  if (check) {
    if ((await readFile(file, "utf8")) !== text) {
      throw new Error(`${name} is stale. Run node spec/build.mjs.`);
    }
  } else {
    await writeFile(file, text);
  }
}

try {
  const program = await compile(NodeHost, fileURLToPath(new URL("main.tsp", spec)), {
    outputDir: temp,
    emit: [lib],
    options: {
      [lib]: {
        "emitter-output-dir": temp,
        "file-type": "json",
        "seal-object-schemas": true,
      },
    },
  });
  logDiagnostics(program.diagnostics, NodeHost.logSink);
  if (program.hasError()) throw new Error("TypeSpec schema compilation failed.");
  const json = await readFile(join(temp, "Workspace.json"), "utf8");
  const compiler = new Ajv2020({ code: { source: true, lines: true } });
  const validate = compiler.compile(JSON.parse(json));
  await output("omgidl.schema.json", json);
  await output("validate.cjs", "// Generated from main.tsp by build.mjs.\n" + standaloneCode(compiler, validate));
} finally {
  await rm(temp, { recursive: true, force: true });
}
