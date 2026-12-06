/**
 * Agora report relay (Cloudflare Worker).
 *
 * Agora's Help page sends a short report here (POST /report, JSON); this
 * Worker checks it, limits how often one connection can report, and creates
 * an issue on Agora's repo (Sweigh/Agora) through a GitHub App that may only
 * touch issues of that repo. The App's private key lives here as a Worker
 * secret, never in Agora: anything shipped in the app can be extracted.
 *
 * Setup: see ../README.md.
 *
 * Request:  {"kind": "bug" | "feature", "what": "...", "steps"?: "...",
 *            "item"?: "...", "environment"?: "...", "version"?: "...", "game"?: "..."}
 * Response: 200 {"number": 42, "url": "https://github.com/.../issues/42"}
 *           4xx/5xx {"error": "message for the user"}
 */

const LIMITS = { what: 4000, steps: 4000, item: 6000, environment: 1500, version: 60, game: 60 };
const MAX_BODY_BYTES = 32 * 1024;
/** Reports per connection (hashed IP) per hour, and for everyone per UTC day */
const PER_HOUR = 5;
const PER_DAY_TOTAL = 100;

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname !== "/report") return json({ error: "Not found" }, 404);
    if (request.method !== "POST") return json({ error: "Use POST" }, 405);

    const text = await request.text();
    if (text.length > MAX_BODY_BYTES) return json({ error: "The report is too long." }, 413);
    let input;
    try {
      input = JSON.parse(text);
    } catch {
      return json({ error: "The report couldn't be read." }, 400);
    }
    const checked = validate(input);
    if (checked.error) return json({ error: checked.error }, 400);

    const limited = await rateLimit(request, env);
    if (limited) return json({ error: limited }, 429);

    try {
      const issue = await createIssue(env, checked.report);
      return json({ number: issue.number, url: issue.html_url });
    } catch (e) {
      console.error("createIssue failed:", e && e.message);
      return json({ error: "GitHub didn't accept the report. Please try again later." }, 502);
    }
  },
};

// ---------------------------------------------------------------- checks

function validate(input) {
  if (!input || typeof input !== "object") return { error: "The report is empty." };
  const kind = input.kind === "feature" ? "feature" : input.kind === "bug" ? "bug" : null;
  if (!kind) return { error: "Unknown report type." };
  const report = { kind };
  for (const [key, max] of Object.entries(LIMITS)) {
    const v = input[key];
    if (v == null) { report[key] = ""; continue; }
    if (typeof v !== "string") return { error: `"${key}" must be text.` };
    report[key] = v.trim().slice(0, max);
  }
  if (report.what.length < 5) return { error: "Please describe the problem in a few words." };
  return { report };
}

/** Coarse limits in KV (eventually consistent: a burst can slip a few past) */
async function rateLimit(request, env) {
  if (!env.REPORTS_KV) return null;
  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const hash = await sha256Hex(`${env.RATE_SALT || "agora"}:${ip}`);
  const hour = Math.floor(Date.now() / 3_600_000);
  const day = new Date().toISOString().slice(0, 10);
  const hourKey = `ip:${hash}:${hour}`;
  const dayKey = `day:${day}`;
  const [h, d] = await Promise.all([env.REPORTS_KV.get(hourKey), env.REPORTS_KV.get(dayKey)]);
  if (Number(h || 0) >= PER_HOUR) return "Too many reports from this connection. Please try again in an hour.";
  if (Number(d || 0) >= PER_DAY_TOTAL) return "Reports are paused for today. Please try again tomorrow or report on GitHub.";
  await Promise.all([
    env.REPORTS_KV.put(hourKey, String(Number(h || 0) + 1), { expirationTtl: 7200 }),
    env.REPORTS_KV.put(dayKey, String(Number(d || 0) + 1), { expirationTtl: 172800 }),
  ]);
  return null;
}

// ---------------------------------------------------------------- the issue

/** No @mentions (they would notify people), no session ids (32 hex characters) */
function clean(s) {
  return s
    .replace(/\b[0-9a-fA-F]{32}\b/g, "[removed: looks like a session id]")
    .replace(/@(?=[A-Za-z0-9])/g, "@​");
}

function fenced(s) {
  const fence = s.includes("```") ? "~~~~" : "```";
  return `${fence}text\n${s}\n${fence}`;
}

