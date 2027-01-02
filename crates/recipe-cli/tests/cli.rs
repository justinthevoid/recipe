//! Runs the built `recipe` program the way people do. The cases come from the
//! Go tests in cmd/cli and internal/inspect.
use recipe_core::{ConvertOptions, Format, convert, convert_with_options};
use serde_json::Value;
use std::{
    fs,
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
    process::{Command, Output, Stdio},
};

/// A folder for one test, deleted when the test ends.
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("cli-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn file(&self, name: &str, data: impl AsRef<[u8]>) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }
    fn has(&self, name: &str) -> bool {
        self.0.join(name).exists()
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_recipe"));
        command.args(args).current_dir(&self.0);
        command
    }
    fn run(&self, args: &[&str]) -> Run {
        self.command(args).output().unwrap().into()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Run {
    code: Option<i32>,
    out: String,
    err: String,
}
impl From<Output> for Run {
    fn from(o: Output) -> Self {
        Self {
            code: o.status.code(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }
}
impl Run {
    #[track_caller]
    fn exits(self, code: i32) -> Self {
        assert_eq!(self.code, Some(code), "{}\n{}", self.out, self.err);
        self
    }
    /// All of stdout must be one JSON value.
    #[track_caller]
    fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|e| panic!("{e}: {}", self.out))
    }
}
#[track_caller]
fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "missing {part:?} in {text}");
    }
}

