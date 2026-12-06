// Agora project page: the download button and the screenshot gallery.
// No trackers; the only request is GitHub's public API for the latest release.
(function () {
  "use strict";

  // ---- Download: the latest release's installer, straight from GitHub ----
  // The button already points at the releases page, so it works without this.
  var button = document.getElementById("download");
  var meta = document.getElementById("download-meta");
  if (button && window.fetch) {
    fetch("https://api.github.com/repos/Sweigh/Agora/releases/latest", { headers: { Accept: "application/vnd.github+json" } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (release) {
        if (!release || !release.assets) return;
        var setup = release.assets.filter(function (a) { return /_x64-setup\.exe$/.test(a.name); })[0];
        if (!setup) return;
        button.href = setup.browser_download_url;
        var mb = (setup.size / 1048576).toFixed(1);
        var version = String(release.tag_name || "").replace(/^v/, "");
        if (meta) meta.textContent = "Version " + version + " · " + mb + " MB · Windows 10 & 11 · updates itself";
      })
      .catch(function () { /* keep the releases page link */ });
  }

  // ---- Screenshots: shown only for images that exist in screenshots/ ----
  // Add a file with one of these names and it appears; the section stays
  // hidden while none exists.
  var shots = [
    { file: "price-check.png", caption: "A quick price check over the game" },
    { file: "results.png", caption: "Listings with the stats you searched, side by side" },
    { file: "compare.png", caption: "Compare the listings you starred" },
    { file: "currency.png", caption: "Currency prices and history from poe.ninja" },
    { file: "map-check.png", caption: "A waystone's mods at the cursor, coloured by your marks" },
    { file: "themes.png", caption: "Four themes, from dark to daylight" }
  ];
  var section = document.getElementById("screenshots");
  var grid = document.getElementById("shots-grid");
  if (!section || !grid) return;
  var figures = shots.map(function (s) {
    var fig = document.createElement("figure");
    fig.className = "shot";
    fig.hidden = true;
    var img = new Image();
    img.alt = s.caption;
    img.decoding = "async";
    img.onload = function () { fig.hidden = false; section.hidden = false; };
    img.onerror = function () { fig.remove(); };
    img.src = "screenshots/" + s.file;
    var cap = document.createElement("figcaption");
    cap.textContent = s.caption;
    fig.appendChild(img);
    fig.appendChild(cap);
    return fig;
  });
  figures.forEach(function (f) { grid.appendChild(f); });
})();
