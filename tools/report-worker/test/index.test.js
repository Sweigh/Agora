// node --test test/  (Node 20+: global WebCrypto, atob / btoa)
import { test } from "node:test";
import assert from "node:assert/strict";
import { generateKeyPairSync, createPublicKey, verify } from "node:crypto";
import { __test } from "../src/index.js";

const { validate, buildIssue, clean, privateKeyDer } = __test;

test("validate: kinds, required text, types, length caps", () => {
  assert.ok(validate({ kind: "bug", what: "Search finds nothing" }).report);
  assert.match(validate({ kind: "spam", what: "hello there" }).error, /Unknown report type/);
  assert.match(validate({ kind: "bug", what: "hi" }).error, /few words/);
  assert.match(validate({ kind: "bug", what: "ok ok ok", steps: 5 }).error, /must be text/);
  assert.equal(validate({ kind: "bug", what: "x".repeat(9000) }).report.what.length, 4000);
  assert.equal(validate({ kind: "feature", what: "  an idea  " }).report.what, "an idea");
});

test("clean: no session ids, no @mentions", () => {
  const s = clean("my sessid 0123456789abcdef0123456789ABCDEF ping @someone and a@b");
  assert.ok(!/[0-9a-f]{32}/i.test(s));
  assert.ok(s.includes("[removed: looks like a session id]"));
  assert.ok(!s.includes("@someone"));
});

test("buildIssue: title from the first line, sections, labels, fenced item", () => {
  const { report } = validate({
    kind: "bug",
    what: "\nQuick check shows no columns\nmore detail",
    steps: "Ctrl+Shift+D on a unique",
    item: "Rarity: Unique\n```odd```",
    environment: "Windows: Windows 11\nLeague: Forbidden Rites",
    version: "0.7.1",
    game: "Path of Exile 2",
  });
  const issue = buildIssue(report);
  assert.equal(issue.title, "[Bug] Quick check shows no columns");
  assert.deepEqual(issue.labels, ["bug", "from-app"]);
  assert.ok(issue.body.includes("### What happened?"));
  assert.ok(issue.body.includes("~~~~text\nRarity: Unique"), "item with ``` uses a ~~~~ fence");
  assert.ok(issue.body.includes("- Agora: 0.7.1\n- Game: Path of Exile 2\n- Windows: Windows 11"));
  const idea = buildIssue(validate({ kind: "feature", what: "x".repeat(120) }).report);
  assert.ok(idea.title.startsWith("[Idea] ") && idea.title.endsWith("…") && idea.title.length === 7 + 80);
  assert.deepEqual(idea.labels, ["enhancement", "from-app"]);
});

test("privateKeyDer: GitHub's PKCS#1 key imports into WebCrypto and signs", async () => {
  const { privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
  const pkcs1 = privateKey.export({ type: "pkcs1", format: "pem" });
  const pkcs8 = privateKey.export({ type: "pkcs8", format: "pem" });
  assert.ok(pkcs1.includes("BEGIN RSA PRIVATE KEY"));
  for (const pem of [pkcs1, pkcs8]) {
    const key = await crypto.subtle.importKey(
      "pkcs8", privateKeyDer(pem), { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, false, ["sign"],
    );
    const data = new TextEncoder().encode("header.payload");
    const sig = new Uint8Array(await crypto.subtle.sign("RSASSA-PKCS1-v1_5", key, data));
    assert.ok(verify("sha256", data, createPublicKey(privateKey), sig), "signature verifies with the public key");
  }
});

test("fetch handler: GitHub App token, issue creation, label retry, rate limit", async () => {
  const { default: worker } = await import("../src/index.js");
  const { privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
  const store = new Map();
  const env = {
    GITHUB_OWNER: "Sweigh", GITHUB_REPO: "Agora-releases", GITHUB_APP_ID: "123", GITHUB_INSTALLATION_ID: "456",
    GITHUB_APP_PRIVATE_KEY: privateKey.export({ type: "pkcs1", format: "pem" }),
    REPORTS_KV: { get: async (k) => store.get(k) ?? null, put: async (k, v) => { store.set(k, v); } },
  };
  const calls = [];
  let issueAttempts = 0;
  globalThis.fetch = async (url, init) => {
    calls.push({ url, body: init.body ? JSON.parse(init.body) : null, auth: init.headers.Authorization });
    if (url.endsWith("/access_tokens")) {
      return new Response(JSON.stringify({ token: "ghs_test", expires_at: new Date(Date.now() + 3600e3).toISOString() }), { status: 201 });
    }
    issueAttempts++;
    // First issue attempt: pretend the "from-app" label is unknown
    if (issueAttempts === 1) return new Response("{}", { status: 422 });
    return new Response(JSON.stringify({ number: 42, html_url: "https://github.com/Sweigh/Agora-releases/issues/42" }), { status: 201 });
  };
  const send = (body) => worker.fetch(new Request("https://w.example/report", {
    method: "POST", body: JSON.stringify(body), headers: { "CF-Connecting-IP": "1.2.3.4" },
  }), env);

  const ok = await send({ kind: "bug", what: "Search finds nothing", version: "0.7.1" });
  assert.equal(ok.status, 200);
  assert.deepEqual(await ok.json(), { number: 42, url: "https://github.com/Sweigh/Agora-releases/issues/42" });
  assert.ok(calls[0].url.endsWith("/app/installations/456/access_tokens"));
  assert.match(calls[0].auth, /^Bearer [\w-]+\.[\w-]+\.[\w-]+$/, "a signed JWT for the token request");
  assert.equal(calls[1].auth, "Bearer ghs_test");
  assert.deepEqual(calls[1].body.labels, ["bug", "from-app"]);
  assert.equal(calls[2].body.labels, undefined, "retried without labels after 422");

  // Bad input never reaches GitHub; the 6th report in an hour is refused
  assert.equal((await send({ kind: "bug", what: "x" })).status, 400);
  for (let i = 0; i < 4; i++) assert.equal((await send({ kind: "bug", what: "again and again" })).status, 200);
  const sixth = await send({ kind: "bug", what: "one too many" });
  assert.equal(sixth.status, 429);
  assert.match((await sixth.json()).error, /Too many reports/);
  assert.equal((await worker.fetch(new Request("https://w.example/report"), env)).status, 405);
  assert.equal((await worker.fetch(new Request("https://w.example/other", { method: "POST" }), env)).status, 404);
});
