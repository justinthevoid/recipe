import { createHash } from "node:crypto";

// Draw synthetic neutral colors, camera responses and network weights.
// The full-size chart is for timing only. No trained model is needed.
export function syntheticV5(rows = 12) {
  let state = 12345;
  const random = () => ((state = (Math.imul(1664525, state) + 1013904223) >>> 0) / 2 ** 32);
  const data = Buffer.alloc(32 + 82182 * 4 + rows * 1456);
  data.write("RCPV5\x00\x00\x01");
  let at = 8;
  for (const n of [rows, 1, 18, 15, 8, 360]) at = data.writeUInt32LE(n, at);
  for (let i = 0; i < 82182; i++) at = data.writeFloatLE((random() - 0.5) * 0.4, at);
  const colors = Array.from({length: rows * 3}, () => random() * 0.85 + 0.05);
  for (const v of colors) at = data.writeDoubleLE(v, at);
  for (let i = 0; i < rows; i++) {
    for (let j = 0; j < 22; j++) {
      const v = j < 3 ? colors[i * 3 + j] : j === 9 ? random() : 0.2 * (random() - 0.5);
      at = data.writeFloatLE(v, at);
    }
  }
  for (let step = -20; step <= 20; step++) {
    for (const v of colors) at = data.writeDoubleLE(step * (v - 0.5) * 0.003, at);
  }
  for (let i = 0; i < rows * 45; i++) at = data.writeDoubleLE((random() - 0.5) * 0.08, at);
  if (at !== data.length) throw Error("v5 chart size");
  return Buffer.concat([data, createHash("sha256").update(data).digest()]);
}
