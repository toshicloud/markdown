/**
 * Second half of the build: `tsc` leaves JSX as it is, for bundlers that compile Solid themselves (the
 * `solid` export condition). This compiles a DOM version next to it for everyone else.
 */
import { copyFileSync, readFileSync, writeFileSync } from "node:fs";
import { transform } from "@solidjs/compiler";

const out = new URL("../dist/solid/", import.meta.url);
const { code } = transform(readFileSync(new URL("index.jsx", out), "utf8"), { filename: "index.jsx", generate: "dom" });
writeFileSync(new URL("index.js", out), code.endsWith("\n") ? code : `${code}\n`);
copyFileSync(new URL("../ts/src/solid/styles.css", import.meta.url), new URL("styles.css", out));
