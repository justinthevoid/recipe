import assert from "node:assert/strict";
import test from "node:test";
import { releaseChanges } from "./release-changes.mjs";

const tag = "v3.0.0-beta.2";
const entry = (date) => `## [3.0.0-beta.2] - ${date}\r\n\r\n### Fixed\r\n- Batch\r\n`;
const publish = (text) => releaseChanges(text, tag, { publishing: true });

test("only previews accept an unreleased entry", () => {
  const text = entry("Unreleased");
  assert.equal(releaseChanges(text, tag, { publishing: false }), "### Fixed\n- Batch");
  assert.throws(() => publish(text), /release date/);
});

test("publish only the requested version with a calendar date and notes", () => {
  const text = entry("2028-02-29");
  assert.equal(publish(`## [Unreleased]\n\n${text}## [3.0.0-beta.1] - 2026-12-26\nOlder`), "### Fixed\n- Batch");
  for (const date of ["2027-02-29", "2027-13-01", "tomorrow"]) {
    assert.throws(() => publish(entry(date)), /release date/);
  }
  assert.throws(() => publish(text + text), /one CHANGELOG/);
  assert.throws(() => publish(text.replace("beta.2", "beta.20")), /one CHANGELOG/);
  assert.throws(() => publish(text.split("###")[0]), /Empty/);
});
