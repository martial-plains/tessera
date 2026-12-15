// Type-checks the frontend as one program. The files in src/ share one global scope, so they are
// joined first. The error count may only go down: it is compared with the number in typecheck-baseline.txt.
//   deno task typecheck           fails if there are more errors than the baseline
//   deno task typecheck update    writes the current count as the new baseline
const root = new URL("../", import.meta.url);
const names = [...Deno.readDirSync(new URL("src/", root))].filter((f) => f.name.endsWith(".ts")).map((f) => f.name).sort();
const dir = Deno.makeTempDirSync();
const all = names.map((n) => Deno.readTextFileSync(new URL(`src/${n}`, root))).join("\n") + "\nexport {};\n";
Deno.writeTextFileSync(`${dir}/all.ts`, all);
Deno.writeTextFileSync(`${dir}/deno.json`, JSON.stringify({
  compilerOptions: { strict: false, noImplicitAny: false, lib: ["dom", "dom.iterable", "esnext"] },
}));
const out = await new Deno.Command(Deno.execPath(), { args: ["check", "--config", `${dir}/deno.json`, `${dir}/all.ts`], stderr: "piped", stdout: "piped" }).output();
const text = new TextDecoder().decode(out.stderr).replace(/\x1b\[[0-9;]*m/g, "");
const count = (text.match(/TS\d+ \[ERROR\]/g) ?? []).length;
Deno.removeSync(dir, { recursive: true });
const file = new URL("typecheck-baseline.txt", root);
const baseline = Number(Deno.readTextFileSync(file).trim() || "0");
if (Deno.args[0] === "update") {
  Deno.writeTextFileSync(file, count + "\n");
  console.log(`Baseline is now ${count} type errors.`);
} else if (count > baseline) {
  console.error(`${count} type errors, but the baseline is ${baseline}. Fix the new ones (or run: deno task typecheck update).`);
  console.error(text.split("\n").filter((l) => /TS\d+ \[ERROR\]/.test(l)).slice(0, 15).join("\n"));
  Deno.exit(1);
} else {
  console.log(`${count} type errors (baseline ${baseline}).${count < baseline ? " Lower it with: deno task typecheck update" : ""}`);
}