fn repo(path: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}
fn xmp() -> Vec<u8> {
    repo("cmd/cli/testdata/xmp/preset-1.xmp")
}
fn np3() -> Vec<u8> {
    repo("cmd/cli/testdata/np3/preset-1.np3")
}
fn classic(data: &[u8]) -> Vec<u8> {
    convert(data, Format::Xmp, Format::Np3).unwrap()
}
fn native(path: &str) -> String {
    path.replace('/', MAIN_SEPARATOR_STR)
}
fn inputs(report: &Value) -> Vec<&str> {
    let results = report["results"].as_array().unwrap();
    results
        .iter()
        .map(|r| r["input"].as_str().unwrap())
        .collect()
}
const CLASSIC: [&str; 4] = ["--to", "np3", "--engine", "classic"];
fn args<'a>(first: &[&'a str], rest: &[&'a str]) -> Vec<&'a str> {
    [first, &CLASSIC, rest].concat()
}

#[test]
fn convert_writes_next_to_the_input() {
    let t = Temp::new("basic");
    t.file("test.xmp", xmp());
    let r = t.run(&args(&["convert", "test.xmp"], &[])).exits(0);
    has(&r.out, &["✓ Converted test.xmp → test.np3 (480 B, "]);
    assert_eq!(t.read("test.np3"), classic(&xmp()));
    assert_eq!(t.read("test.xmp"), xmp());
}

#[test]
fn convert_protects_existing_files() {
    let t = Temp::new("overwrite");
    t.file("a.xmp", xmp());
    t.file("a.np3", "existing");
    let r = t.run(&args(&["convert", "a.xmp"], &[])).exits(1);
    has(
        &r.err,
        &["output file already exists: a.np3 (use --overwrite to replace)"],
    );
    assert!(r.out.is_empty());
    assert_eq!(t.read("a.np3"), b"existing");
    t.run(&args(&["convert", "a.xmp"], &["--overwrite"]))
        .exits(0);
    assert_eq!(t.read("a.np3"), classic(&xmp()));
    // The input is never replaced by accident.
    t.run(&["convert", "a.xmp", "--to", "xmp"]).exits(1);
    assert_eq!(t.read("a.xmp"), xmp());
}

#[test]
fn convert_reports_bad_arguments() {
    let t = Temp::new("arguments");
    t.file("a.xmp", xmp());
    t.file("notes.txt", "x");
    t.file("noext", "x");
    has(
        &t.run(&["convert", "a.xmp"]).exits(1).err,
        &["required", "--to"],
    );
    for format in ["pdf", "NP3", ""] {
        let r = t.run(&["convert", "a.xmp", "--to", format]).exits(1);
        has(&r.err, &["unsupported format", r#"must be "np3" or "xmp""#]);
        assert!(r.out.is_empty());
    }
    for (file, message) in [
        (
            "missing.xmp",
            "failed to read input file: open missing.xmp: ",
        ),
        (
            "notes.txt",
            "unknown file format: .txt (expected .np3 or .xmp)",
        ),
        ("noext", "file has no extension (expected .np3 or .xmp)"),
        ("", "file has no extension"),
    ] {
        has(
            &t.run(&["convert", file, "--to", "np3"]).exits(1).err,
            &[message],
        );
    }
    let r = t
        .run(&["convert", "a.xmp", "--to", "np3", "--from", "bad"])
        .exits(1);
    has(&r.err, &["invalid source format", "unsupported format"]);
    // An explicit source format allows any name.
    t.file("plain", xmp());
    t.run(&args(&["convert", "plain", "--from", "xmp"], &[]))
        .exits(0);
    assert_eq!(t.read("plain.np3"), classic(&xmp()));
    assert_eq!(fs::read_dir(&t.0).unwrap().count(), 5);
}

#[test]
fn flags_follow_the_go_rules() {
    let t = Temp::new("flags");
    t.file("a.xmp", xmp());
    // The last value wins, 1 means true, and a value can start with a hyphen.
    let flags = [
        "--to", "xmp", "--json", "--to", "np3", "--json=1", "-o", "-x.np3",
    ];
    let r = t.run(&[&["convert", "a.xmp", "--engine", "classic"][..], &flags].concat());
    assert_eq!(r.exits(0).json()["output"], "-x.np3");
    assert!(t.has("-x.np3"));
    t.run(&["convert", "a.xmp", "--to", "np3", "--json=maybe"])
        .exits(1);
    t.run(&["--json", "convert", "missing.xmp", "--to", "np3"])
        .exits(1)
        .json();
}

#[test]
fn json_is_alone_on_stdout() {
    let t = Temp::new("json");
    t.file("a & b.xmp", xmp());
    let r = t
        .run(&args(
            &["convert", "a & b.xmp"],
            &["--json", "-v", "-o", "out.np3"],
        ))
        .exits(0);
    let report = r.json();
    let keys: Vec<_> = report.as_object().unwrap().keys().collect();
    let want = "input output source_format target_format success duration_ms file_size_bytes";
    assert_eq!(keys, want.split(' ').collect::<Vec<_>>());
    assert_eq!(report["input"], "a & b.xmp");
    assert_eq!(report["output"], "out.np3");
    assert_eq!(report["source_format"], "xmp");
    assert_eq!(report["target_format"], "np3");
    assert_eq!(report["success"], true);
    assert_eq!(report["file_size_bytes"], t.read("out.np3").len());
    has(&r.out, &[r"a \u0026 b.xmp"]);
    has(&r.err, &["NP3 conversion warning", "level=DEBUG"]);

    t.file("bad.xmp", "not valid xml");
    let report = t
        .run(&args(&["convert", "bad.xmp"], &["--json"]))
        .exits(1)
        .json();
    assert_eq!(report["success"], false);
    has(
        report["error"].as_str().unwrap(),
        &["conversion failed", "xmp"],
    );
    assert!(report.get("file_size_bytes").is_none());
    assert!(!t.has("bad.np3"));
}

#[test]
fn verbose_logs_every_step_on_stderr() {
    let t = Temp::new("verbose");
    t.file("with space.xmp", xmp());
    for flag in ["-v", "--verbose"] {
        let r = t
            .run(&args(
                &["convert", "with space.xmp"],
                &[flag, "--overwrite"],
            ))
            .exits(0);
        has(
            &r.err,
            &[
                r#"level=DEBUG msg="reading input" file="with space.xmp""#,
                r#"msg="parsing file" format=xmp"#,
                r#"msg="converting formats" from=xmp to=np3"#,
                r#"msg="generating output" format=np3"#,
                r#"msg="writing output" file="with space.np3""#,
                r#"level=INFO msg="conversion completed""#,
                "duration_ms=",
            ],
        );
        assert!(!r.out.contains("level="));
    }
    let r = t.run(&args(&["convert", "with space.xmp"], &["--overwrite"]));
    assert!(!r.exits(0).err.contains("level="));
}

#[test]
fn convert_accepts_real_world_names() {
    let t = Temp::new("names");
    for name in [
        "with space.xmp",
        "café ñ.xmp",
        "emoji 📷.xmp",
        "UPPER.XMP",
        "a.b..xmp",
    ] {
        t.file(name, xmp());
        t.run(&args(&["convert", name], &[])).exits(0);
        let out = format!("{}.np3", &name[..name.len() - 4]);
        assert_eq!(t.read(&out), classic(&xmp()));
    }
    t.file("sub dir/abs.xmp", xmp());
    let absolute = t.0.join("sub dir").join("abs.xmp");
    t.run(&args(&["convert", absolute.to_str().unwrap()], &[]))
        .exits(0);
    assert!(t.has("sub dir/abs.np3"));
    // The output keeps the path as it was typed.
    let typed = native("./sub dir/abs.xmp");
    let r = t
        .run(&args(&["convert", &typed], &["--json", "--overwrite"]))
        .exits(0);
    assert_eq!(r.json()["output"], native("./sub dir/abs.np3"));
    // The name is all extension.
    t.file(".xmp", xmp());
    let r = t.run(&args(&["convert", ".xmp"], &["--json"])).exits(0);
    assert_eq!(r.json()["output"], ".np3");
}

#[test]
fn convert_creates_folders_and_explains_bad_targets() {
    let t = Temp::new("targets");
    t.file("a.xmp", xmp());
    t.file("file", "keep");
    t.file("folder.xmp/x", "");
    t.run(&args(&["convert", "a.xmp"], &["-o", "new/deep/x.np3"]))
        .exits(0);
    assert_eq!(t.read("new/deep/x.np3"), classic(&xmp()));

    let r = t
        .run(&args(&["convert", "a.xmp"], &["-o", "file/x.np3"]))
        .exits(1);
    has(&r.err, &["failed to create output directory: mkdir file: "]);
    assert_eq!(t.read("file"), b"keep");
    let r = t
        .run(&args(&["convert", "a.xmp"], &["-o", "new", "--overwrite"]))
        .exits(1);
    has(
        &r.err,
        &["failed to write output file: open new: is a directory"],
    );
    let r = t.run(&args(&["convert", "folder.xmp"], &[])).exits(1);
    has(&r.err, &["failed to read input file: read folder.xmp: "]);

    // A read-only file stays whole, even with --overwrite.
    t.file("ro.np3", "existing");
    let path = t.0.join("ro.np3");
    let writable = fs::metadata(&path).unwrap().permissions();
    let mut locked = writable.clone();
    locked.set_readonly(true);
    fs::set_permissions(&path, locked).unwrap();
    // The administrator of a Linux container can write to it anyway.
    let ignored = fs::OpenOptions::new().append(true).open(&path).is_ok();
    let r = t.run(&args(
        &["convert", "a.xmp"],
        &["-o", "ro.np3", "--overwrite"],
    ));
    let data = t.read("ro.np3");
    fs::set_permissions(&path, writable).unwrap();
    if !ignored {
        has(
            &r.exits(1).err,
            &["failed to write output file: open ro.np3: "],
        );
        assert_eq!(data, b"existing");
    }
}

#[test]
fn empty_and_damaged_files_fail_cleanly() {
    let t = Temp::new("damaged");
    for (name, data) in [
        ("e.xmp", ""),
        ("e.np3", ""),
        ("b.xmp", "bad"),
        ("b.np3", "bad"),
    ] {
        t.file(name, data);
        let r = t
            .run(&["convert", name, "--to", "xmp", "-o", "out"])
            .exits(1);
        has(&r.err, &["✗ Error converting", "conversion failed"]);
        assert!(!t.has("out"));
        has(&t.run(&["inspect", name]).exits(1).err, &["parse"]);
        let r = t.run(&["diff", name, name]).exits(1);
        has(&r.err, &["failed to parse", "File may be corrupted"]);
    }
}

#[test]
fn conversion_options_reach_the_converter() {
    let t = Temp::new("options");
    let source = repo("internal/formats/np3/testdata/bi0-curve-offset.np3");
    t.file("in.np3", &source);
    let raw = ConvertOptions {
        disable_xmp_visual_calibration: true,
        ..Default::default()
    };
    let points = ConvertOptions {
        disable_xmp_visual_calibration: true,
        preserve_native_curve_points: true,
        ..Default::default()
    };
    let auto = ConvertOptions {
        apply_xmp_visual_calibration: true,
        ..Default::default()
    };
    let mode = ConvertOptions {
        xmp_visual_calibration_mode: "pointcurve-soft",
        ..Default::default()
    };
    let want = |options| convert_with_options(&source, Format::Np3, Format::Xmp, options).unwrap();
    let raw = want(raw);
    for (out, flags, want) in [
        ("raw.xmp", &["--xmp-raw-stat-transfer"][..], raw.clone()),
        (
            "points.xmp",
            &["--xmp-raw-stat-transfer", "--preserve-native-curve-points"],
            want(points),
        ),
        ("auto.xmp", &["--xmp-visual-calibration"], want(auto)),
        (
            "mode.xmp",
            &["--xmp-visual-calibration-mode", "pointcurve-soft"],
            want(mode),
        ),
    ] {
        t.run(&[&["convert", "in.np3", "--to", "xmp", "-o", out][..], flags].concat())
            .exits(0);
        assert_eq!(t.read(out), want, "{out}");
    }
    for flags in [
        &["--xmp-visual-calibration"][..],
        &["--xmp-visual-calibration-mode", "tone-soft"],
    ] {
        let base = [
            "convert",
            "in.np3",
            "--to",
            "xmp",
            "-o",
            "no.xmp",
            "--json",
            "--xmp-raw-stat-transfer",
        ];
        let r = t.run(&[&base[..], flags].concat()).exits(1);
        assert_eq!(r.json()["success"], false);
        assert!(!t.has("no.xmp"));
    }
    let batch = [
        "batch",
        "in.np3",
        "--to",
        "xmp",
        "--output-dir",
        "d",
        "--xmp-raw-stat-transfer",
    ];
    t.run(&batch).exits(0);
    assert_eq!(t.read("d/in.xmp"), raw);
}

#[test]
fn v3_needs_a_model_and_prints_its_card() {
    let t = Temp::new("v3");
    t.file("look.xmp", repo("internal/reverse/testdata/sample-03.xmp"));
    t.file("mini.bin", repo("internal/reverse/testdata/mini.bin"));
    let base = ["convert", "look.xmp", "--to", "np3", "-o", "card.np3"];
    let v3 = ["--engine", "v3", "--model", "mini.bin"];
    for extra in [
        &["--engine", "v3"][..],
        &["--model", "mini.bin"],
        &["--engine", "v3", "--model", "look.xmp"],
        &["--engine", "v3", "--model", "missing.bin"],
        &["--engine", "v3", "--model", "mini.bin", "--flatten-curves"],
        &["--engine", "v3", "--model", "mini.bin", "--to", "xmp"],
    ] {
        let report = t
            .run(&[&base[..], extra, &["--json"]].concat())
            .exits(1)
            .json();
        assert_ne!(report["error"], "", "{extra:?}");
        assert!(report.get("card").is_none(), "{extra:?}");
        assert!(!t.has("card.np3"), "{extra:?}");
    }
    let report = t
        .run(&[&base[..], &v3, &["--json"]].concat())
        .exits(0)
        .json();
    let card = &report["card"];
    assert_eq!(card["white_balance"], "As shot");
    assert_eq!(card["ev_thirds"], 0);
    assert_eq!(card["active_d_lighting"], "As shot");
    assert!(card.get("kelvin").is_none());
    let name = card["name"].as_str().unwrap();
    let bytes = t.read("card.np3");
    assert!(bytes.starts_with(b"NCP\0"));
    assert!(bytes.windows(name.len()).any(|w| w == name.as_bytes()));
    let r = t.run(&[&base[..], &v3, &["--overwrite"]].concat()).exits(0);
    has(
        &r.out,
        &[
            name,
            "White balance  As shot",
            " 0 EV",
            "Active D-Lighting  As shot",
        ],
    );
    has(&r.err, &["warning(s):", "They are part of the look"]);
}

#[test]
fn default_engine_matches_colors_and_falls_back() {
    let t = Temp::new("default");
    let look = repo("internal/reverse/testdata/v5-0.xmp");
    t.file("look.xmp", &look);
    let run = |input: &str, out: &str, engine: &[&str]| {
        let base = ["convert", input, "--to", "np3", "--json", "-o", out];
        t.run(&[&base[..], engine].concat())
    };
    let matched = run("look.xmp", "default.np3", &[]).exits(0).json();
    let explicit = run("look.xmp", "v5.np3", &["--engine", "v5"])
        .exits(0)
        .json();
    assert!(matched["card"].is_object());
    assert_eq!(matched["card"], explicit["card"]);
    assert_eq!(t.read("default.np3"), t.read("v5.np3"));
    let plain = run("look.xmp", "classic.np3", &["--engine", "classic"])
        .exits(0)
        .json();
    assert!(plain.get("card").is_none());
    assert_eq!(t.read("classic.np3"), classic(&look));

    // v5 rejects a setting that it can't read. Only the default falls back.
    let invalid = String::from_utf8(look).unwrap().replacen(
        "crs:Name=",
        r#"crs:ConvertToGrayscale="unknown" crs:Name="#,
        1,
    );
    t.file("invalid.xmp", &invalid);
    run("invalid.xmp", "no.np3", &["--engine", "v5"]).exits(1);
    assert!(!t.has("no.np3"));
    let report = run("invalid.xmp", "fallback.np3", &[]).exits(0).json();
    assert!(report.get("card").is_none());
    has(
        report["warnings"][0].as_str().unwrap(),
        &["Color matching doesn't support this preset, so it was converted setting by setting. ("],
    );
    assert_eq!(t.read("fallback.np3"), classic(invalid.as_bytes()));

    // A file made from an NP3 setting by setting goes back to the same settings.
    for look in ["Meadow", "Harvest", "Silver"] {
        t.file("in.np3", repo(&format!("web/static/looks/{look}.np3")));
        let to_xmp = ["convert", "in.np3", "--to", "xmp", "-o", "nikon.xmp"];
        t.run(&[&to_xmp[..], &["--engine", "classic", "--overwrite"]].concat())
            .exits(0);
        let r = run("nikon.xmp", "nikon.np3", &["--overwrite"]).exits(0);
        assert!(r.json().get("card").is_none());
        has(&r.err, &["Nikon's Flexible Color profile"]);
        let parse = |data: &[u8]| recipe_core::np3::parse(data).unwrap();
        let a = parse(&repo(&format!("web/static/looks/{look}.np3")));
        let b = parse(&t.read("nikon.np3"));
        assert_eq!(a.saturation, b.saturation, "{look}");
        assert_eq!(a.point_curve, b.point_curve, "{look}");
        assert_eq!(a.color_grading, b.color_grading, "{look}");
        let colors = |r: recipe_core::UniversalRecipe| {
            [
                r.red, r.orange, r.yellow, r.green, r.aqua, r.blue, r.purple, r.magenta,
            ]
            .map(|c| (c.hue, c.saturation))
        };
        assert_eq!(colors(a), colors(b), "{look}");
    }
}

#[test]
fn nikon_to_lightroom_writes_a_look_and_falls_back() {
    let t = Temp::new("look");
    t.file("in.np3", repo("web/static/looks/Meadow.np3"));
    let run = |input: &str, out: &str, extra: &[&str]| {
        let base = ["convert", input, "--to", "xmp", "--json", "-o", out];
        t.run(&[&base[..], extra].concat())
    };
    let report = run("in.np3", "default.xmp", &[]).exits(0).json();
    assert!(report.get("warnings").is_none());
    run("in.np3", "v5.xmp", &["--engine", "v5"]).exits(0);
    assert_eq!(t.read("default.xmp"), t.read("v5.xmp"));
    run("in.np3", "classic.xmp", &["--engine", "classic"]).exits(0);
    // Other options need the setting by setting conversion.
    run("in.np3", "dense.xmp", &["--densify-curves"]).exits(0);
    for file in ["classic.xmp", "dense.xmp"] {
        assert!(!String::from_utf8(t.read(file)).unwrap().contains("Table_"));
    }

    // Not a Flexible Color control.
    t.file(
        "old.np3",
        repo("internal/formats/np3/testdata/curve_tests/CLI_synthetic_look.np3"),
    );
    run("old.np3", "no.xmp", &["--engine", "v5"]).exits(1);
    assert!(!t.has("no.xmp"));
    let report = run("old.np3", "old.xmp", &[]).exits(0).json();
    has(
        report["warnings"][0].as_str().unwrap(),
        &["Recipe can't match the whole look for this Picture Control"],
    );
    run("old.np3", "plain.xmp", &["--engine", "classic"]).exits(0);
    assert_eq!(t.read("old.xmp"), t.read("plain.xmp"));

    // The colors are in a table that can't be converted back.
    for engine in ["default", "classic", "v5"] {
        let args = ["convert", "v5.xmp", "--to", "np3", "-o", "back.np3"];
        let r = t.run(&[&args[..], &["--engine", engine]].concat()).exits(1);
        has(&r.err, &["Use the original NP3"]);
        assert!(!t.has("back.np3"));
    }
    t.file("batch/look.xmp", t.read("v5.xmp"));
    t.file("batch/plain.xmp", t.read("classic.xmp"));
    t.run(&["batch", "batch/*.xmp", "--to", "np3"]).exits(1);
    assert!(t.has("batch/plain.np3") && !t.has("batch/look.np3"));
}

#[test]
fn v5_writes_a_look_and_refuses_other_options() {
    let t = Temp::new("v5");
    t.file(
        "in.np3",
        repo("internal/converter/testdata/v5/mixed-curve.np3"),
    );
    let v5 = ["--engine", "v5"];
    t.run(
        &[
            &["convert", "in.np3", "--to", "xmp", "-o", "look.xmp"][..],
            &v5,
        ]
        .concat(),
    )
    .exits(0);
    let look = String::from_utf8(t.read("look.xmp")).unwrap();
    has(&look, &["crs:Table_"]);
    let back = ["convert", "look.xmp", "--to", "np3", "-o", "bad.np3"];
    t.run(&[&back[..], &v5, &["--flatten-curves"]].concat())
        .exits(1);
    assert!(!t.has("bad.np3"));
}

#[test]
fn batch_converts_every_file_with_any_worker_count() {
    let t = Temp::new("workers");
    for i in 0..20 {
        t.file(&format!("f{i}.xmp"), xmp());
    }
    // Zero and below mean one worker per CPU. There are never more workers than files.
    for workers in ["1", "4", "0", "-1", "3000000000"] {
        let flags = ["--overwrite", "--json", "--parallel", workers];
        let r = t.run(&args(&["batch", "*.xmp"], &flags)).exits(0);
        let report = r.json();
        let keys: Vec<_> = report.as_object().unwrap().keys().collect();
        let want = "batch total success_count error_count duration_ms results";
        assert_eq!(keys, want.split(' ').collect::<Vec<_>>());
        assert_eq!(report["batch"], true);
        assert_eq!(report["total"], 20);
        assert_eq!(report["success_count"], 20);
        assert_eq!(report["error_count"], 0);
        let mut names = inputs(&report);
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 20);
        assert!(!r.err.contains("Processing"));
        for i in 0..20 {
            assert_eq!(t.read(&format!("f{i}.np3")), classic(&xmp()));
        }
    }
    let r = t.run(&args(&["batch", "*.xmp"], &["--overwrite"])).exits(0);
    has(&r.out, &["✓ Converted 20 files: 20 success, 0 errors ("]);
    has(&r.err, &["Processing 20/20 files..."]);
}

#[test]
fn batch_keeps_going_or_stops_on_errors() {
    let t = Temp::new("errors");
    t.file("a.xmp", xmp());
    t.file("bad.xmp", "invalid content");
    t.file("c.xmp", xmp());
    let r = t.run(&args(&["batch", "*.xmp"], &[])).exits(1);
    has(&r.out, &["✓ Converted 3 files: 2 success, 1 errors ("]);
    has(
        &r.err,
        &[
            "Errors:\n  - bad.xmp: ",
            "Error: batch completed with 1 errors",
        ],
    );
    assert!(t.has("a.np3") && t.has("c.np3") && !t.has("bad.np3"));

    fs::remove_file(t.0.join("c.np3")).unwrap();
    for stop in ["--fail-fast", "--continue-on-error=false"] {
        let flags = [stop, "--overwrite", "-p", "1", "--json"];
        let report = t.run(&args(&["batch", "*.xmp"], &flags)).exits(1).json();
        assert_eq!(inputs(&report), ["a.xmp", "bad.xmp"]);
        assert!(!t.has("c.np3"));
    }
}

#[test]
fn parallel_fail_fast_only_finishes_in_flight_files() {
    let t = Temp::new("parallel-stop");
    t.file("bad.xmp", "invalid content");
    for i in 0..16 {
        t.file(&format!("valid{i}.xmp"), xmp());
    }
    let flags = ["--fail-fast", "-p", "2", "--json"];
    let report = t.run(&args(&["batch", "*.xmp"], &flags)).exits(1).json();
    assert_eq!(report["error_count"], 1);
    let files = inputs(&report);
    let failed = files.iter().position(|name| *name == "bad.xmp").unwrap();
    // Only the other worker's in-flight file may finish after the error.
    assert!(files.len() - failed - 1 <= 1, "{files:?}");
}

#[test]
fn batch_protects_existing_files() {
    let t = Temp::new("batch-overwrite");
    for name in ["a.xmp", "b.xmp"] {
        t.file(name, xmp());
    }
    t.file("a.np3", "existing");
    t.file("b.np3", "existing");
    let report = t
        .run(&args(&["batch", "*.xmp"], &["--json"]))
        .exits(1)
        .json();
    assert_eq!(report["error_count"], 2);
    assert_eq!(report["results"][0]["error"], "file already exists");
    assert_eq!(t.read("a.np3"), b"existing");
    t.run(&args(&["batch", "*.xmp"], &["--overwrite"])).exits(0);
    assert_eq!(t.read("a.np3"), classic(&xmp()));
}

#[test]
fn batch_output_folder() {
    let t = Temp::new("output-dir");
    t.file("one/a.xmp", xmp());
    t.file("two/a.xmp", repo("cmd/cli/testdata/xmp/preset-2.xmp"));
    // Both files want out/a.np3. The first one wins, and the second is reported.
    let flags = ["--output-dir", "./x/../out/", "-p", "1", "--json"];
    let report = t.run(&args(&["batch", "*/a.xmp"], &flags)).exits(1).json();
    assert_eq!(report["results"][0]["output"], native("out/a.np3"));
    let same = format!("{} has the same output file", native("one/a.xmp"));
    assert_eq!(report["results"][1]["error"], same);
    assert_eq!(t.read("out/a.np3"), classic(&xmp()));
    // The order doesn't depend on the workers, and --overwrite is about older files.
    t.file("one/a.jpg", "not a preset");
    for _ in 0..10 {
        let flags = ["--output-dir", "out", "-p", "8", "--json", "--overwrite"];
        let report = t
            .run(&args(&["batch", "[ot][nw][eo]/a.*"], &flags))
            .exits(1)
            .json();
        assert_eq!(report["success_count"], 1);
        assert_eq!(report["error_count"], 2);
        assert_eq!(t.read("out/a.np3"), classic(&xmp()));
    }
    assert!(!t.has("one/a.np3") && !t.has("two/a.np3"));
}

#[test]
fn batch_patterns_select_the_same_files_as_go() {
    let t = Temp::new("patterns");
    for name in [
        "a.xmp",
        "b.xmp",
        "é.xmp",
        "UP.XMP",
        "sub/c.xmp",
        "sub/deep/d.xmp",
    ] {
        t.file(name, xmp());
    }
    let flags = ["--json", "-p", "1", "--overwrite"];
    for (pattern, want) in [
        ("*.xmp", &["a.xmp", "b.xmp", "é.xmp"][..]),
        ("./*.xmp", &["a.xmp", "b.xmp", "é.xmp"]),
        ("*.XMP", &["UP.XMP"]),
        ("**/*.xmp", &["sub/c.xmp"]),
        ("sub/**/*.xmp", &["sub/deep/d.xmp"]),
        ("[^a].xmp", &["b.xmp", "é.xmp"]),
        ("[a-b].xmp", &["a.xmp", "b.xmp"]),
        ("sub/../?.xmp", &["a.xmp", "b.xmp", "é.xmp"]),
    ] {
        for pattern in [pattern, &native(pattern)] {
            let report = t.run(&args(&["batch", pattern], &flags)).exits(0).json();
            let want: Vec<_> = want.iter().map(|s| native(s)).collect();
            assert_eq!(inputs(&report), want, "{pattern}");
        }
    }
    let absolute = t.0.join("?.xmp");
    let report = t
        .run(&args(&["batch", absolute.to_str().unwrap()], &flags))
        .exits(0)
        .json();
    assert!(Path::new(inputs(&report)[0]).is_absolute());
    assert_eq!(report["total"], 3);
    // Without a wildcard, the path stays as it was typed.
    let report = t.run(&args(&["batch", "./a.xmp"], &flags)).exits(0).json();
    assert_eq!(report["results"][0]["output"], "./a.np3");

    let r = t.run(&args(&["batch", "none*.xmp"], &[])).exits(1);
    has(&r.err, &["no files match pattern: none*.xmp"]);
    let r = t.run(&args(&["batch", "[a.xmp"], &[])).exits(1);
    has(&r.err, &["invalid glob pattern: syntax error in pattern"]);
}

#[test]
fn batch_lists_warnings_per_file() {
    let t = Temp::new("batch-warnings");
    t.file("a.xmp", xmp());
    let r = t.run(&args(&["batch", "a.xmp"], &["--json"])).exits(0);
    let report = r.json();
    let warnings = report["results"][0]["warnings"].as_array().unwrap();
    assert!(!warnings.is_empty());
    for warning in warnings {
        let warning = warning.as_str().unwrap();
        has(warning, &["NP3 conversion warning"]);
        has(&r.err, &[&format!("a.xmp: {warning}\n")]);
    }
}

#[test]
fn inspect_prints_or_saves_json() {
    let t = Temp::new("inspect");
    t.file("dir/p.np3", np3());
    t.file("p.xmp", xmp());
    for (file, format) in [("dir/p.np3", "np3"), ("p.xmp", "xmp")] {
        let r = t.run(&["inspect", file]).exits(0);
        has(&r.out, &["{\n  \"metadata\": {\n    \"source_file\": \"p."]);
        let data = r.json();
        let meta = &data["metadata"];
        assert_eq!(meta["source_file"], format!("p.{format}"));
        assert_eq!(meta["source_format"], format);
        let version = t.run(&["--version"]).exits(0).out;
        assert!(version.starts_with("Recipe CLI v"));
        assert_eq!(meta["recipe_version"], version.trim_end());
        let time = meta["parsed_at"].as_str().unwrap();
        assert!(
            time.len() == 20 && time.starts_with("20") && time.ends_with('Z'),
            "{time}"
        );
        assert_eq!(data["parameters"]["sourceFormat"], format);
        assert!(data["parameters"]["contrast"].is_number());
    }
    let r = t
        .run(&["inspect", "p.xmp", "-o", "new/dir/p.json"])
        .exits(0);
    assert!(r.out.is_empty());
    has(&r.err, &["✓ Saved to new/dir/p.json"]);
    let saved: Value = serde_json::from_slice(&t.read("new/dir/p.json")).unwrap();
    assert!(saved["metadata"].is_object() && saved["parameters"].is_object());
}

#[test]
fn inspect_explains_errors() {
    let t = Temp::new("inspect-errors");
    t.file("a.txt", "x");
    t.file("a.xmp", xmp());
    let r = t.run(&["inspect", "missing.xmp"]).exits(1);
    has(
        &r.err,
        &["failed to read file: missing.xmp: open missing.xmp: "],
    );
    let r = t.run(&["inspect", "a.txt"]).exits(1);
    has(
        &r.err,
        &[
            "unable to detect format for 'a.txt'",
            "Supported formats: .np3, .xmp",
        ],
    );
    let r = t.run(&["inspect", "a.xmp", "--binary"]).exits(1);
    has(
        &r.err,
        &[
            "--binary flag only works with NP3 files",
            "XML-based text files",
        ],
    );
}

#[test]
fn inspect_dumps_annotated_bytes() {
    let t = Temp::new("binary");
    let mut data = vec![0; 300];
    data[..4].copy_from_slice(b"NCP\x03");
    data[20..28].copy_from_slice(b"Portrait");
    for i in [0x42, 0x47, 0x4C] {
        data[i] = 128;
        data[i + 1] = 140;
    }
    t.file("a.np3", &data);
    let out = t.run(&["inspect", "a.np3", "--binary"]).exits(0).out;
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines.len(), 300);
    for (i, line) in lines.iter().enumerate() {
        assert!(line.starts_with(&format!("[0x{i:04X}] {:02X}", data[i])));
    }
    for (i, want) in [
        (0, "Magic Bytes ('N')"),
        (3, "Version (byte 1) (version 3)"),
        (20, "Preset Name (start) (\"Portrait\")"),
        (0x42, "Sharpness (66, byte 1/5) (raw: 128 (neutral/0))"),
        (0x43, "Sharpness (67, byte 2/5) (raw: 140, normalized: 4.9)"),
        (0x47, "Brightness (71, byte 1/5) (raw: 128 (neutral/0))"),
        (
            0x48,
            "Brightness (72, byte 2/5) (raw: 140, normalized: 0.09)",
        ),
        (0x4C, "Hue (76, byte 1/4) (raw: 128 (neutral/0°))"),
        (0x4D, "Hue (77, byte 2/4) (raw: 140, normalized: 0°)"),
    ] {
        assert_eq!(lines[i], format!("[0x{i:04X}] {:02X}  {want}", data[i]));
    }
    data[..3].copy_from_slice(b"XXX");
    t.file("bad.np3", &data[..100]);
    let r = t
        .run(&["inspect", "bad.np3", "--binary", "-o", "dump.txt"])
        .exits(0);
    has(&r.err, &["✓ Binary dump saved to dump.txt"]);
    let out = String::from_utf8(t.read("dump.txt")).unwrap();
    has(
        &out,
        &["⚠ Warning: Invalid magic bytes (expected 'NCP', got 'XXX')"],
    );
    assert_eq!(out.lines().filter(|l| l.starts_with("[0x")).count(), 100);
}

fn preset(settings: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {settings}/></rdf:RDF></x:xmpmeta>"#
    )
}

