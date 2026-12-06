# Agora report relay

Agora's **Help → Send report** posts a short report here. This Cloudflare Worker checks it, limits how often one connection can report (5 an hour, 100 a day in total), and creates an issue on [Sweigh/Agora](https://github.com/Sweigh/Agora/issues) through a GitHub App that can only touch that repo's issues. (Until Dec 2026 it was Sweigh/Agora-releases; for an App installed then, add Sweigh/Agora under Settings → Applications → Agora Reports → Configure → Repository access, then `npx wrangler deploy`.) Users need no GitHub account.

The App's private key lives **only here, as a Worker secret**. It must never be put in Agora: anything shipped in the app can be extracted.

- Code: `src/index.js`. Tests: `npm test` (Node 20+; no install needed).
- Agora side: `src-tauri/src/services/support_service.rs` (`REPORT_ENDPOINT`, `send_report`) and `src/components/views/HelpView.tsx`.
- Issues get the labels `bug` or `enhancement`, plus `from-app`.

## One-time setup (about 30 minutes)

### 1. Create the GitHub App

1. github.com → your avatar → **Settings → Developer settings → GitHub Apps → New GitHub App**.
2. **GitHub App name:** `Agora Reports` (names are unique on GitHub: add a word if it's taken). This is the name issues are created under ("Agora Reports [bot]").
3. **Homepage URL:** `https://github.com/Sweigh/Agora`.
4. **Webhook:** untick **Active**.
5. **Permissions → Repository permissions → Issues: Read and write.** Leave everything else at No access (Metadata becomes read-only by itself).
6. **Where can this GitHub App be installed?** Only on this account. → **Create GitHub App**.
7. On the App's page, note the **App ID**.
8. Scroll to **Private keys → Generate a private key**. A `.pem` file downloads. Keep it out of any repo (this folder's `.gitignore` ignores `*.pem`).
9. Left menu **Install App** → **Install** next to Sweigh → **Only select repositories** → `Agora` → **Install**. The address bar now ends in `/installations/<number>`: that number is the **installation id**.
10. In Sweigh/Agora, **Issues → Labels → New label**: `from-app` (any colour). If GitHub ever refuses a label, the Worker creates the issue without labels rather than losing it.

### 2. Deploy the Worker on Cloudflare (free plan)

**Run every command in this folder** (`cd tools\report-worker` from the repo's root): Wrangler reads `wrangler.toml` from the current folder. Elsewhere it fails with "Required Worker name missing". Type the commands without the surrounding backticks (in PowerShell a backtick is an escape character).

1. Create a free account at https://dash.cloudflare.com/sign-up, then `npx wrangler login` (opens your browser).
2. `npx wrangler kv namespace create REPORTS_KV` and copy the printed `id` into `wrangler.toml` (`[[kv_namespaces]]`).
3. In `wrangler.toml`, fill in `GITHUB_APP_ID` and `GITHUB_INSTALLATION_ID` (step 1.7 and 1.9). These two aren't secrets.
4. `npx wrangler deploy`. It prints the address, e.g. `https://agora-reports.<your-subdomain>.workers.dev`. **Deploy before adding secrets:** on a Worker that doesn't exist yet, Wrangler first asks whether to create it, and with the key piped in that question can't be answered.
5. The private key, as a secret (the `.pem` as downloaded; the Worker converts its format itself):
   - PowerShell: `Get-Content -Raw C:\path\to\agora-reports.pem | npx wrangler secret put GITHUB_APP_PRIVATE_KEY`
   - Git Bash: `npx wrangler secret put GITHUB_APP_PRIVATE_KEY < /c/path/to/agora-reports.pem`
6. `npx wrangler secret put RATE_SALT` and type any random text (it hashes IP addresses for the rate limit, so none are stored).
7. Store the `.pem` somewhere safe (a password manager or encrypted backup) or delete it: a new key can be generated on the App's page any time.

### 3. Test it

```bash
curl -X POST https://agora-reports.<your-subdomain>.workers.dev/report \
  -H "Content-Type: application/json" \
  -d '{"kind":"bug","what":"Test report from setup, please ignore"}'
```

The answer is `{"number":…,"url":"…"}` and the issue appears in Sweigh/Agora, created by "Agora Reports [bot]". Close it afterwards.

### 4. Point Agora at it

Put `https://agora-reports.<your-subdomain>.workers.dev/report` in `REPORT_ENDPOINT` (`src-tauri/src/services/support_service.rs`) and release. Until then the Help page shows only "Report on GitHub…".

## Running it

- **Logs:** `npx wrangler tail` shows requests and errors live.
- **Free plan limits:** 100,000 requests a day; KV 1,000 writes a day (2 per report, far above the 100-a-day cap).
- **Change the limits:** `PER_HOUR` / `PER_DAY_TOTAL` in `src/index.js`, then `npx wrangler deploy`.
- **Stop reports at once:** Cloudflare dashboard → Workers → agora-reports → disable, or uninstall the GitHub App. Agora then says the report couldn't be sent and offers GitHub instead.
- **New key** (if the old one may have leaked): generate a new private key on the App, repeat step 2.5, then delete the old key on the App's page.
