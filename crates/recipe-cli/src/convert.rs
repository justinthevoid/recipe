use super::{Common, Format, debug, detect, log, paths, read, reason, wire, write};
use recipe_core::reverse;
use recipe_core::{ConvertOptions, convert_with_options_report};
use serde::Serialize;
use std::io::{Read, Write};
use std::{
    path::Path,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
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
        // Add like Go's Duration.Seconds, so that ties round the same way.
        format!("{:.2}s", (ms / 1000) as f64 + (ms % 1000) as f64 / 1000.)
    }
}
fn size(n: usize) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1048576 => format!("{:.1} KB", n as f64 / 1024.),
        _ => format!("{:.1} MB", n as f64 / 1048576.),
    }
}

const CLASSIC_NOTICE: &str =
    "Color matching doesn't support this preset, so it was converted setting by setting. ";

// The batch workers share one parsed copy of the embedded parameters.
static BUILTIN: LazyLock<Result<reverse::Model, String>> =
    LazyLock::new(|| reverse::Model::load(include_bytes!("../../../models/reverse-v5.bin")));

type Converted = (Vec<u8>, Option<reverse::Card>, String);

/// Pick the engine for one file. The default matches colors when it can.
/// Presets it cannot fit, and conversions with other options, use the
/// classic engine.
fn engine(
    data: &[u8],
    from: Format,
    target: Format,
    mut opts: ConvertOptions<'_>,
    path: &str,
) -> Result<Converted, String> {
    let options = ConvertOptions {
        engine: opts.engine,
        ..Default::default()
    };
    let reverse = from == Format::Xmp && target == Format::Np3 && opts == options;
    let matched = |model: &reverse::Model| {
        model
            .convert(data)
            .map(|(bytes, card)| (bytes, Some(card), reverse::WARNING.to_owned()))
            .map_err(|e| format!("reverse xmp: {e}"))
    };
    if opts.engine == "v3" || (opts.engine == "v5" && (!path.is_empty() || target == Format::Np3)) {
        let loaded;
        let model = if path.is_empty() {
            if opts.engine == "v3" {
                return Err("--engine v3 requires --model FILE".into());
            }
            BUILTIN.as_ref()?
        } else {
            let mut blob = Vec::new();
            std::fs::File::open(path)
                .and_then(|file| {
                    file.take(reverse::MAX_BYTES as u64 + 1)
                        .read_to_end(&mut blob)
                })
                .map_err(|e| {
                    if Path::new(path).is_dir() {
                        format!("read {path}: {}", super::READ_FOLDER)
                    } else {
                        format!("open {path}: {}", reason(&e))
                    }
                })?;
            loaded = reverse::Model::load(&blob)?;
            &loaded
        };
        if !reverse {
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
        return matched(model).map_err(|e| format!("conversion failed: {e}"));
    }
    if !path.is_empty() {
        return Err("--model requires --engine v3 or v5".into());
    }
    let mut reason = String::new();
    if reverse && opts.engine == "default" {
        match matched(BUILTIN.as_ref()?) {
            Ok(result) => return Ok(result),
            Err(e) => reason = format!("{CLASSIC_NOTICE}({e})\n"),
        }
    }
    if opts.engine == "classic" {
        opts.engine = "default"
    }
    let (bytes, report) = convert_with_options_report(data, from, target, opts)
        .map_err(|e| format!("conversion failed: {e}"))?;
    Ok((
        bytes,
        None,
        (reason + &report).trim_end_matches('\n').into(),
    ))
}

fn settings(c: &reverse::Card) -> (String, String) {
    let wb = c
        .kelvin
        .map_or_else(|| c.white_balance.to_string(), |v| format!("{v} K"));
    let ev = match c.ev_thirds {
        0 => "0".into(),
        n if n % 3 == 0 => format!("{:+}", n / 3),
        n => format!("{n:+}/3"),
    };
    (wb, ev)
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
        r.output = match out {
            Output::File(Some(ref path), _) if !path.is_empty() => path.clone(),
            Output::Dir(Some(dir)) if !dir.is_empty() => {
                let name = Path::new(input).file_name().unwrap_or_default();
                let name = paths::with_format(&name.to_string_lossy(), target.name());
                paths::join(dir, &name)
            }
            _ => paths::with_format(input, target.name()),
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
        debug(
            verbose,
            "detected format",
            &[("format", from.name()), ("file", input)],
        );
        debug(verbose, "reading input", &[("file", input)]);
        let data = read(input).map_err(|e| format!("failed to read input file: {e}"))?;
        debug(
            verbose,
            "parsing file",
            &[("format", from.name()), ("file", input)],
        );
        debug(
            verbose,
            "converting formats",
            &[("from", from.name()), ("to", target.name())],
        );
        let path = match out {
            Output::File(_, model) => model,
            Output::Dir(_) => "",
        };
        let (bytes, card, note) = engine(&data, from, target, opts, path)?;
        // The batch summary lists the camera settings of every card.
        if batch && card.is_some() {
        } else if card.is_some() || batch || note.starts_with(CLASSIC_NOTICE) {
            r.warnings = note.lines().map(String::from).collect()
        } else if !note.is_empty() {
            err!("{note}")
        }
        debug(verbose, "generating output", &[("format", target.name())]);
        debug(verbose, "writing output", &[("file", &r.output)]);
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
    if r.success {
        log(
            verbose,
            "INFO",
            "conversion completed",
            &[
                ("file", &r.output),
                ("duration_ms", &r.duration_ms.to_string()),
                ("from", &r.source_format),
                ("to", &r.target_format),
            ],
        )
    }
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
        out!("{}", wire::json(&r, true)?)
    } else if r.success {
        out!(
            "✓ Converted {} → {} ({}, {})",
            r.input,
            r.output,
            size(r.file_size_bytes),
            duration(r.duration_ms)
        );
        if let Some(c) = &r.card {
            let (wb, ev) = settings(c);
            out!(
                "Recipe card — {}\n  White balance  {wb}\n  Exposure compensation  {ev} EV\n  Active D-Lighting  {}",
                c.name,
                c.active_d_lighting
            );
        }
        if !r.warnings.is_empty() {
            err!("⚠ {} warning(s):", r.warnings.len());
            for warning in &r.warnings {
                err!("  - {warning}")
            }
        }
    } else {
        err!("✗ Error converting {}: {}", r.input, r.error)
    }
    if r.success { Ok(()) } else { Err(r.error) }
}
/// Zero and below mean one worker per CPU. Workers are never more than the files,
/// or than 256, because these are system threads and starting too many can fail.
fn worker_count(parallel: i64, files: usize) -> usize {
    let workers = if parallel > 0 {
        parallel.min(256) as usize
    } else {
        std::thread::available_parallelism().map_or(1, usize::from)
    };
    workers.min(files)
}
pub fn batch(
    c: &Common,
    dir: Option<String>,
    parallel: i64,
    fail_fast: bool,
    json: bool,
    verbose: bool,
    engine: &str,
) -> Result<(), String> {
    let target = c.to.parse()?;
    let files = paths::glob(&c.input)
        .map_err(|()| "invalid glob pattern: syntax error in pattern".to_owned())?;
    if files.is_empty() {
        return Err(format!("no files match pattern: {}", c.input));
    }
    let start = Instant::now();
    let index = AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut results = Vec::with_capacity(files.len());
    std::thread::scope(|scope| {
        for _ in 0..worker_count(parallel, files.len()) {
            let tx = tx.clone();
            let files = &files;
            let dir = &dir;
            let index = &index;
            scope.spawn(move || {
                while let Some(path) = files.get(index.fetch_add(1, Ordering::Relaxed)) {
                    let result = convert(
                        c,
                        path,
                        target,
                        Output::Dir(dir.as_deref()),
                        ConvertOptions {
                            engine,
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
                let _ = write!(
                    std::io::stderr(),
                    "\rProcessing {}/{} files...",
                    results.len(),
                    files.len()
                );
            }
        }
    });
    if !json {
        let _ = write!(std::io::stderr(), "\r\x1b[K");
    }
    let total = results.len();
    let success_count = results.iter().filter(|r| r.success).count();
    let error_count = total - success_count;
    let duration_ms = start.elapsed().as_millis();
    for r in &results {
        for warning in &r.warnings {
            err!("{}: {warning}", r.input)
        }
    }
    if json {
        out!(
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
        out!(
            "✓ Converted {total} files: {success_count} success, {error_count} errors ({} total)",
            duration(duration_ms)
        );
        let mut heading = "Recipe cards. Set these on the camera too:\n";
        for r in &results {
            if let Some(c) = &r.card {
                let _ = write!(std::io::stdout(), "{heading}");
                heading = "";
                let (wb, ev) = settings(c);
                out!(
                    "  {}: white balance {wb}, exposure compensation {ev} EV, Active D-Lighting {}",
                    r.output,
                    c.active_d_lighting
                )
            }
        }
        if error_count > 0 {
            err!("\nErrors:");
            for r in results.iter().filter(|r| !r.success) {
                err!("  - {}: {}", r.input, r.error)
            }
        }
    }
    if error_count > 0 {
        Err(format!("batch completed with {error_count} errors"))
    } else {
        Ok(())
    }
}

#[test]
fn sizes_and_durations() {
    for (bytes, want) in [
        (0, "0 B"),
        (1023, "1023 B"),
        (1024, "1.0 KB"),
        (1234, "1.2 KB"),
        (1048576, "1.0 MB"),
        (1572864, "1.5 MB"),
    ] {
        assert_eq!(size(bytes), want);
    }
    for (ms, want) in [
        (0, "0ms"),
        (999, "999ms"),
        (1000, "1.00s"),
        (1500, "1.50s"),
        (2345, "2.34s"),
    ] {
        assert_eq!(duration(ms), want);
    }
}

#[test]
fn workers_never_outnumber_files() {
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    for (parallel, files, want) in [
        (1, 20, 1),
        (4, 20, 4),
        (8, 3, 3),
        (i64::MAX, 3, 3),
        (i64::MAX, 1000, 256),
        (0, cpus + 1, cpus),
        (-5, cpus + 1, cpus),
        (0, 1, 1),
    ] {
        assert_eq!(worker_count(parallel, files), want, "{parallel} {files}");
    }
}
