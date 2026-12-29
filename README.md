# Recipe

Recipe converts presets between Lightroom (XMP) and Nikon Picture Control (NP3), so you can shoot with your Lightroom look on a Nikon, or edit with your Nikon look in Lightroom.

**[Use it in your browser at recipe.shuttercoach.app](https://recipe.shuttercoach.app)**. There's nothing to install, and your files stay on your device.

[![The Recipe website, with a before and after photo and a button to choose a preset](web/docs/screenshots/convert-1440.png)](https://recipe.shuttercoach.app)

- **Both directions.** Drop in an XMP or an NP3 and Recipe works out which way to go.
- **Matches the whole look.** Going to Nikon, Recipe fits the Picture Control to the colors of the whole preset. It also gives you a recipe card with the white balance, exposure compensation and Active D-Lighting to set on the camera, because an NP3 can't store them.
- **Private.** Conversion runs on your computer or phone. Nothing is uploaded.
- **Free looks.** [Eight looks](https://recipe.shuttercoach.app/looks/) to download, each as an NP3 and an XMP.

Version 3 is in beta. Converted looks are close, not identical, so take a test shot before you rely on one.

## Will it work with my camera?

Recipe's NP3 files need a Nikon with **Flexible Color**: Z5II, Z5IIC, Z6III, Z8, Z9, Z50II, Z70, Z f or ZR. The Z8, Z9 and Z f need recent firmware. See [camera support](https://recipe.shuttercoach.app/camera-support/) for versions and card slots, and the [guides](https://recipe.shuttercoach.app/guides/) for getting a look onto the camera or into Lightroom.

## How close is it?

The scores are CIEDE2000, a measure of color difference. Below 1 is hard to see.

| Direction | Average difference | Tested on |
| --- | ---: | --- |
| Lightroom to Nikon | 2.5 | 20 presets and 4 Nikon Z f photos kept out of training, NX Studio against Camera Raw |
| Nikon to Lightroom | 1.06 | Our 8 free looks on raw files from 5 Nikon cameras, Camera Raw against NX Studio |

Nikon to Lightroom puts the colors in a table that can't be converted back, so keep the NP3. Picture Controls other than Flexible Color are converted setting by setting, which is further off. [How it was measured](docs/reverse-model.md#v5-training-and-accuracy), and [what doesn't carry over](docs/known-conversion-limitations.md).

## Command line

Download the tool for Windows, macOS or Linux from [Releases](https://github.com/justinthevoid/recipe/releases). While version 3 is in beta, GitHub marks an older version as "Latest", so pick the newest one at the top of the list.

```sh
recipe convert portrait.xmp --to np3
recipe convert preset.np3 --to xmp
recipe batch "*.xmp" --to np3
```

Matching a Lightroom preset takes a few seconds. Add `--engine classic` for a quick setting-by-setting conversion without a recipe card. [Setup and all options](docs/command-line.md)

## Building from source

You need stable [Rust](https://rustup.rs). The website also needs [Bun](https://bun.sh) and Node.js 24.

```sh
# The command line tool, in crates/target/release
cargo build --release --locked --manifest-path crates/Cargo.toml -p recipe-cli

# The website, on a local address
rustup target add wasm32-unknown-unknown
bun install --frozen-lockfile
bun run dev
```

The command line tool and the website run the same Rust converter, in `crates/recipe-core`. An earlier Go version in `internal/` stays as a check: every change is run through both, and their output must match byte for byte. [How it fits together](docs/architecture.md)

## Documentation

- [Command line](docs/command-line.md)
- [What doesn't carry over](docs/known-conversion-limitations.md)
- [How settings are mapped](docs/parameter-mapping.md)
- [How Lightroom looks are matched](docs/reverse-model.md)
- [The NP3 file format](docs/np3-format-specification.md)
- [Reading what a preset contains](docs/preset-inspection.md)
- [Changelog](CHANGELOG.md)

## Help and contributing

If a look comes out wrong, [open an issue](https://github.com/justinthevoid/recipe/issues/new/choose) and say which camera and preset you used. To work on the code, start with [CONTRIBUTING.md](CONTRIBUTING.md).

Recipe is free. If it's useful to you, you can support it on [GitHub Sponsors](https://github.com/sponsors/justinthevoid) or [Ko-fi](https://ko-fi.com/joltik).

## License

[MIT](LICENSE). Some of the Rust code is adapted from Go and carries its [BSD license](crates/recipe-core/GO-LICENSE).

The NP3 format was analyzed through clean-room methods for interoperability purposes, protected under DMCA Section 1201(f). Recipe isn't affiliated with or endorsed by Nikon or Adobe.
