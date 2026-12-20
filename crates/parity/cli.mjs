import { spawnSync } from "node:child_process";
import assert from "node:assert/strict";
import { join, extname } from "node:path";
import { readFileSync, writeFileSync, mkdirSync, readdirSync, statSync } from "node:fs";
import { fixtures, input, buildCli, temp } from "./common.mjs";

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
    .replace(/(\d+ms|\d+\.\d{2}s)(?=( total)?\)\n$)/,"<duration>"));
}

function equal(a,b,where) {
  if (a.equals(b)) return;
  const i = a.findIndex((v,i) => v !== b[i]);
  const start = Math.max(0, (i<0 ? a.length : i) - 30);
  throw Error(where + " at byte " + (i<0 ? a.length : i) +
    "\nGo   " + JSON.stringify(a.subarray(start,start+110).toString()) +
    "\nRust " + JSON.stringify(b.subarray(start,start+110).toString()));
}
function check(label,args,outputDir) {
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
    assert.equal(b.status,a.status);
    const normalize = bytes => args.includes("--binary") ? bytes : stable(bytes,args[0]);
    equal(normalize(a.stdout),normalize(b.stdout),"stdout");
    assert.deepEqual([...a.files.keys()],[...b.files.keys()]);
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

for (const cmd of [[],["help","convert"],["--version"],["--help"],...["convert","batch","inspect","diff","completion",
  "completion bash","completion fish","completion zsh","completion powershell"].map(s=>[...s.split(" "),"--help"])]) check("usage",cmd);
for (const shell of ["bash","fish","powershell","zsh"]) {
  for (const bin of bins) {
    const result=spawnSync(bin,["completion",shell,"--no-descriptions"],{cwd:temp});
    assert.equal(result.status,0);
    assert.match(result.stdout.toString(),/recipe/);
  }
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
  check("convert",["convert",file,"--to",to,"--json","--output","out"+i+"/preset."+to],"out"+i);
  check("roundtrip",["convert",file,"-t",from,"-o","round"+i+"/preset."+from],"round"+i);
  check("inspect",["inspect",file]);
  check("inspect file",["inspect",file,"--pretty=false","-o","json"+i+"/recipe.json"],"json"+i);
  check("binary",["inspect",file,"--binary"]);
  check("diff JSON",["diff",file,other,"--format=json"]);
  check("diff text",["diff",file,other,"--no-color","--unified"]);
}
for (const [from,to] of [["np3","xmp"],["xmp","np3"]]) {
  check("batch",["batch","input-*."+from,"-p","1","--to",to,"--json","--output-dir",from],from);
  check("batch",["batch","input-*."+from,"--parallel=2","-t",to,"--overwrite","--output-dir",from],from);
}
const np3=names[fixtures.findIndex(f=>f.variants?.gamma)];
const xmp=names.find(n=>n.endsWith(".xmp"));
for(const [i,opts] of [["--flatten-curves"],["--overwrite=false","--flatten-curves=true","--densify-curves=false"],["--densify-curves"],["--xmp-raw-stat-transfer","--preserve-native-curve-points"],
  ["--xmp-visual-calibration"],["--xmp-raw-stat-transfer","--xmp-visual-calibration"],
  ...["auto","basic-soft","tone-hsl-soft","tone-soft","hsl-luma-soft","hsl-luma-strong","pointcurve-soft","hsl-color-restore",
    "heavy-flexible-color","color-stage-soft","color-stage-balanced","unknown"].map(mode=>["--xmp-visual-calibration-mode",mode])].entries()){
  check("options",["convert",np3,"-f","np3","-t","xmp","--json","-o","opt"+i+"/p.xmp",...opts],"opt"+i);
}
for(const args of [["diff",xmp,xmp,"--format=json"],["diff",np3,np3],["diff",xmp,np3,"--tolerance=0.05","--format=json","--unified"],["convert",xmp,"--to","bad"],
  ["convert",xmp,"--to","xmp","--json"],["convert",np3,"-t","xmp","-f","bad","--json"],
  ["batch","none*.np3","-t","xmp"],["batch","input-*.np3","-p","1","--fail-fast","--json","--output-dir","np3","-t","xmp"],
  ["convert"],["inspect","missing.xmp"]]) check("other",args);
console.log(Object.fromEntries(totals));
