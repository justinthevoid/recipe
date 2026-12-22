# Reverse v5 handoff

The existing CLIs and WASM adapters accept a separate local v5 model.
The default conversion, forward v5 and reverse v3 are still available.
See [the binary and feature layouts](docs/reverse-model.md#reverse-v5).

## Coordinator export

Run this in PowerShell 7 in the private research directory containing
`export_v5.py` and its existing `run.ps1`. Keep the two output files there
until verification. The script restores the five frozen networks, reads the
selected neutral training chart and camera fields, and rejects changed
inputs or an existing output. It never trains a replacement. Only the
model is suitable for distribution.

```powershell
$ErrorActionPreference = 'Stop'
$scriptHash = 'b03f4489e67ac5954b86647e6b6d5355162cfee8e8155e0f513ad7e33ca29626'
if ((Get-FileHash ./export_v5.py -Algorithm SHA256).Hash -ne $scriptHash) { throw 'Exporter changed' }
$model = Join-Path $PWD 'reverse-v5.bin'
$check = Join-Path $PWD 'reverse-v5.check'
$log = pwsh -NoProfile -File ./run.ps1 export_v5.py $model
if ($LASTEXITCODE) { throw 'Export failed' }
$expected = ($log | Select-String '^Model SHA256 ([0-9a-f]{64})$').Matches.Groups[1].Value
if (!$expected -or (Get-Item $model).Length -ne 5570392 -or
    (Get-FileHash $model -Algorithm SHA256).Hash -ne $expected) { throw 'Model mismatch' }
pwsh -NoProfile -File ./run.ps1 export_v5.py $model --verify-only --check-data $check
if ($LASTEXITCODE -or (Get-Item $check).Length -ne 1919104) { throw 'Verification failed' }
$env:RECIPE_V5_MODEL = $model
$env:RECIPE_V5_CHECK = $check
```

The first authorized run establishes the whole-file SHA-256. Record
`$expected` for the reviewed release. No trained digest was available
when writing this port. Verification reconstructs the bytes from the
pinned sources and requires an exact match, including the trailing
payload digest. To repeat verification without writing private data,
omit `--check-data $check`.

## Private parity

In the same shell, switch to the converter worktree. The tests require
the model digest, exact length and trailing SHA-256 of the check bundle.
The middle contains 20 binary64 rows. Each row stores 1,102 emulator
inputs, 41 initial slider values, a Clarity step, 3,600 RGB targets, 46
frozen controls and four camera settings. All arrays use little-endian
row-major order. Keep the check bundle out of the repository.

```powershell
go test -v -count=1 -timeout 30m -run '^TestV5Private$' ./internal/reverse
if ($LASTEXITCODE) { throw 'Go parity failed' }
cargo test --locked --release --manifest-path crates/Cargo.toml -p recipe-core --lib v5_private -- --nocapture
if ($LASTEXITCODE) { throw 'Rust parity failed' }
```

Compare the printed aggregate integer SHA-256 values across languages.
Each test checks every look separately. Maximum absolute error per
corrected RGB component must be at most 0.00005. The CPU solver and CUDA
reference can choose different integer controls. Evaluate both control
sets through the same projected NP3 bank with their own camera settings.
Require mean ΔE00 ≤ 0.5, p95 ≤ 1 and p99 ≤ 2 on each 3,600-row chart,
using unit factors and nearest-rank percentiles. Require identical Kelvin,
tint and ADL and allow one third of a stop of EV difference. These
engineering tolerances do not establish photographic accuracy.

After review, copy only the model. The copy below refuses to replace a file.

```powershell
$dest = Join-Path $PWD 'models/reverse-v5.bin'
[IO.File]::Copy($model, $dest, $false)
if ((Get-FileHash $dest -Algorithm SHA256).Hash -ne $expected) { throw 'Copy mismatch' }
```

Time the release model and verify the NP3 and card together in NX before
merging. The private tests supply the numeric inputs directly. They do
not exercise private XMP parsing or a camera.

## Synthetic checks

```sh
go test -count=1 ./...
cargo test --locked --manifest-path crates/Cargo.toml
node crates/parity/cli.mjs --reverse-only
node crates/parity/wasm.mjs --reverse-only
node crates/parity/wasm.mjs --time-reverse-v5
```

The three synthetic XMPs cover inherited WB, fixed WB and gray mixing.
The 12-row model is generated from seed 12345 in each test runner.
The target fixture comes from the Python networks on CPU with those
synthetic weights and rows. Both ports require RGB agreement within
0.000002. The Node tests compare cards and NP3 bytes across languages.
The timing command uses a separate 3,600-row synthetic model and the
first XMP, with eight Rust workers. Its model SHA-256 is
`c076719db620649800b8075a316a70275caf2ce1c41eaf4498d41e6855d6663b`.

On this Windows host the three full-size synthetic CLI runs took
2.85, 5.93 and 5.29 seconds in Go and 2.09, 2.30 and 2.62 seconds in
release Rust. The first sample took 1.58 seconds in Rust WASM with
eight Node workers and 29.88 seconds in Go WASM. Timings include model
decoding and NP3 packing. Browser and trained-model timings remain open.
