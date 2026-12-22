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
    convert: promised((input, from, to, flatten, densify) =>
      core.convert(input, from, to, flatten === true, densify === true),
      3, "convert requires 3 arguments: inputBytes, fromFormat, toFormat"),
    detectFormat: promised(core.detectFormat, 1, "detectFormat requires 1 argument: inputBytes"),
    extractParameters: promised(core.extractParameters, 2, "extractParameters requires 2 arguments: inputBytes, format"),
    extractFullRecipe: promised(core.extractFullRecipe, 2, "extractFullRecipe requires 2 arguments: inputBytes, format"),
    inspect: promised(core.inspect, 2, "inspect requires 2 arguments: inputBytes, format"),
    generate: promised(core.generate, 1, "generate requires 1 argument: recipeJSON"),
    generateLUT: promised(core.generateLUT, 2, "generateLUT requires 2 arguments: recipeJSON, size"),
    getVersion: core.getVersion,
  };
  Object.assign(globalThis, api);
  globalThis.dispatchEvent(new Event("wasmReady"));
  return api;
}
