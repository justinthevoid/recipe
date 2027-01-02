import { syntheticV5 } from "./reverse-v5.mjs";
import { spawnSync } from "node:child_process";
import assert from "node:assert/strict";
import { join, extname, sep } from "node:path";
import { readFileSync, writeFileSync, mkdirSync, readdirSync, statSync } from "node:fs";
import { fixtures, input, buildCli, temp, v5, root } from "./common.mjs";

const bins = buildCli();
const dirs = ["go", "rust"].map(d => join(temp, d));
for (const dir of dirs) mkdirSync(dir);
const totals = new Map();
const stats = key => {
  if (!totals.has(key)) totals.set(key, {total:0, failures:0});
  return totals.get(key);
};

// The clock is external to the converter. Match its format and omit only the
// wall-clock readings. Do not parse/re-serialize or reorder the JSON.
function stable(bytes, command) {
  if (command === "inspect") return Buffer.from(bytes.toString().replace(
    /("parsed_at": )"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ"/, '$1"<UTC>"'));
  if (command !== "convert" && command !== "batch") return bytes;
  return Buffer.from(bytes.toString().replace(/("duration_ms": )\d+/g,"$1<ms>")
    .replace(/(\d+ms|\d+\.\d{2}s)(?=( total)?\)\n(?:Recipe card|$))/,"<duration>"));
}

function equal(a,b,where) {
  if (a.equals(b)) return;
  const i = a.findIndex((v,i) => v !== b[i]);
  const start = Math.max(0, (i<0 ? a.length : i) - 30);
  throw Error(where + " at byte " + (i<0 ? a.length : i) +
    "\nGo   " + JSON.stringify(a.subarray(start,start+110).toString()) +
    "\nRust " + JSON.stringify(b.subarray(start,start+110).toString()));
}
function check(label, args, {status = 0, outputDir, files = [], stdout = status === 0 && !outputDir} = {}) {
  const group = stats(label);
  group.total++;
  const pair = bins.map((bin,i)=>{
    const result = spawnSync(bin,args,{cwd:dirs[i],maxBuffer:16<<20});
    if (result.error) throw result.error;
    assert.equal(result.signal,null);
    const files=new Map();
    if (outputDir) {
      const path = join(dirs[i],outputDir);
      if (statSync(path,{throwIfNoEntry:false})) {
        for (const name of readdirSync(path,{recursive:true}).sort()) {
          const file = join(path,name);
          if (statSync(file).isFile()) files.set(name,readFileSync(file));
        }
      }
    }
    return {...result,files};
  });
  const [a,b]=pair;
  try {
    for (const [i, result] of pair.entries()) {
      const engine = i === 0 ? "Go" : "Rust";
      assert.equal(result.status, status, engine + " exit status");
      if (stdout) assert(result.stdout.length > 0, engine + " empty stdout");
      assert.deepEqual([...result.files.keys()], files, engine + " expected output files");
      for (const [name, bytes] of result.files) assert(bytes.length > 0, engine + " empty " + name);
    }
    const normalize = bytes => args.includes("--binary") ? bytes : stable(bytes,args[0]);
    equal(normalize(a.stdout),normalize(b.stdout),"stdout");
    for (const [file,bytes] of a.files) {
      const observed=b.files.get(file);
      if (args[0]==="inspect") equal(normalize(bytes),normalize(observed),file);
      else equal(bytes,observed,file);
    }
    // Timestamped slog and usage text come from different command frameworks.
    if (args[0]==="convert") {
      const diagnostics = bytes => bytes.toString().split("\n").filter(s =>
        /^(NP3 conversion warning|Source-curve reference only|XMP visual calibration skipped)/.test(s));
      assert.deepEqual(diagnostics(b.stderr),diagnostics(a.stderr));
    }
  } catch(e) {
    if (!group.failures++) console.error(args.join(" "),e.message.slice(0,500),b.stderr.toString().slice(0,180));
    process.exitCode=1;
  }
}

