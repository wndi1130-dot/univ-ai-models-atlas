#!/usr/bin/env node
// Zero-dependency Rust<->JS URL authority parity gate.
//
// Reads the shared `URL_CASES` matrix straight out of
// `tools/atlas-sync/src/lib.rs`, extracts `safeUrl` (plus its helpers and the
// `URL_BAD_CHAR` literal) from `assets/atlas.js`, and fails non-zero on any
// disagreement between `is_safe_http_url` and `safeUrl`.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const libPath = path.join(root, "tools", "atlas-sync", "src", "lib.rs");
const jsPath = path.join(root, "assets", "atlas.js");

// ---------- Rust side: parse URL_CASES ----------

function unescapeRust(s) {
  let out = "";
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c !== "\\") {
      out += c;
      continue;
    }
    const n = s[++i];
    if (n === "\\") out += "\\";
    else if (n === '"') out += '"';
    else if (n === "n") out += "\n";
    else if (n === "r") out += "\r";
    else if (n === "t") out += "\t";
    else if (n === "0" && s[i + 1] !== "x") out += "\0";
    else if (n === "u" && s[i + 1] === "{") {
      const close = s.indexOf("}", i + 2);
      if (close < 0) throw new Error(`bad \\u escape in ${JSON.stringify(s)}`);
      out += String.fromCodePoint(parseInt(s.slice(i + 2, close), 16));
      i = close;
    } else throw new Error(`unsupported Rust escape \\${n} in ${JSON.stringify(s)}`);
  }
  return out;
}

function parseUrlCases(libSource) {
  const start = libSource.indexOf("const URL_CASES:");
  if (start < 0) throw new Error("URL_CASES not found in lib.rs");
  const open = libSource.indexOf("&[", start);
  const end = libSource.indexOf("];", open);
  if (open < 0 || end < 0) throw new Error("URL_CASES array bounds not found");
  const body = libSource.slice(open + 2, end);
  const re = /\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*(true|false)\s*\)/g;
  const cases = [];
  let m;
  while ((m = re.exec(body)) !== null) {
    cases.push([unescapeRust(m[1]), m[2] === "true"]);
  }
  if (cases.length === 0) throw new Error("URL_CASES parsed to zero rows");
  return cases;
}

// ---------- JS side: extract safeUrl and helpers ----------

function extractFunction(source, name) {
  const sig = new RegExp(`function\\s+${name}\\s*\\(`);
  const match = sig.exec(source);
  if (!match) throw new Error(`function ${name} not found in atlas.js`);
  const open = source.indexOf("{", match.index);
  if (open < 0) throw new Error(`function ${name} body not found`);
  let depth = 0;
  for (let i = open; i < source.length; i++) {
    const c = source[i];
    if (c === "{") depth++;
    else if (c === "}") {
      depth--;
      if (depth === 0) return source.slice(match.index, i + 1);
    }
  }
  throw new Error(`function ${name} body is unbalanced`);
}

const libSource = fs.readFileSync(libPath, "utf8");
const jsSource = fs.readFileSync(jsPath, "utf8");

const badCharMatch = /var\s+URL_BAD_CHAR\s*=\s*(\/.*\/);/.exec(jsSource);
if (!badCharMatch) throw new Error("URL_BAD_CHAR literal not found in atlas.js");

const factoryBody = [
  `var URL_BAD_CHAR = ${badCharMatch[1]};`,
  extractFunction(jsSource, "looksNumericLastLabel"),
  extractFunction(jsSource, "isStrictIpv4"),
  extractFunction(jsSource, "safeUrl"),
  "return safeUrl;",
].join("\n");
// `new Function` bodies run in global scope, so `URL` is Node's global WHATWG URL.
const safeUrl = new Function(factoryBody)();

// ---------- Compare ----------

const cases = parseUrlCases(libSource);
const mismatches = [];
for (const [url, expected] of cases) {
  const actual = safeUrl(url) !== "";
  if (actual !== expected) {
    mismatches.push({ url, expected, actual });
  }
}

if (mismatches.length > 0) {
  for (const { url, expected, actual } of mismatches) {
    console.error(
      `URL parity mismatch: ${JSON.stringify(url)} Rust=${expected} JS=${actual}`
    );
  }
  console.error(`${mismatches.length} mismatch(es) across ${cases.length} URL_CASES`);
  process.exit(1);
}

console.log(`URL parity OK: ${cases.length} cases agree between Rust and JS`);
