// Builds web/index.html from the pieces in frontend/.
//   deno task build    writes web/index.html (the Rust server embeds it)
//   deno task check    builds to a temporary file and fails if web/index.html is out of date
//   deno task watch    rebuilds when a file in frontend/ changes
//
// The scripts in frontend/src share one global scope, in file-name order, exactly as
// the old single <script> did. Each file is TypeScript, so types can be added a file at a time.
import * as esbuild from "npm:esbuild@0.24.2";

const root = new URL("../", import.meta.url);
const read = (p: string) => Deno.readTextFileSync(new URL(p, root));

async function build(): Promise<string> {
  const template = read("index.template.html");
  const css = read("styles.css").trimEnd();
  const names = [...Deno.readDirSync(new URL("src/", root))]
    .filter((f) => f.isFile && f.name.endsWith(".ts")).map((f) => f.name).sort();
  const parts: string[] = [];
  for (const name of names) {
    const source = read(`src/${name}`);
    // Only the first file keeps "use strict", which covers the whole script.
    const out = await esbuild.transform(source, {
      loader: "ts", target: "esnext", charset: "utf8", legalComments: "none", minifyWhitespace: true, sourcefile: name,
    });
    parts.push(out.code.replace(/^"use strict";\n/, name === names[0] ? '"use strict";\n' : ""));
  }
  const js = parts.join("\n").trimEnd();
  if (!template.includes("/*@CSS@*/") || !template.includes("/*@JS@*/")) throw new Error("index.template.html lost its markers");
  // Functions, not strings, so a "$&" inside the code is not read as a replacement pattern.
  return template.replace("/*@CSS@*/", () => css).replace("/*@JS@*/", () => js);
}

const target = new URL("../web/index.html", root);
const mode = Deno.args[0] ?? "build";
try {
  const html = await build();
  if (mode === "check") {
    const current = Deno.readTextFileSync(target);
    if (current !== html) {
      console.error("web/index.html is out of date. Run: deno task build");
      Deno.exit(1);
    }
    console.log("web/index.html is up to date.");
  } else {
    Deno.writeTextFileSync(target, html);
    console.log(`Wrote web/index.html (${(html.length / 1024).toFixed(0)} KB from ${read("styles.css").split("\n").length} CSS lines)`);
  }
} finally {
  await esbuild.stop();
}

if (mode === "watch") {
  console.log("Watching frontend/ …");
  let busy = false;
  for await (const _ of Deno.watchFs(new URL(".", root))) {
    if (busy) continue;
    busy = true;
    setTimeout(async () => {
      try { Deno.writeTextFileSync(target, await build()); console.log("Rebuilt"); }
      catch (e) { console.error(e); } finally { await esbuild.stop(); busy = false; }
    }, 150);
  }
}
