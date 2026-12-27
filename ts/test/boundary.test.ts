import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const ROOT = join(import.meta.dirname, "../..");
const SRC = join(ROOT, "ts/src");

/** Every module a file names: static, re-exported, bare and dynamic imports. */
function importsOf(source: string): readonly string[] {
  return [...source.matchAll(/(?:\bfrom\s*|\b(?:import|require)\s*\(?\s*)["']([^"'\s]+)["']/g)].map((match) => match[1] ?? "");
}

describe("the package stands on its own", () => {
  const all = readdirSync(SRC, { recursive: true, encoding: "utf8" }).filter((file) => /\.tsx?$/.test(file));
  const files = all.filter((file) => !file.startsWith("solid/"));

  it("sees every form of import", () => {
    const source = 'import a from "a";\nexport * from "b";\nimport "c";\nawait import("d");\nrequire("e");\nimport type { F } from "./f.js";';
    expect(importsOf(source)).toEqual(["a", "b", "c", "d", "e", "./f.js"]);
  });

  it("imports only its own files", () => {
    expect(files).toContain("index.ts");
    const outside = files.flatMap((file) =>
      importsOf(readFileSync(join(SRC, file), "utf8"))
        .filter((name) => !/^\.\/[\w-]+\.js$/.test(name) || !files.includes(name.slice(2).replace(/\.js$/, ".ts")))
        .map((name) => `${file}: ${name}`),
    );
    expect(outside).toEqual([]);
  });

  it("keeps Solid in the view, the only part that may import it", () => {
    const view = all.filter((file) => file.startsWith("solid/"));
    expect(view).toContain("solid/index.tsx");
    const named = new Set(view.flatMap((file) => importsOf(readFileSync(join(SRC, file), "utf8"))));
    expect([...named].sort()).toEqual(["../index.js", "./url.js", "@solidjs/web", "solid-js"]);
  });

  it("has no runtime dependencies or install scripts", () => {
    const manifest = JSON.parse(readFileSync(join(ROOT, "package.json"), "utf8")) as Record<string, unknown>;
    for (const field of ["dependencies", "optionalDependencies", "bundledDependencies"]) {
      expect(manifest[field], field).toBeUndefined();
    }
    // A plain install must not pull Solid in.
    const optional = { optional: true };
    expect(Object.keys(manifest["peerDependencies"] as object).sort()).toEqual(["@solidjs/web", "solid-js"]);
    expect(manifest["peerDependenciesMeta"]).toEqual({ "@solidjs/web": optional, "solid-js": optional });
    const scripts = Object.keys(manifest["scripts"] as Record<string, string>);
    expect(scripts.filter((name) => /^(?:pre|post)?(?:install|prepare|pack)$/.test(name))).toEqual([]);
  });
});
