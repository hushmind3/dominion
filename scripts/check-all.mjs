#!/usr/bin/env node
// Full gate, timed per stage. Independent stages run in parallel;
// the Rust test suite and the web build run after them (build
// needs typecheck-green sources, cargo is the long pole and gets
// the whole machine). Same checks as the old serial chain —
// nothing is skipped, and any stage failure fails the gate.
//
// Rust suites are split by profile, same test set overall:
// unit tests in debug (warm incremental compile, 58s run),
// e2e in release (82s run; at opt-level 0 it did not finish
// in 6 minutes). The bottleneck is compiling the monolith
// binary crate: ~360s of the 442s release e2e stage was
// compile, not test execution. Release is incremental now
// (Cargo.toml), so repeat gates only rebuild what changed.
import { spawn } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const web = join(root, "web");
const cargo = process.env.CARGO || join(process.env.HOME, ".cargo/bin/cargo");

function run(name, command, args, cwd) {
  return new Promise((resolve) => {
    const started = Date.now();
    const child = spawn(command, args, { cwd, stdio: ["ignore", "pipe", "pipe"] });
    let out = "";
    child.stdout.on("data", (d) => { out += d; });
    child.stderr.on("data", (d) => { out += d; });
    child.on("close", (code) => {
      const secs = ((Date.now() - started) / 1000).toFixed(1);
      console.log(`[${code === 0 ? "ok" : "FAIL"}] ${name} ${secs}s`);
      if (code !== 0) console.log(out.slice(-4000));
      resolve({ name, code, secs: Number(secs) });
    });
  });
}

const npm = (script) => ["npm", ["run", "-s", script], web];
const started = Date.now();

// Phase 1: independent, CPU-light gates in parallel.
const phase1 = await Promise.all([
  run("gate:frontend", ...npm("gate:frontend")),
  run("gate:ratchet", ...npm("gate:ratchet")),
  run("gate:quality", ...npm("gate:quality")),
  run("typecheck", ...npm("typecheck")),
]);

// Phase 2: the long pole alone, then the build.
const phase2 = [
  await run("cargo unit", cargo,
    ["test", "--locked", "--workspace", "--lib", "--bins"], root),
  await run("cargo e2e", cargo,
    ["test", "--locked", "--release", "--test", "e2e"], root),
];
phase2.push(await run("build", ...npm("build")));

const all = [...phase1, ...phase2];
const total = ((Date.now() - started) / 1000).toFixed(1);
console.log(`check-all: ${all.map((s) => `${s.name}=${s.secs}s`).join(" ")} total=${total}s`);
process.exit(all.every((s) => s.code === 0) ? 0 : 1);
