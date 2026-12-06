// Agora project page: the download button.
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
})();
