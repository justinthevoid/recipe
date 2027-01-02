// Pull requests can preview an unfinished release. A tag must have a dated entry.
export function releaseChanges(changelog, tag, { publishing }) {
  const prefix = `[${tag.slice(1)}] - `;
  const matches = changelog.split(/^## /m).filter((section) => section.startsWith(prefix));
  if (matches.length !== 1) throw Error(`Expected one CHANGELOG.md section for ${tag}`);
  const [heading, ...body] = matches[0].split(/\r?\n/);
  const date = heading.slice(prefix.length).trim();
  if (publishing || date !== "Unreleased") {
    const parsed = new Date(date);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date) || !Number.isFinite(parsed.valueOf()) || parsed.toISOString().slice(0, 10) !== date) {
      throw Error(`Set a release date (YYYY-MM-DD) in CHANGELOG.md for ${tag} before tagging`);
    }
  }
  const changes = body.join("\n").trim();
  if (!changes) throw Error(`Empty release notes for ${tag}`);
  return changes;
}