if (!process.argv.includes("--v5-only")) {
  const reverseDir = join(root, "internal/reverse/testdata");
  for (const dir of dirs) {
    writeFileSync(join(dir, "sample.xmp"), readFileSync(join(reverseDir, "sample-03.xmp")));
    writeFileSync(join(dir, "mini.bin"), readFileSync(join(reverseDir, "mini.bin")));
  }
  const v5Model = syntheticV5();
  for (const dir of dirs) writeFileSync(join(dir, "v5.bin"), v5Model);
  const v5Start = performance.now();
  for (let i = 0; i < 3; i++) {
    const src = join(reverseDir, "v5-" + i + ".xmp");
    const outputDir = "reverse-v5-" + i;
    check("reverse v5", ["convert", src, "--to", "np3", "--engine", "v5", "--model", "v5.bin",
      "--json", "-o", outputDir + "/card.np3"], {outputDir, stdout:true, files:["card.np3"]});
  }
  // The built-in model and the default choice of engine.
  const look = join(reverseDir, "v5-0.xmp");
  const [global, gray, invalid] = ['crs:ColorGradeGlobalSat="10"', 'crs:ConvertToGrayscale="True" crs:GrayMixerRed="25"', 'crs:ConvertToGrayscale="unknown"'].map((setting) =>
    readFileSync(look, "utf8").replace("crs:Name=", setting + " crs:Name="));
  for (const dir of dirs) {
    writeFileSync(join(dir, "global.xmp"), global);
    writeFileSync(join(dir, "gray.xmp"), gray);
    writeFileSync(join(dir, "invalid.xmp"), invalid);
  }
  for (const [name, input, flags] of [["text", look, []], ["json", look, ["--json"]], ["global", "global.xmp", ["--json"]], ["gray", "gray.xmp", ["--json"]], ["fallback", "invalid.xmp", ["--json"]],
    ["nikon", join(root, "web/src/lib/harvest.xmp"), ["--json"]], ["classic", look, ["--engine", "classic", "--json"]]]) {
    check("default engine", ["convert", input, "--to", "np3", "-o", "default-" + name + "/look.np3", ...flags],
      {outputDir: "default-" + name, stdout: true, files: ["look.np3"]});
  }
  check("default batch", ["batch", "invalid.xmp", "--to", "np3", "--json", "--output-dir", "default-batch"],
    {outputDir: "default-batch", stdout: true, files: ["invalid.np3"]});
  check("default batch", ["batch", look, "--to", "np3", "--output-dir", "default-batch-text"],
    {outputDir: "default-batch-text", stdout: true, files: ["v5-0.np3"]});
  // Nikon to Lightroom: a look, a control v5 can't read, and a look that can't go back.
  const nikon = [join(root, "web/static/looks/Meadow.np3"), join(root, "internal/formats/np3/testdata/curve_tests/CLI_synthetic_look.np3")];
  for (const [i, input] of nikon.entries()) for (const flags of [[], ["--json"]]) {
    const outputDir = "default-look-" + i + flags.length;
    check("default engine", ["convert", input, "--to", "xmp", "-o", outputDir + "/look.xmp", ...flags], {outputDir, stdout: true, files: ["look.xmp"]});
  }
  for (const input of nikon) check("default batch", ["batch", input, "--to", "xmp", "--json", "--output-dir", "default-looks"], {stdout: true});
  for (const engine of ["default", "classic", "v5"])
    check("table refusal", ["convert", "default-look-00/look.xmp", "--to", "np3", "--engine", engine, "--json", "-o", "no.np3"], {status: 1, stdout: true});
  check("explicit v5 has no fallback", ["convert", "invalid.xmp", "--to", "np3", "--engine", "v5", "--json"], {status: 1, stdout: true});
  for (const flags of [["--model", "mini.bin"], ["--flatten-curves"], ["--model", "v5.bin", "--flatten-curves"]]) {
    check("reverse v5 refusal", ["convert", "sample.xmp", "--to", "np3", "--engine", "v5", "--json", ...flags],
      {status: 1, stdout:true});
  }
  console.log("Reverse v5 synthetic cards and refusals:", Math.round(performance.now() - v5Start), "ms");
  const card = ["convert", "sample.xmp", "--to", "np3", "--engine", "v3"];
  for (const [id, model, flags] of [
    ["mini", "mini.bin", []], ["full", join(root, "models/reverse-v3.bin"), ["--json"]],
  ]) {
    const outputDir = "reverse-" + id;
    check("reverse", [...card, "--model", model, "-o", outputDir + "/card.np3", ...flags],
      { outputDir, stdout: true, files: ["card.np3"] });
  }
  for (const flags of [[], ["--model", "mini.bin", "--flatten-curves"]]) {
    check("reverse refusal", [...card, "--json", ...flags], {status: 1, stdout: true});
  }
  if (process.argv.includes("--reverse-only")) {
    console.log(Object.fromEntries(totals));
    process.exit(process.exitCode || 0);
  }
}

