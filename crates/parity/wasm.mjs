import { syntheticV5 } from "./reverse-v5.mjs";
import { runSweep } from "./sweep.mjs";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { gzipSync } from "node:zlib";
import { buildWasm, descriptions, fixtures, input, root, temp, v5 } from "./common.mjs";

const pkg = join(temp, "pkg");
const {go, runtime} = buildWasm(pkg);
const events = new EventTarget();
globalThis.dispatchEvent = events.dispatchEvent.bind(events);
let ready = 0;
events.addEventListener("wasmReady", () => ready++);
const methods = ["convert", "detectFormat", "extractParameters", "extractFullRecipe", "inspect", "generate", "generateV5", "generateV5FromCanonicalXMP", "generateLUT", "getVersion"];
const snapshot = () => Object.fromEntries(methods.map(k => [k, globalThis[k]]));

// The Go JS runtime writes its own timestamped logs via console.log.
// Only console.warn is part of the JS conversion API.
const log = console.log;
console.log = () => {};
await import(pathToFileURL(runtime));
const vm = new Go();
const { instance } = await WebAssembly.instantiate(readFileSync(go), vm.importObject);
void vm.run(instance);
assert.equal(ready, 1);
const reference = snapshot();
for (const key of methods) delete globalThis[key];
const rustFile = join(pkg, "recipe_wasm_bg.wasm");
const load = (await import(pathToFileURL(join(pkg, "recipe.mjs")))).default;
await load({ module_or_path: readFileSync(rustFile) });
assert.equal(ready, 2);
const candidate = snapshot();

const warnings = [];
console.warn = (...args) => warnings.push(args);
async function call(api, key, args) {
  warnings.length = 0;
  const result = api[key](...args);
  assert.equal(result instanceof Promise, key !== "getVersion", key);
  try {
    const value = await result;
    if (key === "convert" && (args[5] === "v3" || args[6] !== undefined)) {
      assert(value.bytes instanceof Uint8Array);
      assert(value.card.name);
      assert.match(value.warnings[0], /They are part of the look/);
    } else if (["generate", "generateV5", "generateV5FromCanonicalXMP", "generateLUT", "convert"].includes(key)) assert.equal(value.constructor, Uint8Array);
    else assert.equal(typeof value, "string");
    return { value, warnings: [...warnings] };
  } catch (error) {
    assert.equal(typeof error, "string", key);
    return { error, warnings: [...warnings] };
  }
}
const wide = process.argv.indexOf("--sweep");
// The hashes come from native Go, so both WASM builds are checked against it.
async function sweep(name, api) {
  const started = performance.now();
  const file = wide < 0 ? new URL("../../testdata/golden/sweep.json", import.meta.url) : process.argv[wide + 1];
  const { presets, failed } = await runSweep(api.convert, file);
  log(name, "WASM sweep:", presets, "presets in", Math.round((performance.now() - started) / 1000), "s");
  if (failed.length) {
    console.error(name, "WASM differs from native Go for", failed.length, failed.slice(0, 20));
    process.exitCode = 1;
  }
}
await sweep("Rust", candidate);
if (wide >= 0) {
  await sweep("Go", reference);
  process.exit();
}
const stats = new Map();
async function compare(path, key, ...args) {
  const a = await call(reference, key, args);
  const b = await call(candidate, key, args);
  const group = stats.get(key) ?? { total: 0, failures: 0, errors: 0, warnings: 0 };
  stats.set(key, group);
  group.total++;
  if (a.error) group.errors++;
  if (a.warnings.length) group.warnings++;
  try {
    if (a.value instanceof Uint8Array && b.value instanceof Uint8Array) {
      const i = a.value.findIndex((v,i) => v !== b.value[i]);
      if (i >= 0 || a.value.length !== b.value.length)
        throw Error("byte " + i + " Go " + a.value[i] + " Rust " + b.value[i] + " lengths " + a.value.length + "/" + b.value.length);
    }
    assert.deepEqual(b, a);
  } catch (err) {
    if (!group.failures++) console.error(key, path, err.message.slice(0,700));
    process.exitCode = 1;
  }
  return a.value;
}