function buildIssue(r) {
  const what = clean(r.what);
  const firstLine = what.split("\n").map((l) => l.trim()).find(Boolean) || "Report";
  const summary = firstLine.length > 80 ? `${firstLine.slice(0, 79)}…` : firstLine;
  const bug = r.kind === "bug";
  const parts = [];
  parts.push(`### ${bug ? "What happened?" : "Idea"}\n\n${what}`);
  if (r.steps) parts.push(`### ${bug ? "What were they doing?" : "What would it help with?"}\n\n${clean(r.steps)}`);
  if (r.item) parts.push(`### Item text\n\n${fenced(clean(r.item))}`);
  const setup = [
    r.version && `- Agora: ${clean(r.version)}`,
    r.game && `- Game: ${clean(r.game)}`,
    ...clean(r.environment).split("\n").filter((l) => l.trim()).map((l) => `- ${l.trim()}`),
  ].filter(Boolean);
  if (setup.length) parts.push(`### Setup\n\n${setup.join("\n")}`);
  parts.push("<sub>Sent from Agora's Help page.</sub>");
  return {
    title: `${bug ? "[Bug]" : "[Idea]"} ${summary}`,
    body: parts.join("\n\n"),
    labels: [bug ? "bug" : "enhancement", "from-app"],
  };
}

async function createIssue(env, report) {
  const token = await installationToken(env);
  const issue = buildIssue(report);
  const post = (payload) =>
    fetch(`https://api.github.com/repos/${env.GITHUB_OWNER}/${env.GITHUB_REPO}/issues`, {
      method: "POST",
      headers: ghHeaders(`Bearer ${token}`),
      body: JSON.stringify(payload),
    });
  let res = await post(issue);
  // A label the repo doesn't have: create the issue without labels rather than lose it
  if (res.status === 422) res = await post({ title: issue.title, body: issue.body });
  if (!res.ok) throw new Error(`GitHub ${res.status}: ${(await res.text()).slice(0, 200)}`);
  return res.json();
}

// ---------------------------------------------------------------- GitHub App auth

let cachedToken = null; // { token, expiresAt (ms) }, per Worker instance

async function installationToken(env) {
  if (cachedToken && cachedToken.expiresAt - Date.now() > 120_000) return cachedToken.token;
  const jwt = await appJwt(env);
  const res = await fetch(`https://api.github.com/app/installations/${env.GITHUB_INSTALLATION_ID}/access_tokens`, {
    method: "POST",
    headers: ghHeaders(`Bearer ${jwt}`),
  });
  if (!res.ok) throw new Error(`Installation token ${res.status}: ${(await res.text()).slice(0, 200)}`);
  const data = await res.json();
  cachedToken = { token: data.token, expiresAt: Date.parse(data.expires_at) };
  return data.token;
}

async function appJwt(env) {
  const now = Math.floor(Date.now() / 1000);
  const enc = (o) => b64url(new TextEncoder().encode(JSON.stringify(o)));
  const unsigned = `${enc({ alg: "RS256", typ: "JWT" })}.${enc({ iat: now - 60, exp: now + 540, iss: String(env.GITHUB_APP_ID) })}`;
  const key = await crypto.subtle.importKey(
    "pkcs8",
    privateKeyDer(env.GITHUB_APP_PRIVATE_KEY),
    { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const sig = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", key, new TextEncoder().encode(unsigned));
  return `${unsigned}.${b64url(new Uint8Array(sig))}`;
}

/** The App's private key as PKCS#8 DER. GitHub downloads PKCS#1 ("BEGIN RSA
 *  PRIVATE KEY"), which WebCrypto can't import: it's wrapped here, so the
 *  .pem can be stored as it is. */
function privateKeyDer(pem) {
  if (!pem) throw new Error("GITHUB_APP_PRIVATE_KEY is not set");
  const pkcs1 = pem.includes("BEGIN RSA PRIVATE KEY");
  const der = Uint8Array.from(atob(pem.replace(/-----[^-]+-----/g, "").replace(/\s+/g, "")), (c) => c.charCodeAt(0));
  if (!pkcs1) return der;
  const len = (n) => {
    if (n < 128) return [n];
    const b = [];
    while (n > 0) { b.unshift(n & 0xff); n >>= 8; }
    return [0x80 | b.length, ...b];
  };
  const version = [0x02, 0x01, 0x00];
  // AlgorithmIdentifier: rsaEncryption OID + NULL
  const alg = [0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00];
  const octet = [0x04, ...len(der.length)];
  const innerLen = version.length + alg.length + octet.length + der.length;
  const head = [0x30, ...len(innerLen), ...version, ...alg, ...octet];
  const out = new Uint8Array(head.length + der.length);
  out.set(head, 0);
  out.set(der, head.length);
  return out;
}

// ---------------------------------------------------------------- helpers

function ghHeaders(auth) {
  return {
    Authorization: auth,
    Accept: "application/vnd.github+json",
    "X-GitHub-Api-Version": "2022-11-28",
    "User-Agent": "agora-report-relay",
    "Content-Type": "application/json",
  };
}

function b64url(bytes) {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

async function sha256Hex(s) {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s));
  return [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, "0")).join("").slice(0, 32);
}

function json(obj, status = 200) {
  return new Response(JSON.stringify(obj), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8" },
  });
}

// For tests (node --test): the pure parts
export const __test = { validate, buildIssue, clean, privateKeyDer };
