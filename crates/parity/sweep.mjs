import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

// Every supported XMP setting over its normal range, white balance pairs and
// random combinations. cmd/goldengen/sweep.go converts the same presets and
// stores the hashes that are compared here.
const beyond = ["-9223372036854775808", "-2147483649", "-1000", "1000", "2147483648", "9223372036854775807"];

function sequence(state) {
  // A number from 0 to n-1.
  return n => {
    state = BigInt.asUintN(64, state * 6364136223846793005n + 1442695040888963407n);
    return Number((state >> 33n) % BigInt(n));
  };
}

function text(setting, value) {
  if (!setting.decimals) return String(value);
  const size = Math.abs(value);
  return (value < 0 ? "-" : "") + Math.floor(size / 100) + "." + String(size % 100).padStart(2, "0");
}

// Settings are [name, value, whether it is an element].
function packet(settings) {
  let attributes = "", elements = "";
  for (const [name, value, element] of settings) {
    if (element) elements += `<crs:${name}>${value}</crs:${name}>`;
    else attributes += ` crs:${name}="${value}"`;
  }
  return new TextEncoder().encode(`<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"${attributes}>${elements}</rdf:Description></rdf:RDF></x:xmpmeta>`);
}

// About a quarter of the settings, and often a tone curve.
function randomPreset(next, settings) {
  const chosen = [];
  for (const s of settings) {
    if (next(4) === 0) {
      const value = s.min + s.step * next(Math.floor((s.max - s.min) / s.step) + 1);
      chosen.push([s.name, text(s, value), next(2) === 0]);
    }
  }
  if (next(2) === 0) {
    let points = "";
    for (let input = 0; input < 256; input += 1 + next(120)) points += `<rdf:li>${input}, ${next(256)}</rdf:li>`;
    chosen.push(["ToneCurvePV2012", `<rdf:Seq>${points}</rdf:Seq>`, true]);
  }
  return packet(chosen);
}

// Returns the number of presets and what differs from Go.
export async function runSweep(convert, file) {
  const sweep = JSON.parse(readFileSync(file));
  const failed = [];
  let presets = 0;
  const run = async (data, ...options) => {
    try {
      return { bytes: Buffer.from(await convert(data, ...options)) };
    } catch (error) {
      return { error: String(error) };
    }
  };
  const np3 = async data => {
    presets++;
    const { bytes, error } = await run(data, "xmp", "np3");
    return bytes ?? Buffer.from(error + "\n");
  };
  const both = async (...settings) => {
    const [attributes, elements] = [
      await np3(packet(settings)), await np3(packet(settings.map(([name, value]) => [name, value, true]))),
    ];
    if (!attributes.equals(elements)) failed.push("forms of " + settings.join(" "));
    return attributes;
  };
  const check = (what, chunks, sha256) => {
    const hash = createHash("sha256");
    for (const chunk of chunks) hash.update(chunk);
    if (hash.digest("hex") !== sha256) failed.push(what);
  };

  for (const s of sweep.settings) {
    const all = [];
    for (let value = s.min; value <= s.max; value += s.step) all.push(await both([s.name, text(s, value)]));
    for (const value of beyond) all.push(await both([s.name, value]));
    check(s.name, all, s.sha256);
  }
  const { step, sha256 } = sweep.whiteBalance;
  for (let i = 0; i < sha256.length; i++) {
    const all = [];
    for (let tint = -100; tint <= 100; tint += step) {
      all.push(await both(["IncrementalTemperature", String(i * step - 100)], ["IncrementalTint", String(tint)]));
    }
    check("temperature " + (i * step - 100), all, sha256[i]);
  }
  let next = sequence(1n);
  for (const [i, hash] of sweep.combinations.entries()) {
    const all = [];
    for (let j = 0; j < 50; j++) all.push(await np3(randomPreset(next, sweep.settings)));
    check("combination group " + i, all, hash);
  }
  next = sequence(2n);
  for (const [i, hash] of sweep.v5.entries()) {
    presets++;
    let out = await run(randomPreset(next, sweep.settings), "xmp", "np3");
    if (out.bytes) out = await run(Uint8Array.from(out.bytes), "np3", "xmp", false, false, "v5");
    else out.error += "\n";
    check("v5 preset " + i, [out.bytes ?? out.error], hash);
  }
  return { presets, failed };
}
