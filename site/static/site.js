// St. Olaf website: theme switching, zoom, and the hover animations.
// THEMES comes from site.toml (written into the page by templates/base.html).
// Screenshots: shots/<theme>/<scene>.jpg. Videos: videos/fib-<theme>.mp4.

let currentTheme = localStorage.getItem("olafTheme") || DEFAULT_THEME;
if (!THEMES.some((t) => t.id === currentTheme)) currentTheme = DEFAULT_THEME;

const shot = (scene, theme = currentTheme) => `shots/${theme}/${scene}.jpg`;
const video = (theme = currentTheme) => `videos/fib-${theme}.mp4`;

// Swap every <img data-scene> / <video data-fib> on the page to a theme.
function setTheme(id) {
  currentTheme = id;
  localStorage.setItem("olafTheme", id);
  document.documentElement.dataset.theme = id;
  document.querySelectorAll("img[data-scene]").forEach((im) => {
    im.src = shot(im.dataset.scene, im.dataset.theme || id);
  });
  document.querySelectorAll("video[data-fib]").forEach((v) => {
    if (v.dataset.theme) return;
    v.src = video(id);
    v.play().catch(() => {});
  });
  document.querySelectorAll("[data-pick]").forEach((b) => {
    b.classList.toggle("on", b.dataset.pick === id);
  });
  document.querySelectorAll("[data-theme-name]").forEach((el) => {
    el.textContent = THEMES.find((t) => t.id === id).name;
  });
}

// Theme buttons and thumbnails: anything with data-pick switches the theme.
document.addEventListener("click", (e) => {
  const b = e.target.closest("[data-pick]");
  if (b) setTheme(b.dataset.pick);
});

// Click any screenshot, video or animation to see it big; arrows (or ← →) step through them.
// Screenshots: img[data-scene]. Others: [data-zoom] = video | throne | cutout | battle | vine;
// each animation starts again from the beginning when it is zoomed.
(() => {
  const box = document.createElement("div");
  box.className = "lightbox";
  box.innerHTML = `<figure><div class="lb-stage"></div><figcaption>
    <button class="lb-prev" aria-label="Previous">&larr;</button>
    <span class="lb-count"></span>
    <button class="lb-next" aria-label="Next">&rarr;</button></figcaption></figure>`;
  document.body.append(box);
  const stage = box.querySelector(".lb-stage"), count = box.querySelector(".lb-count");
  const SEL = "img[data-scene], [data-zoom]";
  let list = [], at = 0;
  // everything you can click to zoom, in page order
  const zoomable = () => [...document.querySelectorAll(SEL)]
    .filter((el) => !box.contains(el) && getComputedStyle(el).pointerEvents !== "none");
  const frame = (src, ratio) => {
    const f = document.createElement("iframe");
    f.src = src;
    f.className = "lb-anim";
    f.style.aspectRatio = ratio;
    return f;
  };
  // a fresh copy of a page element, with ids dropped so nothing on the page is confused
  const copy = (el, cls) => {
    const c = el.cloneNode(true);
    c.removeAttribute("id");
    c.querySelectorAll("[id]").forEach((n) => n.removeAttribute("id"));
    c.classList.add(cls);
    return c;
  };
  const content = (el) => {
    const kind = el.dataset.zoom;
    if (!kind) {
      const im = document.createElement("img");
      im.src = shot(el.dataset.scene, el.dataset.theme || currentTheme);
      im.alt = el.alt;
      return im;
    }
    if (kind === "video") {
      const v = document.createElement("video");
      Object.assign(v, { src: el.currentSrc || el.src, muted: true, loop: true, autoplay: true, playsInline: true, controls: true });
      return v;
    }
    if (kind === "throne") return frame("throne-olaf.html?bare", "962 / 838");
    if (kind === "cutout") return frame("intermission-olaf.html?bare", "346 / 454");
    if (kind === "battle") {
      const c = copy(el, "lb-battle");
      requestAnimationFrame(() => requestAnimationFrame(() => c.classList.add("show")));
      return c;
    }
    if (kind === "vine") {
      const c = copy(el, "lb-vine");
      c.classList.remove("grown");
      c.style.zoom = Math.min(1.5, innerWidth * .94 / 980);         // as big as fits, up to 1.5x
      requestAnimationFrame(() => requestAnimationFrame(() => c.classList.add("grown")));
      return c;
    }
  };
  const show = (n) => {
    at = (n + list.length) % list.length;
    stage.replaceChildren(content(list[at]));
    count.textContent = `${at + 1} / ${list.length}`;
  };
  const close = () => { box.classList.remove("open"); stage.replaceChildren(); };
  document.addEventListener("click", (e) => {
    if (box.contains(e.target)) {
      if (e.target.closest(".lb-prev")) show(at - 1);
      else if (e.target.closest(".lb-next")) show(at + 1);
      else if (!e.target.closest(".lb-stage > *") && !e.target.closest("figcaption")) close();
      return;
    }
    const el = e.target.closest(SEL);
    if (!el || e.target.closest("[data-pick]")) return;
    list = zoomable();
    show(Math.max(0, list.indexOf(el)));
    box.classList.add("open");
  });
  document.addEventListener("keydown", (e) => {
    if (!box.classList.contains("open")) return;
    if (e.key === "Escape") close();
    else if (e.key === "ArrowRight") show(at + 1);
    else if (e.key === "ArrowLeft") show(at - 1);
  });
})();

