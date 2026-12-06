#!/usr/bin/env node
// Verifies that the object oxblade-matice emits drives the upstream JavaScript helper, the npm
// package `matice`, unchanged. A maintainer check, not a test: it needs Node 18+ and npm, and it
// downloads the package and checks its integrity against the pin below.
//
//   node conformance/js/verify.mjs          from the repository root
//
// Three loading flows, each in its own JavaScript context, as three pages would:
//   1. PHP's fixture for the tree of upstream's own JavaScript test, in an inline classic script
//      (the port reproduces those bytes: tests/translations.rs and tests/generate.rs).
//   2. The generated file with its export statement, imported and assigned to the global.
//   3. The real page `cargo run --example quickstart` prints, in an inline classic script.

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { tmpdir } from "os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import vm from "node:vm";

const VERSION = "1.2.0";
const INTEGRITY = "sha512-TMcWkKWctB8kc41UtYxTei8EPRNRBZur3FOLI5glxoxFDyhuW0pMIMwzzSZozATd9vYbk+4uh5dxdtGN+M2PJA==";
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => fs.readFileSync(path.join(root, file), "utf8");
const fixture = (group, id) =>
  JSON.parse(read(`conformance/fixtures/${group}.json`)).cases.find((entry) => entry.id === id).out;

let failed = 0;
const check = (flow, what, actual, expected) => {
  const ok = JSON.stringify(actual) === JSON.stringify(expected);
  if (!ok) failed += 1;
  console.log(`${ok ? "ok  " : "FAIL"} ${flow}: ${what}${ok ? "" : ` -> got ${JSON.stringify(actual)}, want ${JSON.stringify(expected)}`}`);
};

// 1. The helper, as npm ships it.
const work = fs.mkdtempSync(path.join(tmpdir(), "oxblade-matice-js-"));
const tarball = execFileSync("npm", ["pack", `matice@${VERSION}`, "--silent"], { cwd: work, stdio: ["ignore", "pipe", "ignore"] })
  .toString()
  .trim();
const digest = "sha512-" + createHash("sha512").update(fs.readFileSync(path.join(work, tarball))).digest("base64");
if (digest !== INTEGRITY) {
  console.error(`FAIL matice@${VERSION}: integrity ${digest} is not the pinned one`);
  process.exit(1);
}
execFileSync("tar", ["xzf", tarball], { cwd: work });
const dist = path.join(work, "package/dist");

// A fresh context with the helper loaded, after `prepare` ran the page's script in it.
function page(flow, prepare) {
  const context = vm.createContext({});
  prepare(context);
  const cache = new Map();
  const load = (file) => {
    if (cache.has(file)) return cache.get(file).exports;
    const module = { exports: {} };
    cache.set(file, module);
    const source = fs.readFileSync(file, "utf8");
    const wrapper = vm.runInContext(`(function (exports, require, module) {\n${source}\n})`, context, { filename: file });
    const require = (id) => {
      const resolved = [path.resolve(path.dirname(file), `${id}.js`), path.resolve(dist, `${id}.js`)].find((candidate) => fs.existsSync(candidate));
      if (!resolved) throw new Error(`cannot find ${id} from ${file}`);
      return load(resolved);
    };
    wrapper(module.exports, require, module);
    return module.exports;
  };
  return { context, helper: load(path.join(dist, "matice.js")) };
}

