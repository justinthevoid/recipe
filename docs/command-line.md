# Command line

The `recipe` command converts, compares and inspects presets on your computer. It never connects to the internet.

## Install

This guide describes the Rust CLI starting with **v3.0.0-beta.2**. Check your copy with `recipe --version`. The Go builds through v3.0.0-beta.1 use different defaults for Nikon to Lightroom.

Find v3.0.0-beta.2 or newer on [Releases](https://github.com/justinthevoid/recipe/releases). GitHub’s “Latest” label skips betas. If you only see older builds, [build the Rust CLI from source](../README.md#building-from-source).

Each download is a single program. Choose the file for your computer.

| Computer | File |
| --- | --- |
| Windows | `recipe-windows-amd64.exe` |
| Windows on ARM | `recipe-windows-arm64.exe` |
| Mac with Apple silicon | `recipe-darwin-arm64` |
| Mac with an Intel chip | `recipe-darwin-amd64` |
| Linux | `recipe-linux-amd64` |
| Linux on ARM | `recipe-linux-arm64` |

Rename it to `recipe` (`recipe.exe` on Windows) and put it in a folder on your `PATH`, or run it from the folder it's in as `./recipe`.

The programs aren't signed with an Apple or Microsoft certificate, so your computer may warn you the first time. On a Mac or Linux, make the file executable. On a Mac, also clear the download flag:

```sh
chmod +x recipe
xattr -d com.apple.quarantine recipe
```

To check that a download is the file GitHub built from this repository, use the [GitHub CLI](https://cli.github.com). This works for releases after 3.0.0-beta.1.

```sh
gh attestation verify recipe-darwin-arm64 --repo justinthevoid/recipe
```

## Convert

```sh
recipe convert portrait.xmp --to np3
recipe convert preset.np3 --to xmp --output edited.xmp
```

The result goes next to the original unless you use `--output`. Existing files are kept unless you add `--overwrite`.

### Lightroom to Nikon

Recipe fits every Picture Control setting to the whole look, and prints a recipe card with white balance, exposure compensation and Active D-Lighting. Set those on the camera too. An NP3 can't store them, and they are part of the look. It was tuned and tested with Nikon Z f photos.

A preset on Nikon's Camera Flexible Color profile, such as one that Recipe made from an NP3 with `--engine classic`, is converted setting by setting, so it goes back to nearly the same settings. See [what still changes](known-conversion-limitations.md#going-there-and-back).

Presets it can't match this way, such as those with a setting it can't read, are converted setting by setting, and the tool says so.

| `--engine` | What it does |
| --- | --- |
| `default` | Matches the whole look, and falls back to setting by setting |
| `v5` | Matches the whole look, and stops with an error if it can't |
| `classic` | Converts setting by setting. No recipe card, and much faster for large batches |
| `v3` | An earlier matching method. Needs `--model models/reverse-v3.bin` |

### Nikon to Lightroom

Recipe matches the whole look, as the website does. The tone curve, Color Blender, saturation and color grading go into a 32×32×32 color table, embedded as a Look with a fixed strength, and the matching Lightroom sliders are reset. Clarity, sharpening and texture are set separately.

- **Keep the original NP3.** The table can't be converted back, and Recipe refuses to try. Lightroom's color sliders work on top of it, but can't change what's in it.
- **It turns on** lens profile correction, chromatic aberration correction and noise reduction (30 luminance, 25 color). White balance stays As Shot.
- **It needs a Flexible Color preset** (NCP0310). Recipe converts other Picture Controls setting by setting, and says so.

| `--engine` | What it does |
| --- | --- |
| `default` | Matches the whole look, and falls back to setting by setting |
| `v5` | Matches the whole look, and stops with an error if it can't |
| `classic` | Converts setting by setting, so every setting stays editable in Lightroom. Further off |

`classic` adjusts tone and color to allow for the differences between the two programs. These options change how it works, and adding one selects it:

| Option | What it does |
| --- | --- |
| `--flatten-curves` | Turns the tone curve into Contrast, Highlights, Shadows, Whites and Blacks |
| `--densify-curves` | Adds points to the tone curve, so Lightroom's straight segments follow Nikon's smooth curve. Ignored with `--flatten-curves` |
| `--xmp-raw-stat-transfer` | Copies the settings across without adjusting tone and color |
| `--preserve-native-curve-points` | With the option above, keeps all 2 to 16 points of a Flexible Color curve |

## Convert many files

```sh
recipe batch "*.xmp" --to np3
recipe batch "presets/*/*.xmp" --to np3 --output-dir converted
```

Keep the quotes so Recipe expands the pattern. Each `*` covers one folder level, so the second line takes the presets in every folder inside `presets`. When two files would get the same output name, the first is converted and the other is reported.

Recipe converts files in parallel and continues after errors by default. With `--fail-fast` or `--continue-on-error=false`, it stops starting new files after the first error. Files already in progress finish. Use `--parallel 1 --fail-fast` to process one file at a time and stop at the first error.

## Inspect and compare

```sh
recipe inspect preset.np3
recipe inspect preset.np3 --binary
recipe diff original.np3 converted.xmp
```

`inspect` lists the settings as JSON. `--binary` shows an annotated hex dump of an NP3. `diff` lists the settings that differ between two presets of either format, and `--unified` shows the ones that match too.

## In scripts

Add `--json` for JSON on standard output, with the recipe card included. Messages go to standard error. The exit code is 0 when it worked.

```sh
recipe convert input.xmp --to np3 --output look.np3 --json
```

`recipe completion` writes completions for bash, zsh, fish and PowerShell. `recipe help convert` lists every option.