// Welonsky cut-out: play intermission-olaf.html while hovered. On leave, let the
// current 8 s loop finish (it ends in the start pose), then show the picture again.
(() => {
  const box = document.getElementById("cutout"), LOOP = 8000;
  if (!box) return;
  let fr = null, start = 0, stop = null;
  box.addEventListener("mouseenter", () => {
    clearTimeout(stop);
    if (fr) return;                       // still finishing a loop: keep playing
    fr = document.createElement("iframe");
    fr.src = "intermission-olaf.html?bare";
    fr.onload = () => { start = performance.now(); box.classList.add("play"); };
    box.append(fr);
  });
  box.addEventListener("mouseleave", () => {
    if (!fr) return;
    const left = start ? LOOP - ((performance.now() - start) % LOOP) : 0;
    stop = setTimeout(() => { box.classList.remove("play"); fr.remove(); fr = null; start = 0; }, left);
  });
})();

// Scrollbar: show it while the page scrolls and for 0.5 s after, while the mouse is within
// 48 px of the right edge, and while its thumb is being dragged; hide it otherwise.
(() => {
  const root = document.documentElement, EDGE = 48, IDLE = 500;
  let near = false, drag = false, recent = false, timer = 0;
  const update = () => root.classList.toggle("sb-hide", !(near || drag || recent));
  addEventListener("scroll", () => {
    recent = true; update();
    clearTimeout(timer);
    timer = setTimeout(() => { recent = false; update(); }, IDLE);
  }, { passive: true });
  addEventListener("mousemove", e => { near = e.clientX >= innerWidth - EDGE; update(); }, { passive: true });
  addEventListener("mousedown", e => { if (e.clientX >= root.clientWidth) { drag = true; update(); } });
  addEventListener("mouseup", () => { drag = false; update(); });
  document.addEventListener("mouseleave", () => { near = false; update(); });
  update();
})();

