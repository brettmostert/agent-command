// Makes src/lib/wire.gen.ts, the wire's types and every op's input and output,
// from the op catalog's schema. With --check it only says if it's out of date.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const at = (p) => fileURLToPath(new URL(p, import.meta.url));
const doc = JSON.parse(readFileSync(at("../../internal/catalog/testdata/catalog.schema.json"), "utf8"));
const out = at("../src/lib/wire.gen.ts");

// "ipc.Session" is Session; another package's keeps its name in front when
// ipc has one too ("api.Harness" is ApiHarness).
const short = (full) => full.split(".").pop();
const ipcNames = new Set(Object.keys(doc.$defs).filter((n) => n.startsWith("ipc.")).map(short));
const nameOf = (full) => {
  if (full === "ipc.Set") return "SessionSet"; // not JavaScript's
  const [pkg, name] = full.split(".");
  return pkg !== "ipc" && ipcNames.has(name) ? pkg[0].toUpperCase() + pkg.slice(1) + name : name;
};

function type(s) {
  if (s === undefined || s === true || Object.keys(s).length === 0) return "unknown";
  if (s.$ref) return nameOf(s.$ref.replace("#/$defs/", ""));
  if (s.enum) return s.enum.map((v) => JSON.stringify(v)).join(" | ");
  if (s.oneOf || s.anyOf) return (s.oneOf ?? s.anyOf).map(type).join(" | ");
  switch (s.type) {
    case "string":
      return "string";
    case "integer":
    case "number":
      return "number";
    case "boolean":
      return "boolean";
    case "null":
      return "null";
    case "array": {
      const item = type(s.items);
      return /[ |]/.test(item) ? `(${item})[]` : `${item}[]`;
    }
    case "object":
      if (s.properties) return body(s);
      return `Record<string, ${typeof s.additionalProperties === "object" ? type(s.additionalProperties) : "unknown"}>`;
  }
  return "unknown";
}

// A time that isn't set is left out (omitzero), which the schema doesn't say.
function body(s, pad = "") {
  const need = new Set(s.required ?? []);
  const lines = Object.entries(s.properties ?? {}).map(([k, v]) => `${pad}  ${/^[a-z_][a-z0-9_]*$/i.test(k) ? k : JSON.stringify(k)}${need.has(k) && v.format !== "date-time" ? "" : "?"}: ${type(v)};`);
  return `{\n${lines.join("\n")}\n${pad}}`;
}

let text = `// Made by scripts/gen-wire.mjs from the op catalog (internal/catalog). Don't edit it: npm run types.\n\n`;
for (const [full, def] of Object.entries(doc.$defs)) {
  const n = nameOf(full);
  if (def.type === "object" && def.properties) text += `export interface ${n} ${body(def)}\n\n`;
  else text += `export type ${n} = ${type(def)};\n\n`;
}
text += `/** Each op's input and output. One with a kind goes as a mutation (mutate). */\nexport interface Ops {\n`;
for (const op of doc.ops) {
  text += `  /** ${op.description.replaceAll("*/", "* /")} */\n  ${JSON.stringify(op.name)}: { in: ${op.input ? type(op.input) : "undefined"}; out: ${op.output ? type(op.output) : "unknown"} };\n`;
}
text += `}\n\nexport type OpName = keyof Ops;\n\n/** The ops that are sent as a mutation's kind. */\nexport const MUTATIONS: ReadonlySet<string> = new Set([\n`;
for (const op of doc.ops.filter((o) => o.transport.kind)) text += `  ${JSON.stringify(op.name)},\n`;
text += `]);\n\nexport const PROTO = ${doc.proto.max ?? doc.proto.Max};\n`;

if (process.argv.includes("--check")) {
  let have = "";
  try {
    have = readFileSync(out, "utf8");
  } catch {}
  if (have !== text) {
    console.error("src/lib/wire.gen.ts is out of date: run npm run types in app-web");
    process.exit(1);
  }
} else {
  writeFileSync(out, text);
}
