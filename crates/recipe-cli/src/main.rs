#![forbid(unsafe_code)]
use clap::{Args, CommandFactory, Parser, Subcommand, builder::BoolishValueParser};
use recipe_core::{Format, UniversalRecipe, wire};
use std::{
    fs, io,
    io::{IsTerminal, Write},
    path::Path,
    process::ExitCode,
    time::SystemTime,
};

// println! and eprintln! panic when the reader has gone away, for example
// `recipe inspect a.np3 | head -1`. The conversion must finish anyway.
macro_rules! out {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}
macro_rules! err {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

mod convert;
mod diff;
mod inspect;
mod paths;
mod timestamp;

const VERSION: &str = "Recipe CLI v3.0.0-beta.2";
#[derive(Parser)]
#[command(name="recipe",override_help=include_str!("../help/root.txt"),disable_help_subcommand=false,args_override_self=true)]
struct Cli {
    #[arg(short, long, global = true, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
    verbose: bool,
    #[arg(long, global = true, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
    json: bool,
    #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
    version: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Convert a preset file between formats
    #[command(override_help=include_str!("../help/convert.txt"))]
    Convert {
        #[command(flatten)]
        common: Common,
        #[arg(short, long, allow_hyphen_values = true)]
        output: Option<String>,
        #[arg(long, default_value = "default")]
        engine: String,
        #[arg(long, default_value = "")]
        model: String,
        #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
        flatten_curves: bool,
        #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
        densify_curves: bool,
        #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
        preserve_native_curve_points: bool,
        #[arg(long, hide = true, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
        xmp_visual_calibration: bool,
        #[arg(long, hide = true, default_value = "")]
        xmp_visual_calibration_mode: String,
    },
    /// Convert multiple files in batch using glob patterns
    #[command(override_help=include_str!("../help/batch.txt"))]
    Batch {
        #[command(flatten)]
        common: Common,
        #[arg(long, allow_hyphen_values = true)]
        output_dir: Option<String>,
        #[arg(long, default_value = "default")]
        engine: String,
        #[arg(short, long, default_value_t = 0, allow_negative_numbers = true)]
        parallel: i64,
        #[arg(long, action=clap::ArgAction::Set, default_value_t=true, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true")]
        continue_on_error: bool,
        #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
        fail_fast: bool,
    },
    /// Extract parameters as JSON or binary hex dump
    #[command(override_help=include_str!("../help/inspect.txt"))]
    Inspect {
        file: String,
        #[arg(short, long, allow_hyphen_values = true)]
        output: Option<String>,
        // Go accepts --pretty=false but always writes indented JSON.
        #[arg(long,default_value_t=true,value_parser=BoolishValueParser::new(), num_args=0..=1,require_equals=true,default_missing_value="true")]
        pretty: bool,
        #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
        binary: bool,
    },
    /// Compare parameters between two presets
    #[command(override_help=include_str!("../help/diff.txt"))]
    Diff {
        file1: String,
        file2: String,
        #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
        unified: bool,
        #[arg(long, default_value = "text")]
        format: String,
        #[arg(long, default_value_t = 0.001, allow_negative_numbers = true)]
        tolerance: f64,
        #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
        no_color: bool,
    },
    /// Generate completion for a shell
    #[command(override_help=include_str!("../help/completion.txt"))]
    Completion {
        #[command(subcommand)]
        shell: Option<Shell>,
    },
}
#[derive(Subcommand)]
enum Shell {
    #[command(override_help=include_str!("../help/completion-bash.txt"))]
    Bash(Completion),
    #[command(override_help=include_str!("../help/completion-zsh.txt"))]
    Zsh(Completion),
    #[command(override_help=include_str!("../help/completion-fish.txt"))]
    Fish(Completion),
    #[command(override_help=include_str!("../help/completion-powershell.txt"))]
    Powershell(Completion),
}
#[derive(Args)]
struct Completion {
    #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
    no_descriptions: bool,
}
#[derive(Args)]
struct Common {
    input: String,
    #[arg(short, long)]
    to: String,
    #[arg(short, long, default_value = "")]
    from: String,
    #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
    overwrite: bool,
    #[arg(long, action=clap::ArgAction::Set, value_parser=BoolishValueParser::new(), num_args=0..=1, require_equals=true, default_missing_value="true", default_value_t=false)]
    xmp_raw_stat_transfer: bool,
}

fn complete(shell: Shell) -> Result<(), String> {
    use clap_complete::Shell as Target;
    let (target, opts) = match shell {
        Shell::Bash(o) => (Target::Bash, o),
        Shell::Zsh(o) => (Target::Zsh, o),
        Shell::Fish(o) => (Target::Fish, o),
        Shell::Powershell(o) => (Target::PowerShell, o),
    };
    let mut cmd = Cli::command();
    if opts.no_descriptions {
        for sub in cmd.get_subcommands_mut() {
            *sub = sub.clone().about(None).long_about(None);
        }
    }
    let mut script = vec![];
    clap_complete::generate(target, &mut cmd, "recipe", &mut script);
    print(&script)
}
fn detect(file: &str) -> Result<Format, String> {
    let name = Path::new(file)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    match name.rsplit_once('.').map(|(_, ext)| ext.to_lowercase()) {
        Some(ext) => ext
            .parse()
            .map_err(|_| format!("unknown file format: .{ext} (expected .np3 or .xmp)")),
        None => Err("file has no extension (expected .np3 or .xmp)".into()),
    }
}
/// Write to stdout. A reader that stopped early is not an error.
fn print(bytes: &[u8]) -> Result<(), String> {
    let mut stdout = io::stdout();
    // The Windows console takes only UTF-8, and a preset name can be anything.
    let result = if cfg!(windows) && stdout.is_terminal() {
        stdout.write_all(String::from_utf8_lossy(bytes).as_bytes())
    } else {
        stdout.write_all(bytes)
    };
    match result.and_then(|()| stdout.flush()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            Err(format!("write /dev/stdout: {}", reason(&e)))
        }
        _ => Ok(()),
    }
}
/// The system's message in the form that Go prints.
fn reason(e: &io::Error) -> String {
    let mut text = e.to_string();
    if let Some(i) = text.rfind(" (os error ") {
        text.truncate(i)
    }
    if !cfg!(windows)
        && let Some(first) = text.get_mut(..1)
    {
        first.make_ascii_lowercase()
    }
    text
}
// Windows only says that access is denied when a file is really a folder.
const READ_FOLDER: &str = if cfg!(windows) {
    "Incorrect function."
} else {
    "is a directory"
};
const NOT_A_FOLDER: &str = if cfg!(windows) {
    "The system cannot find the path specified."
} else {
    "not a directory"
};
fn read(file: &str) -> Result<Vec<u8>, String> {
    fs::read(file).map_err(|e| {
        if Path::new(file).is_dir() {
            format!("read {file}: {READ_FOLDER}")
        } else {
            format!("open {file}: {}", reason(&e))
        }
    })
}
fn write(path: &str, data: &[u8]) -> Result<(), String> {
    if let Some(dir) = Path::new(path).parent() {
        fs::create_dir_all(dir).map_err(|e| {
            let file = dir.ancestors().find(|p| p.is_file());
            let (path, reason) = file.map_or((dir, reason(&e)), |p| (p, NOT_A_FOLDER.into()));
            format!(
                "failed to create output directory: mkdir {}: {reason}",
                paths::clean(path)
            )
        })?
    }
    fs::write(path, data).map_err(|e| {
        let reason = if Path::new(path).is_dir() {
            "is a directory".into()
        } else {
            reason(&e)
        };
        format!("failed to write output file: open {path}: {reason}")
    })
}
/// One line of `--verbose` output on stderr, in the format of Go's log/slog.
fn log(enabled: bool, level: &str, msg: &str, fields: &[(&str, &str)]) {
    if !enabled {
        return;
    }
    let mut line = format!(
        "time={} level={level}",
        timestamp::rfc3339(SystemTime::now(), true)
    );
    for (key, value) in [("msg", msg)].iter().chain(fields) {
        let plain = !value.is_empty()
            && !value.contains(|c: char| c == '"' || c == '=' || c == ' ' || c.is_control());
        if plain {
            line += &format!(" {key}={value}")
        } else {
            line += &format!(" {key}={value:?}")
        }
    }
    err!("{line}")
}
fn debug(enabled: bool, msg: &str, fields: &[(&str, &str)]) {
    log(enabled, "DEBUG", msg, fields)
}
fn run(args: Cli) -> Result<bool, String> {
    use Command::*;
    if args.version {
        out!("{VERSION}");
        return Ok(true);
    }
    let Some(cmd) = args.command else {
        print(include_bytes!("../help/root.txt"))?;
        return Ok(true);
    };
    match cmd {
        Convert {
            common,
            output,
            engine,
            model,
            flatten_curves,
            densify_curves,
            preserve_native_curve_points,
            xmp_visual_calibration,
            xmp_visual_calibration_mode,
        } => {
            let opts = recipe_core::ConvertOptions {
                engine: &engine,
                flatten_curves,
                densify_curves,
                preserve_native_curve_points,
                apply_xmp_visual_calibration: xmp_visual_calibration,
                xmp_visual_calibration_mode: &xmp_visual_calibration_mode,
                disable_xmp_visual_calibration: common.xmp_raw_stat_transfer,
                ..Default::default()
            };
            convert::single(&common, output, opts, &model, args.json, args.verbose)?;
        }
        Batch {
            common,
            output_dir,
            engine,
            parallel,
            fail_fast,
            continue_on_error,
        } => convert::batch(
            &common,
            output_dir,
            parallel,
            fail_fast || !continue_on_error,
            args.json,
            args.verbose,
            &engine,
        )?,
        Inspect {
            file,
            output,
            binary,
            ..
        } => inspect::run(&file, output, binary, args.verbose)?,
        Diff {
            file1,
            file2,
            unified,
            format,
            tolerance,
            no_color,
        } => {
            return diff::run(
                &file1,
                &file2,
                unified,
                &format,
                tolerance,
                no_color,
                args.verbose,
            );
        }
        Completion { shell: Some(s) } => complete(s)?,
        Completion { shell: None } => print(include_bytes!("../help/completion.txt"))?,
    }
    Ok(true)
}
fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            let _ = e.print();
            return if e.use_stderr() {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    match run(cli) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            err!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}
