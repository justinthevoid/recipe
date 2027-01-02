use super::{Common, Format, debug, detect, log, paths, read, reason, wire, write};
use recipe_core::reverse;
use recipe_core::{ConvertOptions, convert_with_options_report};
use serde::Serialize;
use std::io::{Read, Write};
use std::{
    collections::hash_map::Entry,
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

const NIKON_NOTICE: &str =
    "This preset is for Nikon's Flexible Color profile, so it was converted setting by setting.";

const LOOK_NOTICE: &str = "Recipe can't match the whole look for this Picture Control, so it was converted setting by setting. ";
const TABLE_ERROR: &str = "this preset was made from an NP3, and its colors are in a table that can't be converted back. Use the original NP3";

// The batch workers share one parsed copy of the embedded parameters.
static BUILTIN: LazyLock<Result<reverse::Model, String>> =
    LazyLock::new(|| reverse::Model::load(include_bytes!("../../../models/reverse-v5.bin")));

type Converted = (Vec<u8>, Option<reverse::Card>, String);

/// Pick the engine for one file. The default matches colors when it can.
/// Presets it cannot fit, and conversions with other options, use the
/// classic engine. No engine can read the table in a preset that v5 made from
/// an NP3.
fn engine(
    data: &[u8],
    from: Format,
    target: Format,
    mut opts: ConvertOptions<'_>,
    path: &str,
) -> Result<Converted, String> {
    if from == Format::Xmp && target == Format::Np3 && recipe_core::xmp::has_nikon_table(data) {
        return Err(format!("conversion failed: {TABLE_ERROR}"));
    }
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
        // Recipe writes this profile when it turns an NP3 into an XMP. The
        // sliders are then the camera's own, and matching would take them for
        // changes to Adobe's colors.
        if recipe_core::xmp::parse(data)
            .is_ok_and(|r| r.camera_profile_name == "Camera Flexible Color")
        {
            reason = format!("{NIKON_NOTICE}\n");
        } else {
            match matched(BUILTIN.as_ref()?) {
                Ok(result) => return Ok(result),
                Err(e) => reason = format!("{CLASSIC_NOTICE}({e})\n"),
            }
        }
    }
    if from == Format::Np3 && target == Format::Xmp && opts == options && opts.engine == "default" {
        let look = ConvertOptions {
            engine: "v5",
            ..Default::default()
        };
        match convert_with_options_report(data, from, target, look) {
            Ok((bytes, report)) => return Ok((bytes, None, report)),
            Err(e) => reason = format!("{LOOK_NOTICE}({e})\n"),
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
    /// The folder, and the earlier file in the batch with the same output.
    Dir(Option<&'a str>, Option<&'a str>),
}
fn batch_output(dir: Option<&str>, input: &str, target: Format) -> String {
    match dir {
        Some(dir) if !dir.is_empty() => {
            let name = Path::new(input).file_name().unwrap_or_default();
            let name = paths::with_format(&name.to_string_lossy(), target.name());
            paths::join(dir, &name)
        }
        _ => paths::with_format(input, target.name()),
    }
}
/// For each file, the earlier one that has the same output. Only the first is
/// converted. Files without a known format have no output.
fn same_outputs<'a>(
    c: &Common,
    dir: Option<&str>,
    files: &'a [String],
    target: Format,
) -> Vec<Option<&'a str>> {
    let mut first = std::collections::HashMap::new();
    files
        .iter()
        .map(|file| {
            if c.from.is_empty() && detect(file).is_err() {
                return None;
            }
            let mut output = batch_output(dir, file, target);
            // These systems treat A.np3 and a.np3 as one file.
            if cfg!(any(windows, target_os = "macos")) {
                output = output.to_lowercase()
            }
            match first.entry(output) {
                Entry::Occupied(e) => Some(*e.get()),
                Entry::Vacant(e) => {
                    e.insert(file.as_str());
                    None
                }
            }
        })
        .collect()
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
    let batch = matches!(out, Output::Dir(..));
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
            Output::File(..) => paths::with_format(input, target.name()),
            Output::Dir(dir, _) => batch_output(dir, input, target),
        };
        if let Output::Dir(_, Some(first)) = out {
            return Err(format!("{first} has the same output file"));
        }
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
            Output::Dir(..) => "",
        };
        let (bytes, card, note) = engine(&data, from, target, opts, path)?;
        // The batch summary lists the camera settings of every card.
        if batch && card.is_some() {
        } else if card.is_some()
            || batch
            || note.starts_with(CLASSIC_NOTICE)
            || note.starts_with(LOOK_NOTICE)
        {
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
    let taken = same_outputs(c, dir.as_deref(), &files, target);
    let index = AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut results = Vec::with_capacity(files.len());
    std::thread::scope(|scope| {
        for _ in 0..worker_count(parallel, files.len()) {
            let tx = tx.clone();
            let files = &files;
            let taken = &taken;
            let dir = &dir;
            let index = &index;
            scope.spawn(move || {
                loop {
                    let i = index.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = files.get(i) else { break };
                    let result = convert(
                        c,
                        path,
                        target,
                        Output::Dir(dir.as_deref(), taken[i]),
                        ConvertOptions {
                            engine,
                            disable_xmp_visual_calibration: c.xmp_raw_stat_transfer,
                            ..Default::default()
                        },
                        verbose,
                    );
                    if fail_fast && !result.success {
                        // End the shared queue before reporting the error. In-flight files finish.
                        index.store(files.len(), Ordering::Relaxed);
                    }
                    if tx.send(result).is_err() {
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
