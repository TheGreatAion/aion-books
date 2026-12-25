// The book at the top of the site: leaves that peel from a corner and roll over.
//
// It's the app's page curl (src/page-curl.js) with live pages in place of
// pictures. The corner moves along a path, the fold is the line halfway
// between where the corner was and where it is, and the corner is kept within
// reach of the spine so the paper never stretches. The leaf is cut along the
// fold, and the page on its back is turned to lie past it, so it can be read
// as it comes over. Two canvases add the shadows: one under the turning leaf,
// one on it.
//
// On a wide window it's a spread; on a narrow one, a page at a time.
(function () {
  const book = document.getElementById('book');
  if (!book) return;
  const root = document.documentElement;
  const pages = [...book.querySelectorAll('.page:not(.blank)')];
  const blank = book.querySelector('.blank');
  const under = book.querySelector('.under');
  const over = book.querySelector('.over');
  const grabs = { 1: book.querySelector('.grab.next'), '-1': book.querySelector('.grab.prev') };
  const $ = (id) => document.getElementById(id);

  const spread = matchMedia('(min-width: 900px)');
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  const PAD = 70; // how far the shadows may reach past the book
  const TURN = 780; // ms for a page to come over

  let at = 0; // the page on show: the left one of a spread
  let t = null; // the turn under way
  let grab = null; // the pointer holding a page

  const step = () => (spread.matches ? 2 : 1);
  const last = () => pages.length - step();
  const canGo = (dir) => (dir > 0 ? at < last() : at > 0);

  // ---------- geometry ----------
  const sub = (a, b) => ({ x: a.x - b.x, y: a.y - b.y });
  const dot = (a, b) => a.x * b.x + a.y * b.y;
  const mix = (a, b, k) => ({ x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k });

  // The part of a convex polygon on one side of a line (through m, normal n).
  function clip(poly, m, n, sign) {
    const side = (p) => dot(sub(p, m), n) * sign;
    const out = [];
    poly.forEach((a, i) => {
      const b = poly[(i + 1) % poly.length];
      const sa = side(a);
      const sb = side(b);
      if (sa >= 0) out.push(a);
      if (sa >= 0 !== sb >= 0) out.push(mix(a, b, sa / (sa - sb)));
    });
    return out;
  }
  const css = (poly, x0) => (poly.length > 2 ? `polygon(${poly.map((p) => `${(p.x - x0).toFixed(2)}px ${p.y.toFixed(2)}px`).join(',')})` : 'polygon(0 0,0 0,0 0)');
  function trace(ctx, poly) {
    ctx.beginPath();
    poly.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
    ctx.closePath();
  }
  function within(p, center, reach) {
    const v = sub(p, center);
    const l = Math.hypot(v.x, v.y);
    return l > reach ? { x: center.x + (v.x * reach) / l, y: center.y + (v.y * reach) / l } : p;
  }

  // ---------- a turn ----------
  // Lays out the leaf, the page on its back and the page beneath it.
  function begin(dir, target, top) {
    const two = spread.matches;
    const W = pages[0].offsetWidth;
    const H = pages[0].offsetHeight;
    // One page at a time, going back is going forward played in reverse.
    const reverse = !two && dir < 0;
    const way = two ? dir : 1;
    const spine = two ? W : 0;
    const outer = spine + way * W;
    const leafX = Math.min(spine, outer);
    const cy = top ? 0 : H;
    t = {
      dir, target, W, H, spine, outer, leafX, cy, two,
      backX: 2 * spine - leafX - W,
      leaf: two ? pages[dir > 0 ? at + 1 : at] : pages[reverse ? target : at],
      back: two ? pages[dir > 0 ? target : target + 1] : blank,
      beneath: two ? pages[dir > 0 ? target + 1 : target] : pages[reverse ? at : target],
      rect: [{ x: leafX, y: 0 }, { x: leafX + W, y: 0 }, { x: leafX + W, y: H }, { x: leafX, y: H }],
    };
    const flat = { x: outer, y: cy };
    const over180 = { x: 2 * spine - outer, y: cy };
    t.from = reverse ? over180 : flat;
    t.to = reverse ? flat : over180;
    t.d = t.from;
    for (const p of [t.leaf, t.back, t.beneath]) p.classList.add('on');
    t.leaf.style.zIndex = 3;
    t.back.style.zIndex = 5;
    const dpr = Math.min(2, devicePixelRatio || 1);
    const wide = (two ? 2 * W : W) + 2 * PAD;
    for (const [c, k] of [[under, 1], [over, dpr]]) {
      c.width = Math.round(wide * k);
      c.height = Math.round((H + 2 * PAD) * k);
      c.style.width = `${wide}px`;
      c.style.height = `${H + 2 * PAD}px`;
      c.getContext('2d').setTransform(k, 0, 0, k, PAD * k, PAD * k);
    }
    book.classList.add('turning');
    draw(t.d);
  }

  // One frame, with the corner at d.
  function draw(d) {
    const { W, H, spine, outer, cy, rect } = t;
    d = within(d, { x: spine, y: cy }, W);
    d = within(d, { x: spine, y: H - cy }, Math.hypot(W, H));
    t.d = d;
    const c = sub({ x: outer, y: cy }, d);
    const l = Math.hypot(c.x, c.y);
    const u = under.getContext('2d');
    const o = over.getContext('2d');
    for (const ctx of [u, o]) ctx.clearRect(-PAD, -PAD, 2 * W + 2 * PAD, H + 2 * PAD);
    if (l < 0.5) {
      t.leaf.style.clipPath = '';
      t.back.style.clipPath = css([], 0);
      return;
    }
    const n = { x: c.x / l, y: c.y / l }; // points into the part that has turned
    const m = mix({ x: outer, y: cy }, d, 0.5);
    const flat = clip(rect, m, n, -1);
    const lifted = clip(rect, m, n, 1);
    const flap = lifted.map((p) => {
      const k = 2 * dot(sub(p, m), n);
      return { x: p.x - k * n.x, y: p.y - k * n.y };
    });

    // The page on the back: over the spine and back across the fold, which
    // together turn it about a point.
    const a = 2 * n.x * n.x - 1;
    const b = 2 * n.x * n.y;
    const k = 2 * dot(m, n);
    const px = t.backX;
    const e = a * px + 2 * spine * (1 - 2 * n.x * n.x) + k * n.x - px;
    const f = b * px - 2 * spine * b + k * n.y;
    t.leaf.style.clipPath = css(flat, t.leafX);
    t.back.style.clipPath = css(lifted.map((p) => ({ x: 2 * spine - p.x, y: p.y })), px);
    t.back.style.transform = `matrix(${a.toFixed(6)},${b.toFixed(6)},${(-b).toFixed(6)},${a.toFixed(6)},${e.toFixed(3)},${f.toFixed(3)})`;
    if (flap.length < 3) return;

    const dark = getPaper() === 'dusk';
    const swing = Math.sin(Math.PI * Math.min(1, Math.abs(d.x - outer) / (2 * W)));
    // Shade on the page beneath, where the leaf still hangs over it.
    u.save();
    trace(u, lifted);
    u.clip();
    const reach = 30 + 90 * swing;
    const g = u.createLinearGradient(m.x, m.y, m.x + n.x * reach, m.y + n.y * reach);
    g.addColorStop(0, `rgba(20,10,0,${dark ? 0.5 : 0.3})`);
    g.addColorStop(1, 'rgba(20,10,0,0)');
    u.fillStyle = g;
    u.fillRect(-PAD, -PAD, 2 * W + 2 * PAD, H + 2 * PAD);
    u.restore();
    // The shadow the leaf casts.
    u.save();
    u.shadowColor = `rgba(15,8,0,${(dark ? 0.6 : 0.42) * Math.min(1, swing * 3)})`;
    u.shadowBlur = 14 + 34 * swing;
    u.fillStyle = '#888';
    trace(u, flap);
    u.fill();
    u.restore();
    // The roll: a crease, a highlight where the paper turns to the light, and
    // a darkening across the leaf, all fading as it lands.
    const depth = Math.max(1, ...flap.map((p) => -dot(sub(p, m), n)));
    const at = (v) => Math.min(0.95, v / depth);
    const r = o.createLinearGradient(m.x, m.y, m.x - n.x * depth, m.y - n.y * depth);
    r.addColorStop(0, `rgba(30,15,0,${(dark ? 0.42 : 0.26) * swing})`);
    r.addColorStop(at(9), `rgba(255,255,255,${(dark ? 0.09 : 0.34) * swing})`);
    r.addColorStop(at(46), `rgba(255,255,255,${(dark ? 0.02 : 0.06) * swing})`);
    r.addColorStop(Math.max(at(46), 0.6), `rgba(30,15,0,${0.05 * swing})`);
    r.addColorStop(1, `rgba(30,15,0,${(dark ? 0.26 : 0.13) * swing})`);
    o.save();
    trace(o, flap);
    o.clip();
    o.fillStyle = r;
    o.fillRect(-PAD, -PAD, 2 * W + 2 * PAD, H + 2 * PAD);
    o.restore();
  }

  // Ends the turn, on the new page or back on the old one.
  function end(done) {
    if (!t) return;
    cancelAnimationFrame(t.raf);
    for (const p of [t.leaf, t.back, t.beneath]) p.removeAttribute('style');
    if (done) at = t.target;
    t = null;
    book.classList.remove('turning');
    show();
  }

  // Moves the corner to a point, lifting it on the way; `then` runs on arrival.
  function glide(to, ms, lift, ease, then) {
    const turn = t;
    const from = turn.d;
    const start = performance.now();
    cancelAnimationFrame(turn.raf);
    const frame = (now) => {
      if (t !== turn) return;
      const k = Math.min(1, Math.max(0, (now - start) / ms));
      const d = mix(from, to, ease(k));
      d.y += (turn.cy ? -1 : 1) * lift * Math.sin(Math.PI * ease(k));
      draw(d);
      if (k < 1) turn.raf = requestAnimationFrame(frame);
      else then?.();
    };
    turn.raf = requestAnimationFrame(frame);
  }
  const easeOut = (k) => 1 - Math.pow(1 - k, 2.4);
  const easeInOut = (k) => (k < 0.5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2);

  // Lets go of the page: over it goes, or back it falls.
  function release(done) {
    const { to, from, d, W, H } = t;
    t.sure = done;
    t.peek = false;
    const goal = done ? to : from;
    const left = Math.min(1, Math.hypot(goal.x - d.x, goal.y - d.y) / (2 * W));
    glide(goal, 200 + (TURN - 200) * left, done ? Math.min(H * 0.26, W * 0.36) * left : 0, t.held ? easeOut : easeInOut, () => end(done));
  }

  function turnTo(target) {
    target = Math.max(0, Math.min(last(), spread.matches ? target - (target % 2) : target));
    if (t?.peek && Math.sign(target - at) === t.dir && target === t.target) return release(true);
    if (t) end(!!t.sure);
    if (target === at) return;
    if (still.matches) {
      at = target;
      return show();
    }
    begin(target > at ? 1 : -1, target, false);
    release(true);
  }
  const turn = (dir) => turnTo((t?.sure ? t.target : at) + dir * step());

  // ---------- what's on show ----------
  function show() {
    if (spread.matches) at -= at % 2;
    at = Math.min(at, last());
    pages.forEach((p, i) => p.classList.toggle('on', i === at || (spread.matches && i === at + 1)));
    blank.classList.remove('on');
    const done = at / last();
    book.style.setProperty('--read', done);
    $('percent').textContent = `${Math.round(done * 100)}%`;
    $('percent').parentElement.style.setProperty('--read', done);
    $('where').textContent = pages[spread.matches ? at + 1 : at].dataset.name;
    $('prev').disabled = !canGo(-1);
    $('next').disabled = !canGo(1);
    grabs[1].hidden = !canGo(1);
    grabs[-1].hidden = !canGo(-1);
    book.dispatchEvent(new CustomEvent('turned', { detail: { at, shown: step() } }));
  }

  // ---------- dragging ----------
  const place = (e) => {
    const r = book.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  // Pointing at a corner lifts it a little.
  for (const dir of [1, -1]) {
    const lift = (e) => {
      if (e.pointerType !== 'mouse' || grab || t || still.matches || !canGo(dir) || root.classList.contains('opening')) return;
      begin(dir, at + dir * step(), place(e).y < book.offsetHeight / 2);
      peek();
    };
    grabs[dir].addEventListener('pointerenter', lift);
    grabs[dir].addEventListener('pointerleave', () => {
      if (t?.peek && !grab) glide(t.from, 260, 0, easeOut, () => end(false));
    });
  }
  function peek(then) {
    t.peek = true;
    const s = Math.min(70, t.W * 0.15);
    glide({ x: t.from.x + Math.sign(t.to.x - t.from.x) * s, y: t.cy + (t.cy ? -1 : 1) * s * 0.55 }, 320, 0, easeOut, then);
  }

  book.addEventListener('pointerdown', (e) => {
    if (e.button || grab || root.classList.contains('opening')) return;
    const edge = e.target.closest('.grab');
    if (e.pointerType === 'mouse') {
      if (!edge) return;
      e.preventDefault();
    }
    if (t && !t.peek) end(!!t.sure);
    grab = { id: e.pointerId, x: e.clientX, y: e.clientY, dir: edge ? (edge === grabs[1] ? 1 : -1) : 0, top: place(e).y < book.offsetHeight / 2, vx: 0, lx: e.clientX, lt: e.timeStamp };
  });
  addEventListener('pointermove', (e) => {
    if (!grab || e.pointerId !== grab.id) return;
    const dx = e.clientX - grab.x;
    const dy = e.clientY - grab.y;
    if (!grab.d) {
      if (Math.abs(dx) < 6 || (e.pointerType !== 'mouse' && Math.abs(dx) < Math.abs(dy))) return;
      const dir = grab.dir || (dx < 0 ? 1 : -1);
      if (!canGo(dir)) return;
      if (still.matches) return void (grab.dir = dir); // turns when let go, with no page to watch
      if (!t) begin(dir, at + dir * step(), grab.top);
      cancelAnimationFrame(t.raf);
      t.peek = false;
      t.held = true;
      grab.d = t.d;
      book.setPointerCapture?.(e.pointerId);
      book.classList.add('held');
    }
    const span = e.timeStamp - grab.lt;
    if (span > 0) grab.vx = 0.6 * grab.vx + 0.4 * ((e.clientX - grab.lx) / span);
    grab.lx = e.clientX;
    grab.lt = e.timeStamp;
    const gain = t.two ? 1 : 2; // a single page has twice as far to go as the finger
    const lift = Math.min(t.H * 0.14, Math.abs(dx) * 0.22);
    draw({ x: grab.d.x + dx * gain, y: grab.d.y + dy + (t.cy ? -1 : 1) * lift });
  });
  function drop(e, cancelled) {
    if (!grab || e.pointerId !== grab.id) return;
    const g = grab;
    grab = null;
    book.classList.remove('held');
    if (g.d && t) {
      const along = (t.d.x - t.from.x) / (t.to.x - t.from.x);
      // A page held still and then let go isn't a flick.
      const speed = e.timeStamp - g.lt > 80 ? 0 : g.vx * Math.sign(t.to.x - t.from.x);
      swallow = performance.now();
      release(!cancelled && (speed > 0.35 || (along > 0.3 && speed > -0.2)));
    } else if (g.dir && !cancelled) turn(g.dir); // a click on the edge
    else if (t?.peek) end(false);
  }
  addEventListener('pointerup', (e) => drop(e, false));
  addEventListener('pointercancel', (e) => drop(e, true));
  // A swipe that began on a button isn't a press of it.
  let swallow = -1e9;
  book.addEventListener('click', (e) => {
    if (performance.now() - swallow < 80) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);

  // ---------- the other ways to turn ----------
  $('prev').addEventListener('click', () => turn(-1));
  $('next').addEventListener('click', () => turn(1));
  addEventListener('keydown', (e) => {
    if ((e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const r = book.getBoundingClientRect();
    if (Math.min(r.bottom, innerHeight) - Math.max(r.top, 0) < Math.min(r.height, innerHeight) / 2) return;
    turn(e.key === 'ArrowRight' ? 1 : -1);
  });
  document.addEventListener('click', (e) => {
    const link = e.target.closest('[data-turn-to]');
    if (!link) return;
    e.preventDefault();
    const inside = book.contains(link);
    if (!inside) book.parentElement.scrollIntoView({ behavior: still.matches ? 'auto' : 'smooth' });
    setTimeout(() => turnTo(+link.dataset.turnTo), inside ? 0 : 450);
  });
  spread.addEventListener('change', () => (end(false), show()));
  addEventListener('resize', () => t && !grab && end(!!t.sure));

  const getPaper = () => root.dataset.paper || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dusk' : 'linen');
  window.Book = { turnTo, turn, get at() { return at; }, get turning() { return !!t; } };

  // ---------- opening ----------
  const asked = /^#page-(\d)$/.exec(location.hash);
  if (asked) at = +asked[1];
  show();
  const opened = () => {
    if (!root.classList.contains('opening')) return;
    root.classList.remove('opening');
    // The corner lifts once, to show that it does.
    setTimeout(() => {
      if (t || grab || at || still.matches) return;
      begin(1, step(), false);
      peek(() => setTimeout(() => t?.peek && !grab && !grabs[1].matches(':hover') && glide(t.from, 420, 0, easeInOut, () => end(false)), 500));
    }, 350);
  };
  if (root.classList.contains('opening')) {
    book.querySelector('.front').addEventListener('animationend', opened);
    setTimeout(opened, 2600); // in case the animation never runs
  }
})();