const gradingPacket = attrs => new TextEncoder().encode(
  `<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:RDF><rdf:Description ${attrs}/></rdf:RDF></x:xmpmeta>`
);
const badLuminance = [101, 516222, 2147483647];
if (!process.argv.includes("--v5-only")) {
  const dir = join(root, "internal/reverse/testdata");
  const reverseSample = readFileSync(join(dir, "sample-03.xmp"));
  const mini = readFileSync(join(dir, "mini.bin"));
  const full = readFileSync(join(root, "models/reverse-v3.bin"));
  const v5Model = syntheticV5();
  // Invalid direction, options and auto-detection precede a missing model.
  for (const engine of ["v3", "v5"]) {
    for (const [src, from, flatten] of [[reverseSample, "np3", false], [reverseSample, "", true], [new Uint8Array(), "", false]]) {
      assert.equal(await compare("card validation", "convert", src, from, "np3", flatten, false, engine), undefined);
    }
  }
  const v5Start = performance.now();
  for (let i = 0; i < 3; i++) {
    const src = readFileSync(join(dir, "v5-" + i + ".xmp"));
    const result = await compare("reverse v5 " + i, "convert", src, "", "np3", false, false, "v5", v5Model);
    assert(result?.bytes.length > 0);
  }
  for (const field of ["ColorGradeGlobalSat", "ColorGradeGlobalLum"]) {
    const src = gradingPacket(`crs:${field}="10"`);
    const result = await compare(field, "convert", src, "", "np3", false, false, "v5", v5Model);
    assert(result?.bytes.length > 0);
  }
  log("Reverse v5 synthetic cards and grading checks:", Math.round(performance.now() - v5Start), "ms");
  for (const [engine, model] of [["v5", undefined], ["v5", mini], ["v3", v5Model], ["v5", v5Model.subarray(1)]]) {
    assert.equal(await compare("v5 refusal", "convert", reverseSample, "", "np3", false, false, engine, model), undefined);
  }
  const args = [reverseSample, "", "np3", false, false, "v3"];
  for (const params of [undefined, {}, mini.subarray(0, -1)]) {
    await compare("v3 refusal", "convert", ...args, params);
  }
  for (const n of badLuminance) {
    const bad = gradingPacket(`crs:ColorGradeShadowHue="10" crs:ColorGradeShadowSat="10" crs:ColorGradeShadowLum="${n}"`);
    assert.equal(await compare("v3 grading " + n, "convert", bad, "xmp", "np3", false, false, "v3", mini), undefined);
  }
  // Exercise the full chart so the solver actually requests batches.
  const { BrowserWorker } = await import("./reverse-workers.mjs");
  const prior = globalThis.Worker;
  const navigator = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  try {
    if (process.argv.includes("--time-reverse-v5")) {
      const src = readFileSync(join(dir, "v5-0.xmp"));
      const params = syntheticV5(3600);
      globalThis.Worker = BrowserWorker;
      Object.defineProperty(globalThis, "navigator", { configurable: true, value: { hardwareConcurrency: 8 } });
      const timed = async (name, api) => {
        const start = performance.now();
        const result = await api.convert(src, "xmp", "np3", false, false, "v5", params);
        log(name, "reverse v5 WASM (3600 patches)", Math.round(performance.now() - start), "ms",
          createHash("sha256").update(result.bytes).digest("hex"));
        return result;
      };
      assert.deepEqual(await timed("Rust", candidate), await timed("Go", reference));
      if (process.exitCode) throw Error("reverse v5 mismatch");
      process.exit(0);
    }
    globalThis.Worker = undefined;
    Object.defineProperty(globalThis, "navigator", { configurable: true, value: { hardwareConcurrency: 4 } });
    let serial;
    for (const [params, file] of [[mini, "mini.json"], [full, "exported.json"]]) {
      const expected = JSON.parse(readFileSync(join(dir, file)))[3];
      const out = await compare("v3 inline", "convert", ...args, params);
      assert.deepEqual(out.card, expected.card);
      assert.equal(createHash("sha256").update(out.bytes).digest("hex"), expected.sha256);
      if (params === full) serial = out;
    }
    let attempts = 0, terminated = 0;
    globalThis.Worker = class {
      constructor() {
        if (++attempts === 2) throw new Error("Worker blocked");
      }
      postMessage() {}
      terminate() { terminated++; }
    };
    assert.deepEqual(await candidate.convert(...args, full), serial);
    assert.equal(attempts, 2);
    assert.equal(terminated, 1);
    // A worker script that fails to load reports it after construction.
    terminated = 0;
    globalThis.Worker = class {
      postMessage(data) {
        if (!data.module) queueMicrotask(() => this.onerror({ message: "" }));
      }
      terminate() { terminated++; }
    };
    assert.deepEqual(await candidate.convert(...args, full), serial);
    assert.equal(terminated, 4);
    globalThis.Worker = BrowserWorker;
    assert.deepEqual(await candidate.convert(...args, full), serial);
    assert(BrowserWorker.count > 1);
  } finally {
    if (navigator) Object.defineProperty(globalThis, "navigator", navigator);
    else delete globalThis.navigator;
    if (prior === undefined) delete globalThis.Worker;
    else globalThis.Worker = prior;
  }
  if (process.argv.includes("--reverse-only")) {
    log(Object.fromEntries(stats));
    process.exit(process.exitCode || 0);
  }
}