// What upstream's own test (tests/js/manage_translation.test.ts) expects from its object.
function expectUpstream(flow, helper) {
  check(flow, "locales()", helper.locales(), ["en", "fr"]);
  check(flow, "trans('greet.me')", helper.trans("greet.me"), "Hello!");
  try {
    helper.trans("greet.unknown");
    check(flow, "trans of a missing key throws", "no error", "an error");
  } catch (error) {
    check(flow, "trans of a missing key throws", String(error), 'Translation key not found : "greet.unknown" -> Exactly "unknown" not found');
  }
  check(flow, "__ of a missing key returns the key", helper.__("greet.unknown"), "greet.unknown");
  check(flow, "transChoice('balance', 8578442, {name})", helper.transChoice("balance", 8578442, { name: "Ekcel" }), " You are awesome Ekcel; 8578442 Million Dollars");
  check(flow, "trans('greet.people', {args: {count: 0}, pluralize: true})", helper.trans("greet.people", { args: { count: 0 }, pluralize: true }), "Hello Ekcel!");
  check(flow, "transChoice('pluralTwoSegmentsWithComma', 2)", helper.transChoice("pluralTwoSegmentsWithComma", 2), "Many, users. Yeah, comma again");
  check(flow, "trans('balance', {args: {count: 2853}, pluralize: true})", helper.trans("balance", { args: { count: 2853 }, pluralize: true }), " a middle man");
  check(flow, "trans('greet.me', { locale: 'fr' })", helper.trans("greet.me", { locale: "fr" }), "Bonjour!");
  check(flow, "transChoice('greet.me', 1, undefined, 'fr')", helper.transChoice("greet.me", 1, undefined, "fr"), "Bonjour!");
  helper.setLocale("fr");
  check(flow, "getLocale() after setLocale('fr')", helper.getLocale(), "fr");
  check(flow, "trans('greet.meMore') falls back to en", helper.__("greet.meMore"), "Hello Ekcel Henrich!");
  check(flow, "a key with one dot", helper.trans("Key with one dot. Should be OK"), "Avec un point, c'est bien.");
  check(flow, "a key with several dots", helper.trans("Key with dots. Should be better..."), "Avec plusieurs points, c'est mieux...");
  check(flow, "MaticeLocalizationConfig", [helper.MaticeLocalizationConfig.locale, helper.MaticeLocalizationConfig.fallbackLocale], ["fr", "en"]);
}

const json = fixture("translations", "tree-upstream-js-test").json;
if (typeof json !== "string") throw new Error("the fixture has no JSON");

// 1. Inline classic script: `const Matice` is a global lexical binding the helper reads.
{
  const { helper } = page("inline", (context) => {
    vm.runInContext(`const Matice = {\n  locale: 'en',\n  fallbackLocale: 'en',\n  translations: ${json}\n}\n`, context);
  });
  expectUpstream("inline", helper);
}

// 2. The generated file, imported, then assigned to the global before the helper loads, as a
//    page does with `window.Matice = Matice`.
{
  const file = fixture("generate", "js-test-object");
  const bundled = path.join(work, "matice_translations.mjs");
  fs.writeFileSync(bundled, `${file}\n`);
  const module = await import(pathToFileURL(bundled).href);
  const { helper } = page("bundled", (context) => {
    vm.runInContext(`globalThis.Matice = ${JSON.stringify(module.Matice)}`, context);
  });
  expectUpstream("bundled", helper);
}

// 3. The real page of the quick start: `lang/en/greet.json` and `lang/fr.json`, locale fr.
{
  const html = execFileSync("cargo", ["run", "--quiet", "--example", "quickstart"], {
    cwd: root,
    stdio: ["ignore", "pipe", "inherit"],
  }).toString();
  const body = html.split('<script id="matice-translations">')[1].split("</script>")[0];
  const { helper } = page("quick start", (context) => vm.runInContext(body, context));
  check("quick start", "trans('hello')", helper.trans("hello"), "Bonjour :name!");
  check("quick start", "trans('greet.hello') falls back to en", helper.trans("greet.hello"), "Hello :name!");
  check("quick start", "trans('greet.hello', {args: {name}})", helper.trans("greet.hello", { args: { name: "Ada" } }), "Hello Ada!");
  check("quick start", "locales()", helper.locales(), ["fr", "en"]);
  helper.setLocale("en");
  check("quick start", "trans('greet.hello') in en", helper.trans("greet.hello"), "Hello :name!");
  check("quick start", "__('hello') in en returns the key", helper.__("hello"), "hello");
}

fs.rmSync(work, { recursive: true, force: true });
console.log(failed ? `FAIL ${failed} check(s)` : `ok matice@${VERSION} reads the object in every loading flow`);
process.exit(failed ? 1 : 0);