#[test]
fn diff_reports_changes() {
    let t = Temp::new("diff");
    t.file(
        "a.xmp",
        preset(r#"crs:Contrast2012="100" crs:Exposure2012="+0.50""#),
    );
    t.file(
        "b.xmp",
        preset(r#"crs:Contrast2012="50" crs:Exposure2012="+0.51""#),
    );
    let r = t.run(&["diff", "a.xmp", "a.xmp"]).exits(0);
    assert_eq!(r.out, "✓ No differences found\n");
    let r = t.run(&["diff", "a.xmp", "b.xmp"]).exits(1);
    assert_eq!(
        r.out,
        "MODIFIED:\n  Exposure: 0.50 → 0.51\n  Contrast: 100 → 50                  *significant\n\nSummary: 2 modified (1 significant), 0 added, 0 removed\n"
    );
    // JSON reports differences without failing.
    let json = ["--format", "json", "--tolerance", "0.02"];
    let r = t.run(&[&["diff", "a.xmp", "b.xmp"][..], &json].concat());
    let report = r.exits(0).json();
    assert_eq!(report["changes"], 1);
    assert_eq!(report["significant_changes"], 1);
    assert_eq!(report["differences"][0]["field"], "Contrast");
    assert_eq!(report["differences"][0]["old_value"], 100);

    let r = t.run(&["diff", "a.xmp", "no.xmp"]).exits(1);
    has(&r.err, &["file not found: no.xmp"]);
    let r = t
        .run(&["diff", "a.xmp", "b.xmp", "--format", "yaml"])
        .exits(1);
    has(&r.err, &["invalid format", "must be 'text' or 'json'"]);
}

// The bytes kept from an NP3 are not a setting. They used to fill the terminal.
#[test]
fn diff_ignores_source_bytes() {
    let t = Temp::new("diff-bytes");
    t.file(
        "a.np3",
        repo("internal/formats/np3/testdata/curve_tests/CLI_synthetic_look.np3"),
    );
    t.run(&["convert", "a.np3", "--to", "xmp", "--xmp-raw-stat-transfer"])
        .exits(0);
    let text = "MODIFIED:\n  SourceFormat: np3 → xmp                  *significant\n  SharpnessRadius: 1.00 → 0.00                  *significant\n\nSummary: 2 modified (2 significant), 0 added, 0 removed";
    let r = t.run(&["diff", "a.np3", "a.xmp"]).exits(1);
    assert_eq!(r.out, format!("{text}\n"));
    let r = t.run(&["diff", "a.np3", "a.xmp", "--unified"]).exits(1);
    assert_eq!(r.out, format!("{text}, 0 unchanged\n"));
    let r = t.run(&["diff", "a.np3", "a.xmp", "--format=json"]).exits(0);
    assert!(!r.out.contains("FormatSpecificBinary"));
    let report = r.json();
    for count in ["changes", "significant_changes", "fields_compared"] {
        assert_eq!(report[count], 2, "{count}");
    }
}

#[test]
fn help_lists_commands_and_global_flags() {
    let t = Temp::new("help");
    let r = t.run(&["--help"]).exits(0);
    has(
        &r.out,
        &[
            "Convert photo presets",
            "Supported formats",
            "Examples",
            "convert",
            "--verbose",
            "--json",
        ],
    );
    assert_eq!(t.run(&[]).exits(0).out, r.out);
    t.run(&["nope"]).exits(1);
}

// As in `recipe inspect a.np3 | head -1`: no panic, and the work still finishes.
#[test]
fn a_reader_that_stops_early_is_not_an_error() {
    let closed = || {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        writer
    };
    let t = Temp::new("pipe");
    t.file("a.xmp", xmp());
    for args in [
        &["inspect", "a.xmp"][..],
        &["diff", "a.xmp", "a.xmp"],
        &["--version"],
        &["--help"],
        &["completion", "bash"],
        &["convert", "a.xmp", "--to", "np3", "--json", "--overwrite"],
        &["convert", "a.xmp", "--to", "np3", "--overwrite", "-v"],
        &["batch", "a.xmp", "--to", "np3", "--overwrite"],
    ] {
        for stderr in [Stdio::piped(), closed().into()] {
            let _ = fs::remove_file(t.0.join("a.np3"));
            let r = t.command(args).stdout(closed()).stderr(stderr).output();
            let r = r.unwrap();
            let err = String::from_utf8_lossy(&r.stderr);
            assert_eq!(r.status.code(), Some(0), "{args:?}: {err}");
            assert!(!err.contains("panicked"), "{args:?}: {err}");
            if args.contains(&"np3") {
                assert!(t.read("a.np3").starts_with(b"NCP"), "{args:?}");
            }
        }
    }
}
