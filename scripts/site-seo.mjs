// Project page: the structured data that would go stale if written by hand.
// Run by the Pages workflow on its copy of site/ (never committed):
//   - SoftwareApplication.softwareVersion from package.json (the released version)
//   - an FAQPage built from the page's own FAQ (<details><summary>), so search
//     engines and AI tools read exactly what visitors read
//   - the sitemap's <lastmod>
// Usage: node scripts/site-seo.mjs   (fails if the page's markup isn't as expected)
import { readFileSync, writeFileSync } from "node:fs";

const root = new URL("../", import.meta.url);
const pagePath = new URL("site/index.html", root);
const sitemapPath = new URL("site/sitemap.xml", root);
const version = JSON.parse(readFileSync(new URL("package.json", root), "utf8")).version;
let html = readFileSync(pagePath, "utf8");

const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'", apos: "'", nbsp: " " };
const text = (s) => s
  .replace(/<[^>]+>/g, "")
  .replace(/&(#\d+|#x[\da-f]+|\w+);/gi, (m, e) =>
    e[0] === "#" ? String.fromCodePoint(e[1] === "x" || e[1] === "X" ? parseInt(e.slice(2), 16) : +e.slice(1)) : ENTITIES[e] ?? m)
  .replace(/\s+/g, " ")
  .trim();

// ---- the FAQ, as the page shows it
const list = html.match(/<div class="faq__list">([\s\S]*?)<\/section>/);
if (!list) throw new Error("site-seo: the FAQ list (div.faq__list) wasn't found");
const faq = [...list[1].matchAll(/<details>\s*<summary>([\s\S]*?)<\/summary>([\s\S]*?)<\/details>/g)]
  .map(([, q, a]) => ({ "@type": "Question", name: text(q), acceptedAnswer: { "@type": "Answer", text: text(a) } }));
if (faq.length < 3) throw new Error(`site-seo: only ${faq.length} FAQ entries found`);
const faqJson = { "@context": "https://schema.org", "@type": "FAQPage", mainEntity: faq };

// ---- the version, in the app's structured data
const ld = html.match(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/);
if (!ld) throw new Error("site-seo: the SoftwareApplication structured data wasn't found");
const app = JSON.parse(ld[1]);
if (app["@type"] !== "SoftwareApplication") throw new Error("site-seo: the first structured data isn't the SoftwareApplication");
app.softwareVersion = version;
const indent = (o) => JSON.stringify(o, null, 2).replace(/</g, "\\u003c");
html = html.replace(ld[0], `<script type="application/ld+json">\n${indent(app)}\n</script>\n<script type="application/ld+json">\n${indent(faqJson)}\n</script>`);
writeFileSync(pagePath, html);

// ---- the sitemap's date
const today = new Date().toISOString().slice(0, 10);
const sitemap = readFileSync(sitemapPath, "utf8").replace(/<lastmod>[^<]*<\/lastmod>/g, "")
  .replace(/(<loc>[^<]*<\/loc>)/g, `$1<lastmod>${today}</lastmod>`);
writeFileSync(sitemapPath, sitemap);

console.log(`site-seo: version ${version}, ${faq.length} FAQ entries, sitemap ${today}`);
