// Run after building the Go WASM. No browser, network or external packages.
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
const model = read("placeholder.bin");
const sample = read(cases[0].path);
const convert = (data, params) => globalThis.convert(data, "", "np3", false, false, "v3", params);
const ordinary = await globalThis.convert(sample, "xmp", "np3");
assert(ordinary instanceof Uint8Array);
await assert.rejects(convert(sample), /requires a reverse model/);
await assert.rejects(convert(sample, {}), /Uint8Array/);
await assert.rejects(convert(sample, model.subarray(0, -1)), /checksum/);
await assert.rejects(globalThis.convert(sample, "", "np3", false, false, "default", model), /engine v3/);

const times = [];
for (const row of cases) {
    const xmp = read(row.path);
    const start = performance.now();
    const { bytes, card, warnings } = await convert(xmp, model);
    times.push(performance.now() - start);
    assert(bytes instanceof Uint8Array);
    assert.equal(Buffer.from(bytes.subarray(24, 24 + row.name.length)).toString(), row.name);
    assert.equal(bytes[322] - 128, row.controls[0]);
    assert.equal(card.name, row.name);
    assert.equal(card.kelvin ?? 0, row.kelvin);
    assert.equal(card.ev_thirds, row.ev_thirds);
    assert.equal(card.active_d_lighting, row.active_d_lighting);
    assert.equal(card.placeholder, true);
    assert(!("fine_tune" in card || "tint" in card));
    assert.match(warnings[0], /placeholder/);
}
assert.deepEqual(await globalThis.convert(sample, "xmp", "np3"), ordinary);
const first = times.shift();
times.sort((a,b) => a-b);
console.log({ cases: cases.length, firstMs: first, medianMs: times[Math.floor(times.length/2)] });