for (const cmd of [[],["help","convert"],["--version"],["--help"],...["convert","batch","inspect","diff","completion",
  "completion bash","completion fish","completion zsh","completion powershell"].map(s=>[...s.split(" "),"--help"])]) check("usage",cmd);
for (const shell of ["bash","fish","powershell","zsh"]) {
  for (const bin of bins) {
    const result=spawnSync(bin,["completion",shell,"--no-descriptions"],{cwd:temp});
    assert.equal(result.status,0);
    assert.match(result.stdout.toString(),/recipe/);
  }
}

assert.equal(v5.length, 30);
for (const [i, fixture] of v5.entries()) {
  const bytes = input(fixture);
  const name = "forward-" + i + ".np3";
  for (const dir of dirs) writeFileSync(join(dir, name), bytes);
  const outputDir = "v5-" + i;
  check("v5", ["convert", name, "-t", "xmp", "--engine", "v5", "--json", "-o", outputDir + "/look.xmp"],
    { outputDir, files: ["look.xmp"] });
}
for (const options of [["--engine","unknown"], ["--engine","v5","--flatten-curves"]]) {
  check("v5 invalid", ["convert","forward-0.np3","-t","xmp","--json",...options], { status: 1 });
}
if (process.argv.includes("--v5-only")) {
  console.log(Object.fromEntries(totals));
  process.exit(process.exitCode ?? 0);
}

const names = fixtures.map((f,i)=>{
  const name="input-"+String(i).padStart(3,"0")+extname(f.input.path).toLowerCase();
  const bytes=input(f);
  for (const dir of dirs) writeFileSync(join(dir,name),bytes);
  return name;
});
for (const [i,file] of names.entries()) {
  const from=extname(file).slice(1), to=from==="xmp"?"np3":"xmp";
  const other=names.find(n=>n.endsWith("."+to) && !fixtures[names.indexOf(n)].error);
  const status = fixtures[i].error ? 1 : 0;
  const output = (outputDir, name) => ({status, outputDir, files: status ? [] : [name]});
  // The bulk comparison covers the setting by setting engine. The default is checked above.
  check("convert",["convert",file,"--to",to,"--engine","classic","--json","--output","out"+i+"/preset."+to],
    output("out"+i, "preset."+to));
  check("roundtrip",["convert",file,"-t",from,"-o","round"+i+"/preset."+from],
    output("round"+i, "preset."+from));
  check("inspect",["inspect",file], {status});
  check("inspect file",["inspect",file,"--pretty=false","-o","json"+i+"/recipe.json"],
    output("json"+i, "recipe.json"));
  check("binary",["inspect",file,"--binary"], {status: from === "np3" ? 0 : 1});
  check("diff JSON",["diff",file,other,"--format=json"], {status});
  // A valid cross-format text diff exits 1 when differences were found.
  check("diff text",["diff",file,other,"--no-color","--unified"], {status: 1, stdout: !status});
}
for (const [from,to] of [["np3","xmp"],["xmp","np3"]]) {
  const inputs = names.filter(n => n.endsWith("." + from));
  const files = inputs.filter(n => !fixtures[names.indexOf(n)].error).map(n => n.slice(0,-3) + to);
  const status = files.length === inputs.length ? 0 : 1;
  check("batch",["batch","input-*."+from,"-p","1","--to",to,"--engine","classic","--json","--output-dir",from],
    {status, outputDir: from, files});
  const parallel = from + "-parallel";
  check("batch",["batch","input-*."+from,"--parallel=2","-t",to,"--engine=classic","--overwrite","--output-dir",parallel],
    {status, outputDir: parallel, files});
}
const np3=names[fixtures.findIndex(f=>f.variants?.gamma)];
const xmp=names.find(n=>n.endsWith(".xmp"));
for(const [i,opts] of [["--flatten-curves"],["--overwrite=false","--flatten-curves=true","--densify-curves=false"],["--densify-curves"],["--xmp-raw-stat-transfer","--preserve-native-curve-points"],
  ["--xmp-visual-calibration"],["--xmp-raw-stat-transfer","--xmp-visual-calibration"],
  ...["auto","basic-soft","tone-hsl-soft","tone-soft","hsl-luma-soft","hsl-luma-strong","pointcurve-soft","hsl-color-restore",
    "heavy-flexible-color","color-stage-soft","color-stage-balanced","unknown"].map(mode=>["--xmp-visual-calibration-mode",mode])].entries()){
  const conflict = opts.includes("--xmp-raw-stat-transfer") && opts.includes("--xmp-visual-calibration");
  check("options",["convert",np3,"-f","np3","-t","xmp","--json","-o","opt"+i+"/p.xmp",...opts],
    {status: conflict ? 1 : 0, outputDir:"opt"+i, files: conflict ? [] : ["p.xmp"]});
}
for(const args of [["diff",xmp,xmp,"--format=json"],["diff",np3,np3],["diff",xmp,np3,"--tolerance=0.05","--format=json","--unified"]]) check("other",args);
for(const args of [["convert",xmp,"--to","bad"],
  ["convert",xmp,"--to","xmp","--json"],["convert",np3,"-t","xmp","-f","bad","--json"],
  ["batch","none*.np3","-t","xmp"],["batch","input-*.np3","-p","1","--fail-fast","--json","--output-dir","np3","-t","xmp"],
  ["batch","input-*.np3","-p","1","--continue-on-error=false","--json","--output-dir","np3","-t","xmp"],
  ["convert"],["inspect","missing.xmp"]]) check("other",args, {status: 1});
