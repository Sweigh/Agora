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
        var mb = (setup.size / 1048576).toFixed(1);
        for (var i = 0; i < buttons.length; i++) { buttons[i].href = setup.browser_download_url; buttons[i].title = mb + " MB installer · updates itself"; }
        var version = String(release.tag_name || "").replace(/^v/, "");
        if (meta) meta.textContent = "Version " + version;
        // The portable .zip, offered only when this release has one
        var zip = release.assets.filter(function (a) { return /_portable\.zip$/.test(a.name); })[0];
        var portable = document.querySelector(".portable-link");
        if (zip && portable) {
          portable.href = zip.browser_download_url;
          portable.setAttribute("data-size", (zip.size / 1048576).toFixed(1) + " MB");
          portable.title = (zip.size / 1048576).toFixed(1) + " MB · unzip anywhere and run Agora.exe";
          portable.hidden = false;
        }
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

// ---- The hero's constellation: drifting stars that link when near ----
// Lines form and fade as stars pass; a few ember stars; now and then a small
// cluster lights up in ember; stars near the pointer reach for it. One still
// frame under reduced motion; paused while the hero is off screen.
(function () {
  "use strict";
  var canvas = document.querySelector(".sky");
  var hero = document.querySelector(".hero");
  if (!canvas || !canvas.getContext || !hero) return;
  var ctx = canvas.getContext("2d");
  var still = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var INK = "23, 20, 15", EMBER = "176, 64, 15";
  var LINK = 128, REACH = 170;
  var w = 0, h = 0, dpr = 1, stars = [], flare = null, nextFlare = 0;
  var pointer = { x: -9999, y: -9999, on: false };
  var running = false, visible = true, raf = 0, last = 0;

  // A small seeded random, so the still frame is the same every visit
  var seed = 20261206;
  function rnd() { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; }

  function build() {
    var rect = canvas.getBoundingClientRect();
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    w = Math.max(1, rect.width); h = Math.max(1, rect.height);
    canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    var n = Math.min(120, Math.max(36, Math.round((w * h) / 9000)));
    stars = [];
    for (var i = 0; i < n; i++) {
      var bright = rnd() < 0.09;
      var a = rnd() * Math.PI * 2, speed = 0.05 + rnd() * 0.16;
      stars.push({
        x: rnd() * w, y: rnd() * h,
        vx: Math.cos(a) * speed, vy: Math.sin(a) * speed,
        r: bright ? 2 + rnd() * 1.4 : 0.9 + rnd() * 1.3,
        bright: bright, phase: rnd() * Math.PI * 2, tw: 0.6 + rnd() * 1.2,
      });
    }
  }

  // A cluster: a star and its nearest neighbours, lit in ember for a moment
  function startFlare(t) {
    var s = stars[Math.floor(rnd() * stars.length)];
    var near = stars.map(function (o, i) { return { i: i, d: (o.x - s.x) * (o.x - s.x) + (o.y - s.y) * (o.y - s.y) }; })
      .sort(function (p, q) { return p.d - q.d; }).slice(0, 5).map(function (p) { return p.i; });
    flare = { members: near, start: t, life: 2800 };
  }

  function draw(t, dt) {
    ctx.clearRect(0, 0, w, h);
    var k = dt / 16.7;
    for (var i = 0; i < stars.length; i++) {
      var s = stars[i];
      if (!still) {
        // lean towards the pointer when it's near
        if (pointer.on) {
          var px = pointer.x - s.x, py = pointer.y - s.y, pd = Math.sqrt(px * px + py * py);
          if (pd < REACH && pd > 1) { s.vx += (px / pd) * 0.004 * k; s.vy += (py / pd) * 0.004 * k; }
        }
        var sp = Math.sqrt(s.vx * s.vx + s.vy * s.vy);
        if (sp > 0.32) { s.vx *= 0.32 / sp; s.vy *= 0.32 / sp; }
        s.x += s.vx * k; s.y += s.vy * k;
        if (s.x < -20) s.x = w + 20; else if (s.x > w + 20) s.x = -20;
        if (s.y < -20) s.y = h + 20; else if (s.y > h + 20) s.y = -20;
      }
    }
    var lit = {}, glow = 0;
    if (flare) {
      var age = (t - flare.start) / flare.life;
      if (age >= 1) flare = null;
      else { glow = Math.sin(Math.PI * age); flare.members.forEach(function (m) { lit[m] = true; }); }
    }
    // links between near stars
    for (var a = 0; a < stars.length; a++) {
      for (var b = a + 1; b < stars.length; b++) {
        var p = stars[a], q = stars[b];
        var dx = p.x - q.x, dy = p.y - q.y;
        if (Math.abs(dx) > LINK || Math.abs(dy) > LINK) continue;
        var d = Math.sqrt(dx * dx + dy * dy);
        if (d > LINK) continue;
        var f = 1 - d / LINK;
        var ember = (lit[a] && lit[b]) ? glow : 0;
        ctx.strokeStyle = ember > 0.05 ? "rgba(" + EMBER + "," + (0.25 + 0.6 * ember) * f + ")" : "rgba(" + INK + "," + 0.2 * f + ")";
        ctx.lineWidth = ember > 0.05 ? 1.3 : 0.8;
        ctx.beginPath(); ctx.moveTo(p.x, p.y); ctx.lineTo(q.x, q.y); ctx.stroke();
      }
    }
    // the pointer reaches the stars around it
    if (pointer.on && !still) {
      for (var j = 0; j < stars.length; j++) {
        var o = stars[j], ex = o.x - pointer.x, ey = o.y - pointer.y, ed = Math.sqrt(ex * ex + ey * ey);
        if (ed < REACH) {
          ctx.strokeStyle = "rgba(" + EMBER + "," + 0.35 * (1 - ed / REACH) + ")";
          ctx.lineWidth = 0.9;
          ctx.beginPath(); ctx.moveTo(o.x, o.y); ctx.lineTo(pointer.x, pointer.y); ctx.stroke();
        }
      }
    }
    // the stars
    for (var m = 0; m < stars.length; m++) {
      var st = stars[m];
      var twinkle = still ? 0.85 : 0.65 + 0.35 * Math.sin(st.phase + t / 1000 * st.tw);
      var hot = st.bright || lit[m];
      if (hot) {
        var g = ctx.createRadialGradient(st.x, st.y, 0, st.x, st.y, st.r * 5);
        g.addColorStop(0, "rgba(" + EMBER + "," + 0.28 * twinkle * (lit[m] ? 0.6 + glow : 1) + ")");
        g.addColorStop(1, "rgba(" + EMBER + ",0)");
        ctx.fillStyle = g;
        ctx.beginPath(); ctx.arc(st.x, st.y, st.r * 5, 0, Math.PI * 2); ctx.fill();
      }
      ctx.fillStyle = hot ? "rgba(" + EMBER + "," + 0.9 * twinkle + ")" : "rgba(" + INK + "," + 0.55 * twinkle + ")";
      ctx.beginPath(); ctx.arc(st.x, st.y, st.r, 0, Math.PI * 2); ctx.fill();
    }
  }

  function frame(t) {
    if (!running) return;
    var dt = last ? Math.min(t - last, 50) : 16.7;
    last = t;
    if (t > nextFlare && !flare) { startFlare(t); nextFlare = t + 3500 + rnd() * 3000; }
    draw(t, dt);
    raf = requestAnimationFrame(frame);
  }
  function play() {
    if (running || still || !visible || document.hidden) return;
    running = true; last = 0; raf = requestAnimationFrame(frame);
  }
  function pause() { running = false; cancelAnimationFrame(raf); }

  build();
  if (still) { draw(0, 16.7); }
  else {
    nextFlare = 1600;
    play();
    hero.addEventListener("pointermove", function (e) {
      var r = canvas.getBoundingClientRect();
      pointer.x = e.clientX - r.left; pointer.y = e.clientY - r.top; pointer.on = true;
    });
    hero.addEventListener("pointerleave", function () { pointer.on = false; });
    document.addEventListener("visibilitychange", function () { if (document.hidden) pause(); else play(); });
    if ("IntersectionObserver" in window) {
      new IntersectionObserver(function (es) { visible = es[0].isIntersecting; if (visible) play(); else pause(); }).observe(hero);
    }
  }
  var resizeTimer = 0;
  window.addEventListener("resize", function () {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(function () { seed = 20261206; build(); if (still) draw(0, 16.7); }, 150);
  });
})();

