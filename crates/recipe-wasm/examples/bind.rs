#![forbid(unsafe_code)]
// Use the same wasm-bindgen version as the guest without installing a global CLI.
fn main() {
    let mut args = std::env::args_os().skip(1);
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(args.next().expect("input wasm path"))
        .web(true)
        .unwrap()
        .typescript(true)
        .generate(args.next().expect("output directory"))
        .unwrap();
}
