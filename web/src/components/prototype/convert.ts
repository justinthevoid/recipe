import { convertFile } from '../../lib/converter.svelte';
import { initWasm, isWasmReady, wasmDetectFormat, wasmExtractFullRecipe } from '../../lib/wasm.svelte';

// Original, synthetic samples. Both go through the same converter as picked files.
const sample = new TextEncoder().encode(`<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:PresetType="Normal" crs:ProcessVersion="11.0" crs:Contrast2012="+18"
   crs:Highlights2012="-23" crs:Shadows2012="+10" crs:Saturation="-14"
   crs:HueAdjustmentBlue="-16" crs:Temperature="5900" crs:Texture="+20">
   <crs:Name><rdf:Alt><rdf:li xml:lang="x-default">Alpine Fade</rdf:li></rdf:Alt></crs:Name>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>`);

let ready: Promise<void>;
const labels: Record<string, string> = {
  contrast:'Contrast', highlights:'Highlights', shadows:'Shadows', whites:'Whites', blacks:'Blacks',
  exposure:'Exposure', texture:'Texture', clarity:'Clarity', dehaze:'Dehaze', vibrance:'Vibrance',
  saturation:'Saturation', sharpness:'Sharpening', temperature:'Temperature', tint:'Tint',
  incrementalTemperature:'Warmth offset', incrementalTint:'Tint offset', grainAmount:'Grain',
  grainSize:'Grain size', grainRoughness:'Grain roughness', midRangeSharpening:'Mid-range sharpening',
  red:'Reds', orange:'Oranges', yellow:'Yellows', green:'Greens', aqua:'Aquas', blue:'Blues',
  purple:'Purples', magenta:'Magentas', colorGrading:'Color grading', pointCurve:'Tone curve',
  pointCurveRed:'Red curve', pointCurveGreen:'Green curve', pointCurveBlue:'Blue curve',
  cameraProfileName:'Profile name', cameraProfile:'Camera calibration', vignetteAmount:'Vignette'
};
function active(value: unknown): boolean {
  return value && typeof value === 'object' ? Object.values(value).some(active) : Boolean(value);
}
export async function inspect(input: File | 'np3' | 'xmp') {
  if (typeof input !== 'string' && input.size > 4 * 1024 * 1024)
    throw Error('Choose a single preset smaller than 4 MB. Photos and packs won’t work here.');
  await (ready ??= initWasm());
  if (!isWasmReady()) throw Error('The converter couldn’t start. Reload the page and try again.');
  const bytes = input === 'xmp' ? sample : input === 'np3'
    ? (await convertFile(sample, 'xmp', 'np3', 'Alpine Fade.xmp')).data
    : new Uint8Array(await input.arrayBuffer());
  const source = await wasmDetectFormat(bytes);
  const nikon = source === 'xmp';
  const target = nikon ? 'np3' : 'xmp';
  const filename = typeof input === 'string' ? 'Alpine Fade.' + source : input.name;
  const xml = nikon ? new TextDecoder().decode(bytes) : '';
  if (nikon && (!/crs:PresetType\s*=\s*['"]Normal['"]/.test(xml) && !/<crs:Name\b/.test(xml) ||
    /crs:PresetType\s*=\s*['"](?!Normal)/.test(xml)))
    throw Error('This looks like a photo sidecar or profile. Export a single preset from Lightroom’s Presets panel.');
  const before = await wasmExtractFullRecipe(bytes, source);
  return { bytes, source, target, filename, xml, before, nikon };
}

export type Preset = Awaited<ReturnType<typeof inspect>>;

export async function run(input: File | 'np3' | 'xmp') {
  return convertPreset(await inspect(input));
}

export async function convertPreset(preset: Preset) {
  const { bytes, source, target, filename, xml, before, nikon } = preset;
  const {data} = await convertFile(bytes, source, target, filename);
  const after = await wasmExtractFullRecipe(data, target);
  const same: string[] = [], changed: string[] = [], missing: string[] = [];
  for (const [key,label] of Object.entries(labels)) {
    if (!active(before[key])) continue;
    if (!active(after[key])) missing.push(label);
    else if (JSON.stringify(before[key]) === JSON.stringify(after[key])) same.push(label);
    else changed.push(label);
  }
  if (/crs:(MaskGroupBasedCorrections|PaintBasedCorrections|GradientBasedCorrections)/.test(xml))
    missing.push('Local masks');
  const name = String(after.name || before.name || filename.replace(/\.[^.]*$/, '') || 'Recipe').trim() || 'Recipe';
  const download = name.replace(/[\\/:*?"<>|]/g,'-') + '.' + target;
  return { same, changed, missing, name, download, filename, nikon, url: URL.createObjectURL(new Blob([new Uint8Array(data)])) };
}
