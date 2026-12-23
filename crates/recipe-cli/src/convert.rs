use super::{Common, Format, debug, detect, read, wire, write};
use recipe_core::reverse;
use recipe_core::{ConvertOptions, convert_with_options_report};
use serde::Serialize;
use std::io::Read;
use std::{
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

#[derive(Default, Serialize)]
struct Conversion {
    input: String,
    output: String,
    source_format: String,
    target_format: String,
    success: bool,
    duration_ms: u128,
    #[serde(skip_serializing_if = "zero")]
    file_size_bytes: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    card: Option<reverse::Card>,
    #[serde(skip_serializing_if = "String::is_empty")]
    error: String,
}
fn zero(n: &usize) -> bool {
    *n == 0
}
#[derive(Serialize)]
struct Batch {
    batch: bool,
    total: usize,
    success_count: usize,
    error_count: usize,
    duration_ms: u128,
    results: Vec<Conversion>,
}
fn duration(ms: u128) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else {
        format!("{:.2}s", ms as f64 / 1000.)
    }
}
fn size(n: usize) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1048576 => format!("{:.1} KB", n as f64 / 1024.),
        _ => format!("{:.1} MB", n as f64 / 1048576.),
    }
}

enum Output<'a> {
    File(Option<String>, &'a str),
    Dir(Option<&'a str>),
}
fn convert(
    c: &Common,
    input: &str,
    target: Format,
    out: Output<'_>,
    opts: ConvertOptions<'_>,
    verbose: bool,
) -> Conversion {
    let start = Instant::now();
    let mut r = Conversion {
        input: input.into(),
        target_format: c.to.clone(),
        ..Default::default()
    };
    let batch = matches!(out, Output::Dir(_));
    let attempt = || -> Result<(), String> {
        let from = if c.from.is_empty() {
            detect(input).map_err(|e| format!("auto-detect failed: {e}"))?
        } else {
            if !batch {
                r.source_format.clone_from(&c.from)
            }
            c.from
                .parse()
                .map_err(|e| format!("invalid source format: {e}"))?
        };
        r.source_format = from.name().into();
        let base = Path::new(input).with_extension(target.name());
        r.output = match out {
            Output::File(Some(ref path), _) if !path.is_empty() => path.clone(),
            Output::Dir(Some(dir)) if !dir.is_empty() => Path::new(dir)
                .join(base.file_name().unwrap_or_default())
                .to_string_lossy()
                .into_owned(),
            _ => base.to_string_lossy().into_owned(),
        };
        if !c.overwrite && Path::new(&r.output).exists() {
            return Err(if batch {
                "file already exists".into()
            } else {
                format!(
                    "output file already exists: {} (use --overwrite to replace)",
                    r.output
                )
            });
        }
        debug(verbose, &format!("reading input file={input}"));
        let data = read(input).map_err(|e| format!("failed to read input file: {e}"))?;
        debug(
            verbose,
            &format!(
                "converting formats from={} to={}",
                from.name(),
                target.name()
            ),
        );
        let path = match out {
            Output::File(_, model) => model,
            Output::Dir(_) => "",
        };
        let (bytes, card) = if opts.engine == "v3"
            || (opts.engine == "v5" && (!path.is_empty() || target == Format::Np3))
        {
            if path.is_empty() {
                return Err(format!("--engine {} requires --model FILE", opts.engine));
            }
            let mut blob = Vec::new();
            std::fs::File::open(path)
                .and_then(|file| {
                    file.take(reverse::MAX_BYTES as u64 + 1)
                        .read_to_end(&mut blob)
                })
                .map_err(|e| format!("open {path}: {e}"))?;
            let model = reverse::Model::load(&blob)?;
            if from != Format::Xmp
                || target != Format::Np3
                || opts
                    != (ConvertOptions {
                        engine: opts.engine,
                        ..Default::default()
                    })
            {
                return Err(format!(
                    "conversion failed: validate {}: engine {} requires XMP→NP3 without other conversion options",
                    target.name(),
                    opts.engine
                ));
            }
            if model.engine() != opts.engine {
                return Err(format!(
                    "conversion failed: reverse model does not match engine {}",
                    opts.engine
                ));
            }
            let (bytes, card) = model
                .convert(&data)
                .map_err(|e| format!("conversion failed: reverse xmp: {e}"))?;
            r.warnings.push(reverse::WARNING.into());
            (bytes, Some(card))
        } else {
            if !path.is_empty() {
                return Err("--model requires --engine v3 or v5".into());
            }
            let (bytes, report) = convert_with_options_report(&data, from, target, opts)
                .map_err(|e| format!("conversion failed: {e}"))?;
            if batch {
                r.warnings = report.lines().map(String::from).collect()
            } else if !report.is_empty() {
                eprintln!("{report}")
            }

            (bytes, None)
        };
        debug(verbose, &format!("writing output file={}", r.output));
        write(&r.output, &bytes)?;
        r.file_size_bytes = bytes.len();
        r.card = card;
        Ok(())
    };
    match attempt() {
        Ok(()) => r.success = true,
        Err(e) => r.error = e,
    }
    r.duration_ms = start.elapsed().as_millis();
    r
}
pub fn single(
    c: &Common,
    path: Option<String>,
    opts: ConvertOptions<'_>,
    model: &str,
    json: bool,
    verbose: bool,
) -> Result<(), String> {
    let r = convert(
        c,
        &c.input,
        c.to.parse()?,
        Output::File(path, model),
        opts,
        verbose,
    );
    if json {
        println!("{}", wire::json(&r, true)?)
    } else if r.success {
        println!(
            "✓ Converted {} → {} ({}, {})",
            r.input,
            r.output,
            size(r.file_size_bytes),
            duration(r.duration_ms)
        );
        if let Some(c) = &r.card {
            let wb = c
                .kelvin
                .map_or_else(|| c.white_balance.to_string(), |v| format!("{v} K"));
            let ev = match c.ev_thirds {
                0 => "0".into(),
                n if n % 3 == 0 => format!("{:+}", n / 3),
                n => format!("{n:+}/3"),
            };
            println!(
                "Zf recipe card — {}\n  White balance  {wb}\n  Exposure compensation  {ev} EV\n  Active D-Lighting  {}",
                c.name, c.active_d_lighting
            );
            eprintln!("⚠ 1 warning(s):\n  - {}", reverse::WARNING)
        }
    } else {
        eprintln!("✗ Error converting {}: {}", r.input, r.error)
    }
    if r.success { Ok(()) } else { Err(r.error) }
}
pub fn batch(
    c: &Common,
    dir: Option<String>,
    parallel: i32,
    fail_fast: bool,
    json: bool,
    verbose: bool,
) -> Result<(), String> {
    let target = c.to.parse()?;
    // filepath.Glob treats repeated stars as a single wildcard within a
    // component. Rust's glob would otherwise recurse into subdirectories.
    let mut pattern = c.input.clone();
    while pattern.contains("**") {
        pattern = pattern.replace("**", "*");
    }
    let files: Vec<_> = glob::glob_with(
        &pattern,
        glob::MatchOptions {
            require_literal_separator: true,
            ..Default::default()
        },
    )
    .map_err(|_| "invalid glob pattern: syntax error in pattern")?
    .filter_map(Result::ok)
    .collect();
    if files.is_empty() {
        return Err(format!("no files match pattern: {}", c.input));
    }
    let start = Instant::now();
    let workers = if parallel > 0 {
        parallel as usize
    } else {
        std::thread::available_parallelism().map_or(1, usize::from)
    };
    let index = AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut results = Vec::with_capacity(files.len());
    std::thread::scope(|scope| {
        for _ in 0..workers.min(files.len()) {
            let tx = tx.clone();
            let files = &files;
            let dir = &dir;
            let index = &index;
            scope.spawn(move || {
                while let Some(path) = files.get(index.fetch_add(1, Ordering::Relaxed)) {
                    let result = convert(
                        c,
                        &path.to_string_lossy(),
                        target,
                        Output::Dir(dir.as_deref()),
                        ConvertOptions {
                            disable_xmp_visual_calibration: c.xmp_raw_stat_transfer,
                            ..Default::default()
                        },
                        verbose,
                    );
                    let failed = !result.success;
                    if tx.send(result).is_err() || (failed && fail_fast) {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for r in rx {
            results.push(r);
            if !json {
                eprint!("\rProcessing {}/{} files...", results.len(), files.len())
            }
        }
    });
    if !json {
        eprint!("\r\x1b[K")
    }
    let total = results.len();
    let success_count = results.iter().filter(|r| r.success).count();
    let error_count = total - success_count;
    let duration_ms = start.elapsed().as_millis();
    for r in &results {
        for warning in &r.warnings {
            eprintln!("{}: {warning}", r.input)
        }
    }
    if json {
        println!(
            "{}",
            wire::json(
                &Batch {
                    batch: true,
                    total,
                    success_count,
                    error_count,
                    duration_ms,
                    results
                },
                true
            )?
        )
    } else {
        println!(
            "✓ Converted {total} files: {success_count} success, {error_count} errors ({} total)",
            duration(duration_ms)
        );
        if error_count > 0 {
            eprintln!("\nErrors:");
            for r in results.iter().filter(|r| !r.success) {
                eprintln!("  - {}: {}", r.input, r.error)
            }
        }
    }
    if error_count > 0 {
        Err(format!("batch completed with {error_count} errors"))
    } else {
        Ok(())
    }
}