// Hero: hovering the Nidaros painting plays throne-olaf.html over it. While the mouse stays,
// the animation holds on the Fibonacci layout; leaving lets it finish (layout out, Olaf back
// to his seat, ending on the same picture). Left before the chop, it simply plays through.
// Once it is back on the picture, the next hover plays it again; hovering mid-run does not restart it.
(() => {
  const fig = document.getElementById("throne");
  if (!fig) return;
  const img = fig.querySelector("img");
  let fr = null, over = false;
  const tell = () => fr && fr.contentWindow && fr.contentWindow.postMessage(over ? "throne-hold" : "throne-release", "*");
  addEventListener("message", e => {
    if (!fr || e.source !== fr.contentWindow || e.data !== "throne-done") return;
    fig.classList.remove("play");
    fr.remove();
    fr = null;
  });
  img.addEventListener("mouseenter", () => {
    over = true;
    if (fr) return tell();                       // still running: keep going, hold again if not past the chop
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    fr = document.createElement("iframe");
    fr.src = "throne-olaf.html?bare";
    fr.setAttribute("aria-hidden", "true");
    fr.tabIndex = -1;
    fr.onload = () => { fig.classList.add("play"); tell(); };
    fig.append(fr);
  });
  img.addEventListener("mouseleave", () => { over = false; tell(); });
})();

// The vine behind the verse: a cut-out grapevine from real photos (art/vine/*.webp).
// Stem pieces along a gentle wave, then leaves etc. at points on it. Grows on the first
// hover and stays until the page reloads.
(() => {
  const layer = document.getElementById("vine");
  if (!layer) return;
  const GROW = 5.0;                                                   // seconds for the stem to cross
  const ANG = [-6, 5, -4, 7, -6, 4, -3], LEN = 132, X0 = 30;
  // piece: [file w h, attach point (fraction of the piece), display height]
  const P = {
    leafup: [124, 180, .08, .97, 40], leaftiny: [108, 138, .45, .98, 30], leafbig: [372, 570, .1, .74, 74],
    leafdown: [220, 255, .04, .03, 52], leafdown2: [265, 362, .42, .01, 62], flowers: [114, 128, .25, .02, 30],
    tendril: [502, 38, .0, .45, 13], tendrilup: [252, 285, .02, .95, 64], tendrildown: [238, 420, .08, .02, 78],
  };
  // [segment, position along it 0-1, piece, extra rotation]
  const AT = [[0, .3, "leafup", -12], [0, .78, "flowers", 0], [1, .28, "leafdown", 0], [1, .72, "tendrilup", 0],
    [2, .3, "leafbig", -4], [2, .72, "leafdown2", 8], [3, .25, "tendril", -18], [3, .62, "leafup", 14],
    [4, .22, "leafdown", -12], [4, .6, "leaftiny", 4], [5, .35, "tendrildown", 0], [5, .75, "leafbig", 6],
    [6, .45, "flowers", 0], [6, .96, "leaftiny", 10]];
  const total = ANG.length * LEN, pts = [];
  let x = X0, y = 0;
  ANG.forEach((a, i) => {
    const r = a * Math.PI / 180, seg = document.createElement("div");
    seg.className = "seg";
    seg.style.cssText = `left:${x}px;top:${y}px;width:${LEN + 3}px;transform:rotate(${a}deg);--t:${GROW * LEN / total}s;--d:${GROW * i * LEN / total}s`;
    layer.append(seg);
    pts.push([x, y, r]);
    x += LEN * Math.cos(r); y += LEN * Math.sin(r);
  });
  AT.forEach(([i, t, name, extra]) => {
    const [x0, y0, r] = pts[i], [w, h, fx, fy, dh] = P[name], dw = dh * w / h;
    const px = x0 + t * LEN * Math.cos(r), py = y0 + t * LEN * Math.sin(r);
    const el = document.createElement("div");
    el.className = "pc";
    el.style.cssText = `width:${dw}px;height:${dh}px;left:${px - fx * dw}px;top:${py - fy * dh}px;` +
      `transform-origin:${fx * 100}% ${fy * 100}%;background-image:url(art/vine/${name}.webp);` +
      `--r:${(r * 180 / Math.PI + extra).toFixed(1)}deg;--d:${(GROW * (i + t) * LEN / total).toFixed(2)}s`;
    layer.append(el);
  });
  document.getElementById("vinebox").addEventListener("mouseenter", e => e.currentTarget.classList.add("grown"), { once: true });
})();

setTheme(currentTheme);
