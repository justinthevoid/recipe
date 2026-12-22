import { initSync, runBatch } from "./recipe_wasm.js";

let id, width;
self.onmessage = ({ data }) => {
  try {
    if (data.module) {
      initSync({ module: data.module });
      ({ id, width } = data);
      return;
    }
    const result = runBatch(data, id, width);
    self.postMessage(result, [result.buffer]);
  } catch (e) {
    self.postMessage({ error: String(e) });
  }
};