// The Go runtime must let go of inputs once a call has settled. Each input is
// large enough that Go collects garbage several times on the way.
const padding = " ".repeat(256 << 10);
for (const [key, ...rest] of [["convert","xmp","np3"], ["detectFormat"], ["extractParameters","xmp"],
  ["extractFullRecipe","xmp"], ["inspect","xmp"], ["generate"], ["generateLUT",2]]) {
  const inputs = Array.from({length: 64}, (_, i) =>
    key.startsWith("generate") ? '{"name":"' + key + i + '"}' + padding : new TextEncoder().encode(padding));
  for (const data of inputs) await call(reference, key, [data, ...rest]);
  const held = new Set(vm._values);
  const count = inputs.filter(data => held.has(data)).length;
  assert(count < inputs.length / 2, `${key} still holds ${count} of ${inputs.length} inputs`);
}
// After that check, which needs a small Go heap to see garbage collected.
await sweep("Go", reference);

for (const key of methods) await compare("arity", key);
assert.equal(v5.length, 30);
const forward = [];
for (const fixture of v5) {
  const data = Uint8Array.from(input(fixture));
  const path = fixture.input.path;
  for (const engine of ["default", "v5"]) {
    const args = [data, "np3", "xmp", false, false, engine];
    const bytes = await compare(path, "convert", ...args);
    assert(bytes?.length > 0, path);
    assert.equal(createHash("sha256").update(bytes).digest("hex"), fixture.variants[engine].sha256, path + " " + engine);
    if (engine === "v5") forward.push(args);
  }
}
// Studio's editable recipe and its canonical XMP must take the writer path.
// The shared canonical fixture includes a curve, an explicit zero-chroma
// shadow with luminance, an XML metacharacter and a long name.
const canonical = Uint8Array.from(input(fixtures.find(f => f.input.path === "cmd/goldengen/testdata/canonical.xmp")));
const direct = await compare("canonical", "generateV5FromCanonicalXMP", canonical);
assert(direct?.length > 0);
const parsed = await compare("canonical", "extractFullRecipe", canonical, "xmp");
const fromRecipe = await compare("canonical", "generateV5", parsed);
assert(Buffer.from(direct).equals(fromRecipe));
for (const recipe of [parsed, JSON.stringify({
  name: "Studio <A> & B", contrast: 12, clarity: -17, exposure: 1.5,
  orange: {hue: 8, luminance: -6}, texture: 55, grainAmount: 33,
})]) {
  const np3 = await compare("studio", "generate", recipe);
  const expected = await compare("studio", "convert", np3, "np3", "xmp", false, false, "v5");
  const actual = await compare("studio", "generateV5", recipe);
  assert(expected?.length > 0 && Buffer.from(expected).equals(actual));
}
for (const bad of ["{", "[]", '{"xmpCanonicalColorGrading":true}', '{"description":"bad\\u0000value"}']) {
  assert.equal(await compare("bad recipe", "generateV5", bad), undefined);
}
for (const brightness of badLuminance) {
  const recipe = JSON.stringify({ colorGrading: { shadows: { brightness } } });
  assert.equal(await compare("v5 grading " + brightness, "generateV5", recipe), undefined);
  const split = JSON.stringify({ splitHighlightSaturation: brightness });
  assert.equal(await compare("v5 split " + brightness, "generateV5", split), undefined);
  const wheels = 'crs:SplitToningHighlightHue="0" crs:SplitToningHighlightSaturation="0" crs:SplitToningShadowHue="0" crs:SplitToningShadowSaturation="0"';
  for (const zone of ["Shadow", "Global"]) {
    const bad = gradingPacket(`${wheels} crs:ColorGrade${zone}Lum="${brightness}"`);
    assert.equal(await compare("canonical " + zone, "generateV5FromCanonicalXMP", bad), undefined);
  }
}
const incomplete = new TextEncoder().encode(new TextDecoder().decode(canonical).replace('crs:SplitToningShadowSaturation="0"', ""));
for (const bad of [incomplete, new Uint8Array(), "bad type"]) {
  assert.equal(await compare("bad canonical", "generateV5FromCanonicalXMP", bad), undefined);
}
const scoped = process.argv.includes("--v5-only");
const sample = scoped ? forward[0][0] : Uint8Array.from(input(fixtures.find(f => f.variants?.gamma)));
for (const args of [["np3","xmp",true,false,"v5"], ["np3","np3",false,false,"v5"], ["np3","xmp",false,false,"bogus"]]) {
  assert.equal(await compare("invalid engine", "convert", sample, ...args), undefined);
}
for (const offset of [15, 53, 0x52, 0x110, 0x14c, 0x170, 0x172, 0x180]) {
  const bad = forward[0][0].slice();
  bad[offset] = offset === 53 ? 1 : 0;
  assert.equal(await compare("bad control " + offset, "convert", bad, "np3", "xmp", false, false, "v5"), undefined);
}
await compare("arity 1", "convert", sample);
await compare("arity 2", "convert", sample, "np3");
for (const key of ["extractParameters", "extractFullRecipe", "inspect"]) await compare("arity 1", key, sample);
await compare("arity 1", "generateLUT", "{}");