// ---- The hero's peek: three Agora scenes (price check, saved, live) ----
// Always turning, one scene after the other, hovered or focused; holds only
// while the hero is off screen. Choosing a tab plays that
// scene from its start, and the turning carries on from there.
(function () {
  "use strict";
  var peek = document.querySelector(".peek");
  if (!peek) return;
  var tabs = Array.prototype.slice.call(peek.querySelectorAll(".peek__tab"));
  var panels = tabs.map(function (t) { return document.getElementById(t.getAttribute("aria-controls")); });
  var caps = Array.prototype.slice.call(peek.querySelectorAll(".peek__caps [data-for]"));
  var DWELL = 4800;
  var current = 0, timer = 0, startedAt = 0, left = DWELL;
  var offscreen = false;
  peek.style.setProperty("--peek-dwell", DWELL + "ms");

  function show(i, focus) {
    current = (i + tabs.length) % tabs.length;
    tabs.forEach(function (t, k) {
      var on = k === current;
      t.setAttribute("aria-selected", on ? "true" : "false");
      t.tabIndex = on ? 0 : -1;
      panels[k].hidden = !on;
      panels[k].classList.remove("is-on");
    });
    var id = panels[current].id;
    caps.forEach(function (c) { c.hidden = c.getAttribute("data-for") !== id; });
    // restart the scene's animation and the timer line, even on the same tab
    peek.classList.remove("is-turning");
    void peek.offsetWidth;
    peek.classList.add("is-turning");
    panels[current].classList.add("is-on");
    if (focus) tabs[current].focus();
    left = DWELL;
    schedule();
  }

  function held() { return offscreen; }
  function schedule() {
    clearTimeout(timer); timer = 0;
    peek.classList.toggle("is-held", held());
    if (held()) return;
    startedAt = Date.now();
    timer = setTimeout(function () { show(current + 1); }, left);
  }
  function hold(change) {
    if (timer && !held()) left = Math.max(0, left - (Date.now() - startedAt));
    change();
    schedule();
  }

  tabs.forEach(function (t, k) {
    t.addEventListener("click", function () { show(k); });
  });
  peek.querySelector(".peek__tabs").addEventListener("keydown", function (e) {
    var to = { ArrowRight: current + 1, ArrowLeft: current - 1, Home: 0, End: tabs.length - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    show(to, true);
  });
  if ("IntersectionObserver" in window) {
    new IntersectionObserver(function (es) {
      hold(function () { offscreen = !es[0].isIntersecting; });
    }).observe(peek);
  }
  show(0);
})();

// ---- The demo: Agora's own frontend on sample data, in an iframe ----
// The game switch asks the demo for that game's example item; the demo says
// which game it shows (it switches itself when a PoE1 item is looked up).
(function () {
  "use strict";
  var frame = document.querySelector(".demo__frame");
  var btns = Array.prototype.slice.call(document.querySelectorAll(".demo__game-btn"));
  if (!frame || !btns.length) return;
  var ready = false; // the demo has said which game it shows
  var sound = false;  // live-search chimes: off until the visitor turns them on
  var soundBtn = document.querySelector(".demo__sound-btn");
  var full = document.querySelector(".demo__full");
  function query(game) { return "?game=" + game + (sound ? "&sound=on" : ""); }
  function current() { var b = document.querySelector('.demo__game-btn[aria-pressed="true"]'); return b ? b.getAttribute("data-game") : "poe2"; }
  function tellSound() {
    if (ready && frame.contentWindow) frame.contentWindow.postMessage({ type: "agora-demo-sound", on: sound }, "*");
  }
  if (soundBtn) {
    soundBtn.addEventListener("click", function () {
      sound = !sound;
      soundBtn.setAttribute("aria-pressed", sound ? "true" : "false");
      soundBtn.title = sound ? "Sound is on. Click to turn it off." : "Sound is off. Click to turn it on.";
      if (full) full.href = "demo/" + query(current());
      tellSound();
    });
  }
  function mark(game) {
    btns.forEach(function (b) { b.setAttribute("aria-pressed", b.getAttribute("data-game") === game ? "true" : "false"); });
  }
  btns.forEach(function (b) {
    b.addEventListener("click", function () {
      var game = b.getAttribute("data-game");
      mark(game);
      // Before the demo has started, load it on that game instead
      if (ready && frame.contentWindow) frame.contentWindow.postMessage({ type: "agora-demo-set-game", game: game }, "*");
      else frame.src = "demo/" + query(game);
      if (full) full.href = "demo/" + query(game);
    });
  });
  window.addEventListener("message", function (e) {
    if (e.source !== frame.contentWindow || !e.data || e.data.type !== "agora-demo-game") return;
    var first = !ready;
    ready = true;
    mark(e.data.game === "poe1" ? "poe1" : "poe2");
    if (full) full.href = "demo/" + query(current());
    if (first) tellSound(); // the demo starts muted; say if the visitor already turned sound on
  });
})();