// Paths and patterns as people type them. The JSON holds every path that was selected and written.
for (const dir of dirs) {
  mkdirSync(join(dir,"paths/sub/deep"),{recursive:true});
  mkdirSync(join(dir,"paths/folder.xmp"));
  for (const name of ["a.xmp","b.xmp","UP.XMP","café 📷.xmp",".xmp","sub/a.xmp","sub/deep/a.xmp"])
    writeFileSync(join(dir,"paths",name),input(fixtures[names.indexOf(xmp)]));
}
const classic = ["-t","np3","--engine","classic","--overwrite","--json"];
// The earlier runs left an NP3 beside each preset, so caf* finds two files with the same output.
for (const [pattern,status] of [["paths/*.xmp",1],["./paths/?.xmp",0],["paths/*.XMP",0],["paths/**/a.xmp",0],["paths/s*/**/*.xmp",0],
  ["paths/[^a].xmp",0],["paths/[!a].xmp",0],["paths/[a-b].xmp",0],["paths/sub/../?.xmp",0],["./paths//a.xmp",0],["paths/caf*.xmp",0],["paths/caf*",1],
  ["paths/*/",1],["paths/[]a].xmp",1],["paths/[a.xmp",1],["paths/none*",1]]) {
  // The backslash separates folders on Windows and escapes a character elsewhere.
  for (const typed of new Set([pattern, pattern.replaceAll("/",sep)]))
    check("paths",["batch",typed,"-p","1",...classic],{status});
}
for (const [i,name] of ["./x/../out","out//","."].entries()) {
  check("paths",["batch","paths/sub/*.xmp","-p","1","--output-dir",name+"/paths"+i,...classic],{outputDir:i<2?"out/paths"+i:"paths"+i,files:["a.np3"],stdout:true});
}
for (const [name,status] of [["paths/.xmp",0],["paths/UP.XMP",0],["./paths/café 📷.xmp",0],["paths/folder.xmp",1],["paths/no/a.xmp",1]])
  check("paths",["convert",name,...classic],{status,stdout:true});
for (const [name,status] of [["paths",1],["paths/a.xmp/x.np3",1],["paths/new/x.np3",0]])
  check("paths",["convert","paths/a.xmp","-o",name,...classic],{status,stdout:true});
// The last value wins, and 1 means true.
check("paths",["convert","paths/a.xmp","-t","xmp","--json=1",...classic],{stdout:true});
console.log(Object.fromEntries(totals));
