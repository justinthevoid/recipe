import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Pages' Linux build image does not put Cargo on PATH. Keep the toolchain
// inside this disposable build, without updating user profiles or global tools.
export async function provisionPagesRust() {
	if (process.platform !== "linux" || process.arch !== "x64") {
		throw new Error("Expected a Linux x64 Cloudflare Pages builder");
	}
	const home = mkdtempSync(join(tmpdir(), "recipe-rust-"));
	const url =
		"https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-unknown-linux-gnu/rustup-init";
	const download = await fetch(url);
	if (!download.ok) throw new Error(`rustup download failed: ${download.status}`);
	const bytes = new Uint8Array(await download.arrayBuffer());
	// Pinned from the matching rustup-init.sha256 release file.
	if (
		createHash("sha256").update(bytes).digest("hex") !==
		"dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13"
	) {
		throw new Error("Unexpected rustup installer checksum");
	}
	const installer = join(home, "rustup-init");
	writeFileSync(installer, bytes, { mode: 0o700 });
	process.env.CARGO_HOME = join(home, "cargo");
	process.env.RUSTUP_HOME = join(home, "rustup");
	process.env.CARGO_PROFILE_DEV_DEBUG = "0";
	execFileSync(
		installer,
		[
			"-y",
			"--no-modify-path",
			"--profile",
			"minimal",
			"--default-toolchain",
			"1.100.1",
			"--target",
			"wasm32-unknown-unknown",
		],
		{ stdio: "inherit" },
	);
	process.env.PATH = `${process.env.CARGO_HOME}/bin:${process.env.PATH}`;
}
