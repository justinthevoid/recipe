import init, * as core from "./recipe_wasm.js";

// Go rejects with strings and checks the number of supplied arguments before
// inspecting optional booleans. Keep getVersion synchronous.
function promised(fn, count, message) {
  return async (...args) => {
    if (args.length < count) throw message;
    return fn(...args);
  };
}

export default async function load(options) {
  await init(options);
  const api = {
    convert: promised((input, from, to, flatten, densify, engine, model) => {
      if (model !== undefined) {
        if ((engine !== "v3" && engine !== "v5") || !(model instanceof Uint8Array) || model.byteLength > (64 << 20)) {
          throw "model must be a bounded Uint8Array for engine v3 or v5";
        }
        return reverse(input, from, to, flatten === true, densify === true, model, engine);
      }
      return core.convert(input, from, to, flatten === true, densify === true, typeof engine === "string" ? engine : "");
    },
      3, "convert requires 3 arguments: inputBytes, fromFormat, toFormat"),
    detectFormat: promised(core.detectFormat, 1, "detectFormat requires 1 argument: inputBytes"),
    extractParameters: promised(core.extractParameters, 2, "extractParameters requires 2 arguments: inputBytes, format"),
    extractFullRecipe: promised(core.extractFullRecipe, 2, "extractFullRecipe requires 2 arguments: inputBytes, format"),
    inspect: promised(core.inspect, 2, "inspect requires 2 arguments: inputBytes, format"),
    generate: promised(core.generate, 1, "generate requires 1 argument: recipeJSON"),
    generateV5: promised(core.generateV5, 1, "generateV5 requires 1 argument: recipeJSON"),
    generateV5FromCanonicalXMP: promised(input => {
      if (!(input instanceof Uint8Array)) throw "generateV5FromCanonicalXMP requires Uint8Array";
      return core.generateV5FromCanonicalXMP(input);
    }, 1, "generateV5FromCanonicalXMP requires 1 argument: inputBytes"),
    generateLUT: promised(core.generateLUT, 2, "generateLUT requires 2 arguments: recipeJSON, size"),
    getVersion: core.getVersion,
  };
  Object.assign(globalThis, api);
  globalThis.dispatchEvent(new Event("wasmReady"));
  return api;
}
// Keep the module local. Shards exchange numeric chart rows, never the
// source XMP or model. No shared memory or special HTTP headers needed.
function startWorkers(width) {
  const workers = [];
  if (typeof Worker !== "function") return workers;
  try {
    const module = core.compiledModule();
    for (let id = 0; id < width; id++) {
      const worker = new Worker(new URL("./reverse-worker.mjs", import.meta.url), { type: "module" });
      workers.push(worker);
      worker.postMessage({ module, id, width });
    }
    return workers;
  } catch {
    // A browser policy may block worker creation partway through the pool.
    for (const worker of workers) worker.terminate();
    return [];
  }
}

async function reverse(input, from, to, flatten, densify, model, engine) {
  const width = Math.min(8, globalThis.navigator?.hardwareConcurrency || 2);
  const fit = core.convertCard(input, from, to, flatten, densify, model, width, engine);
  let workers;
  try {
    let reply = new Float64Array();
    for (;;) {
      const json = fit.advance(reply);
      if (json !== undefined) {
        const result = JSON.parse(json);
        result.bytes = Uint8Array.from(result.bytes);
        return result;
      }
      workers ??= startWorkers(width);
      const request = fit.request();
      // The fit already expects exactly width partitions in index order.
      let parts;
      if (workers.length) {
        try {
          parts = await Promise.all(workers.map(worker => new Promise((resolve, reject) => {
            worker.onmessage = ({data}) => data.error ? reject(data.error) : resolve(data);
            worker.onerror = e => reject(e.message || "Reverse worker failed");
            worker.postMessage(request);
          })));
        } catch {
          // A worker script that cannot load only reports it later. Finish
          // here instead. A bad batch fails again with the same error.
          for (const worker of workers) worker.terminate();
          workers = [];
        }
      }
      parts ??= Array.from({ length: width }, (_, id) => core.runBatch(request, id, width));
      reply = new Float64Array(parts.reduce((n, part) => n + part.length, 0));
      let start = 0;
      for (const part of parts) {
        reply.set(part, start);
        start += part.length;
      }
    }
  } finally {
    for (const worker of workers ?? []) worker.terminate();
    fit.free();
  }
}