for (const options of [["true", false], [false, 1], [null, "true"], [{}, []]]) {
  const result = await compare("non-boolean options", "convert", sample, "np3", "xmp", ...options);
  assert(result?.length > 0);
}
for (const [i, recipe] of JSON.parse(input(descriptions)).entries()) {
  const result = await compare("description " + i, "generate", JSON.stringify(recipe));
  assert.deepEqual(result, Uint8Array.from(input({ input: descriptions.outputs[i] })));
}
const work = [];
for (const fixture of scoped ? v5 : fixtures) {
  const data = Uint8Array.from(input(fixture));
  const path = fixture.input.path;
  const from = await compare(path, "detectFormat", data);
  const to = from === "np3" ? "xmp" : "np3";
  for (const args of [[from,to], ["",to], [from,from], [from,to,true], [from,to,false,true]]) {
    await compare(path, "convert", data, ...args);
  }
  await compare(path, "extractParameters", data, from);
  const inspection = await compare(path, "inspect", data, from);
  const recipe = await compare(path, "extractFullRecipe", data, from);
  if (recipe !== undefined) {
    // A preset the parser accepts must be readable here too, except the output
    // of early Recipe builds without intact records.
    const early = /\/history\/(275ff1b-full|3bc652b-full-edit|e1fc8bb-full-edit)\.np3$/.test(path);
    assert.equal(inspection && JSON.parse(inspection).format, early ? undefined : from, path);
    work.push([data,from,to]);
    await compare(path, "generate", recipe);
    for (const size of [9,32]) await compare(path, "generateLUT", recipe, size);
  }
}
const empty = new Uint8Array();
for (const from of ["", "unknown", "np3", "xmp"]) {
  await compare("invalid", "convert", empty, from, "xmp");
  await compare("invalid", "extractParameters", empty, from);
  await compare("invalid", "extractFullRecipe", empty, from);
  await compare("invalid", "inspect", empty, from);
}
// Synthetic presets with every inspection state, then the same files damaged.
const inspected = join(root, "internal/presetinspect/testdata");
for (const name of readdirSync(inspected).filter(f => /\.(np3|xmp)$/.test(f))) {
  const data = Uint8Array.from(readFileSync(join(inspected, name)));
  const format = name.split(".").pop();
  assert(await compare(name, "inspect", data, format));
  for (let i = 0; i < 200; ++i) {
    const at = Math.floor(i * data.length / 200);
    await compare(name + " cut at " + at, "inspect", data.slice(0, at), format);
    const flipped = data.slice();
    flipped[at] ^= 1 + i;
    await compare(name + " flipped at " + at, "inspect", flipped, format);
  }
}
// One preset from each writer Recipe has had, then the same files damaged.
for (const f of fixtures.filter(f => f.input.path.includes("/history/"))) {
  const data = Uint8Array.from(input(f));
  for (let at = 4; at < data.length; at += 5) {
    const flipped = data.slice();
    flipped[at] ^= 1 + at % 255;
    await compare(f.input.path + " flipped at " + at, "extractFullRecipe", flipped, "np3");
  }
}
await compare("invalid", "detectFormat", empty);
for (const attrs of ['Exposure2012="oops"', 'Contrast2012="101"', 'Temperature="1000"', 'HueAdjustmentRed="bad"', 'CurveRefineSaturation="-1"']) {
  const xml = '<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:RDF><rdf:Description crs:' + attrs + '/></rdf:RDF></x:xmpmeta>';
  await compare(attrs, "extractFullRecipe", new TextEncoder().encode(xml), "xmp");
}
for (const levels of [256, 257, 20000]) {
  const xml = '<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:RDF><rdf:Description crs:Contrast2012="15"><crs:Texture>' +
    "<rdf:value>".repeat(levels - 4) + "5" + "</rdf:value>".repeat(levels - 4) + '</crs:Texture></rdf:Description></rdf:RDF></x:xmpmeta>';
  const result = await compare("nested " + levels, "convert", new TextEncoder().encode(xml), "xmp", "np3");
  assert.equal(result?.length > 0, levels === 256);
}
for (const bad of ["", "{", "{bad}", "not json", "[]", "42", '{"contrast":null,"pointCurve":null}', '{"red":{"hue":null,"saturation":5}}', '{"pointCurve":[null,{"input":null,"output":3}],"colorGrading":{"midtone":{"hue":9,"chroma":null},"blending":null}}', '{"contrast":"bad"}', '{"xmpCanonicalColorGrading":true}']) {
  await compare("invalid", "generate", bad);
  await compare("invalid", "generateLUT", bad, 9);
}
for (const size of [1,66]) await compare("invalid", "generateLUT", "{}", size);
log(Object.fromEntries(stats));
const gzip = file => gzipSync(readFileSync(file), {level:9}).length;
const size = (wasm, ...js) => ({ wasm: gzip(wasm), total: gzip(wasm) + js.reduce((n,f)=>n+gzip(f),0) });
log("gzip bytes", { go: size(go, runtime), rust: size(rustFile, join(pkg,"recipe_wasm.js"), join(pkg,"recipe.mjs"), join(pkg,"reverse-worker.mjs")) });
if (!process.exitCode) {
  const warm = [];
  for (const args of forward) {
    const t = performance.now();
    await candidate.convert(...args);
    warm.push(performance.now() - t);
  }
  warm.sort((a,b) => a-b);
  log("Rust WASM", readFileSync(rustFile).length, "bytes, warm v5 ms over 30 inputs",
    { median: (warm[14] + warm[15])/2, p95: warm[28] });
  assert(work.length > 0);
  const times = [[],[]];
  for (let round=0; round<12; ++round) {
    for (const i of (round%2 ? [1,0] : [0,1])) {
      const api = [reference, candidate][i];
      const t = performance.now();
      for (const args of work) await api.convert(...args);
      if (round>=3) times[i].push((performance.now()-t)/work.length);
    }
  }
  log("Median warm ms/conversion", work.length, "accepted inputs, 9 rounds",
    {go: times[0].sort((a,b)=>a-b)[4], rust: times[1].sort((a,b)=>a-b)[4]});
}
