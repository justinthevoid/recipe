// Run after building the Go WASM. No browser, network or external packages.
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const root = execFileSync("go", ["env", "GOROOT"], { encoding: "utf8" }).trim();
await import(pathToFileURL(join(root, "lib", "wasm", "wasm_exec.js")));
const go = new Go();
const wasm = readFileSync(process.argv[2] ?? "bin/recipe-go.wasm");
const { instance } = await WebAssembly.instantiate(wasm, go.importObject);
globalThis.dispatchEvent = () => true;
void go.run(instance);

const read = (file) => readFileSync(join("internal", "reverse", "testdata", file));
const cases = JSON.parse(read("expected.json"));
const model = read("mini.bin");
const sample = read(cases[0].path);
const convert = (data, params) => globalThis.convert(data, "", "np3", false, false, "v3", params);
const ordinary = await globalThis.convert(sample, "xmp", "np3");
assert(ordinary instanceof Uint8Array);
await assert.rejects(convert(sample), /requires a reverse model/);
await assert.rejects(convert(sample, {}), /Uint8Array/);
await assert.rejects(convert(sample, model.subarray(0, -1)), /checksum/);
await assert.rejects(globalThis.convert(sample, "", "np3", false, false, "default", model), /engine v3/);

const run = async (params, expected, digest) => {
    const start = performance.now();
    const { bytes, card, warnings } = await convert(read("sample-03.xmp"), params);
    assert(bytes instanceof Uint8Array);
    assert.equal(createHash("sha256").update(bytes).digest("hex"), digest);
    assert.deepEqual(card, expected);
    assert.match(warnings[0], /They are part of the look/);
    console.log({ elapsedMs: performance.now() - start });
};
const mini = JSON.parse(read("mini.json")).find(r => r.path === "sample-03.xmp");
await run(model, mini.card, mini.sha256);
if (process.env.RECIPE_V3_MODEL) {
    const row = JSON.parse(read("exported.json")).find(r => r.path === "sample-03.xmp");
    await run(readFileSync(process.env.RECIPE_V3_MODEL), row.card, row.sha256);
}
assert.deepEqual(await globalThis.convert(sample, "xmp", "np3"), ordinary);
