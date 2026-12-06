// Agora project page: the download buttons and the picture viewer.
// No trackers; the only request is GitHub's public API for the latest release.
(function () {
  "use strict";

  // ---- Download: every "Download for Windows" button gets the latest installer ----
  // The buttons already point at the releases page, so they work without this.
  var buttons = document.querySelectorAll(".js-download");
  var meta = document.getElementById("download-meta");
  if (buttons.length && window.fetch) {
    fetch("https://api.github.com/repos/Sweigh/Agora/releases/latest", { headers: { Accept: "application/vnd.github+json" } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (release) {
        if (!release || !release.assets) return;
        var setup = release.assets.filter(function (a) { return /_x64-setup\.exe$/.test(a.name); })[0];
        if (!setup) return;
        for (var i = 0; i < buttons.length; i++) buttons[i].href = setup.browser_download_url;
        var mb = (setup.size / 1048576).toFixed(1);
        var version = String(release.tag_name || "").replace(/^v/, "");
        if (meta) meta.textContent = "Version " + version + " · " + mb + " MB · Windows 10 & 11 · updates itself";
      })
      .catch(function () { /* keep the releases page link */ });
  }

  // ---- Picture viewer: screenshots open over the page, not on a new one ----
  var box = document.querySelector(".lightbox");
  if (!box || typeof box.showModal !== "function") return; // links keep opening the picture
  var links = Array.prototype.slice.call(document.querySelectorAll("a.zoom"));
  var img = box.querySelector(".lightbox__img");
  var cap = box.querySelector(".lightbox__cap");
  var prev = box.querySelector(".lightbox__prev");
  var next = box.querySelector(".lightbox__next");
  var current = 0;
  var opener = null;

  function show(i) {
    current = (i + links.length) % links.length;
    var a = links[current];
    var thumb = a.querySelector("img");
    var text = thumb ? thumb.getAttribute("alt") || "" : "";
    var label = a.querySelector("span");
    img.src = a.getAttribute("href");
    img.alt = text;
    cap.textContent = label ? label.textContent + " · " + text : text;
  }
  function open(i, from) {
    opener = from || null;
    show(i);
    document.documentElement.classList.add("lightbox-open");
    box.showModal();
  }
  function close() { box.close(); }

  links.forEach(function (a, i) {
    a.addEventListener("click", function (e) {
      if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return; // new tab etc.
      e.preventDefault();
      open(i, a);
    });
  });
  box.querySelector(".lightbox__close").addEventListener("click", close);
  prev.addEventListener("click", function () { show(current - 1); });
  next.addEventListener("click", function () { show(current + 1); });
  box.addEventListener("click", function (e) { if (e.target === box) close(); }); // the dimmed backdrop
  box.addEventListener("keydown", function (e) {
    if (e.key === "ArrowLeft") { e.preventDefault(); show(current - 1); }
    else if (e.key === "ArrowRight") { e.preventDefault(); show(current + 1); }
  });
  box.addEventListener("close", function () {
    document.documentElement.classList.remove("lightbox-open");
    img.removeAttribute("src");
    if (opener) opener.focus();
  });
})();
