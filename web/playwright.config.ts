import { defineConfig } from "@playwright/test";

const baseURL = "http://127.0.0.1:4378";
export default defineConfig({
	testDir: "./e2e",
	workers: 1,
	timeout: 60_000,
	use: {
		baseURL,
		launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH },
	},
	webServer: {
		command: "bun run preview --host 127.0.0.1 --port 4378",
		url: baseURL,
	},
});
