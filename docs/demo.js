// The try-it window: a weekly report drawn on a canvas, and InkPop's tools working on it.
// Pen, highlighter, arrow, box, censor (pixelates the report under it), stickers, colours, undo,
// clear, and S copies the result to the clipboard with the app's confirmation.
const root = document.querySelector('[data-demo]');
if (root) init(root);

function init(root) {
  const cv = root.querySelector('canvas');
  const ctx = cv.getContext('2d');
  const toast = root.querySelector('.demo__toast');
  const COLOURS = ['#EF4444', '#F97316', '#FACC15', '#22C55E', '#3B82F6', '#EC4899', '#FFFFFF', '#1C1C22'];
  const STICKERS = ['st-num-1', 'st-num-2', 'st-num-3', 'st-0', 'st-1', 'st-2', 'st-8'];
  const imgs = {};
  for (const s of STICKERS) { const i = new Image(); i.src = `img/app/${s}.png`; i.onload = draw; imgs[s] = i; }

  let W = 0, H = 0, dpr = 1;
  const base = document.createElement('canvas');
  const bctx = base.getContext('2d');
  let tool = 'pen', colour = 0, size = 1, sticker = 0;
  let shapes = [], cur = null, started = false;

  // ---------------------------------------------------------------- the report under the drawings
  const LAYOUT = {};
  function drawBase() {
    base.width = W * dpr; base.height = H * dpr;
    const g = bctx; g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.fillStyle = '#ffffff'; g.fillRect(0, 0, W, H);
    // window chrome
    g.fillStyle = '#f3f3f5'; g.fillRect(0, 0, W, 40);
    g.fillStyle = '#e2e2e8'; g.fillRect(0, 40, W, 1);
    ['#ff5f57', '#febc2e', '#28c840'].forEach((c, i) => { g.fillStyle = c; g.beginPath(); g.arc(20 + i * 18, 20, 6, 0, 7); g.fill(); });
    g.fillStyle = '#5c5c66'; g.font = '600 14px Quicksand, sans-serif'; g.textBaseline = 'middle';
    g.fillText('Weekly report · Sign-ups', 84, 21);
    const narrow = W < 760;
    const pad = narrow ? 20 : 48, top = narrow ? 120 : 132;
    g.fillStyle = '#1c1c22'; g.textBaseline = 'alphabetic';
    g.font = `600 ${narrow ? 22 : 30}px Quicksand, sans-serif`; g.fillText('Sign-ups by week', pad, top);
    g.fillStyle = '#6a6a74'; g.font = '500 15px Quicksand, sans-serif';
    g.fillText('Weeks 1 to 8 · all plans', pad, top + 26);
    // chart
    const chartW = narrow ? W - pad * 2 : Math.min(W * 0.52, 640);
    const cx = pad, cy = top + 56, ch = Math.max(120, H - cy - 56);
    const vals = [212, 248, 231, 305, 288, 534, 362, 391];
    const max = 600, bw = chartW / vals.length;
    g.strokeStyle = '#ececf1'; g.lineWidth = 1;
    for (let k = 0; k <= 3; k++) { const y = cy + ch - (ch * k) / 3; g.beginPath(); g.moveTo(cx, y + .5); g.lineTo(cx + chartW, y + .5); g.stroke(); }
    vals.forEach((v, i) => {
      const h = (v / max) * ch, x = cx + i * bw + bw * 0.18;
      g.fillStyle = i === 5 ? '#1c1c22' : '#c9ccd6';
      roundRect(g, x, cy + ch - h, bw * 0.64, h, 5); g.fill();
      g.fillStyle = '#6a6a74'; g.font = '500 13px Quicksand, sans-serif'; g.textAlign = 'center';
      g.fillText('W' + (i + 1), x + bw * 0.32, cy + ch + 20);
      if (!narrow) { g.fillStyle = '#1c1c22'; g.fillText(String(v), x + bw * 0.32, cy + ch - h - 8); }
      g.textAlign = 'left';
    });
    LAYOUT.peak = { x: cx + 5 * bw + bw * 0.5, y: cy + ch - (534 / max) * ch, bw };
    // customer list
    if (!narrow) {
      const lx = cx + chartW + 56, lw = W - lx - pad;
      if (lw > 220) {
        g.fillStyle = '#1c1c22'; g.font = '600 18px Quicksand, sans-serif'; g.fillText('New accounts', lx, cy + 8);
        const rows = [['Studio Nord', 'billing@nord.example'], ['Lake Dental', 'ana.lago@lake.example'], ['Brickworks', 'tom.b@brick.example'], ['Orto Verde', 'orders@orto.example'], ['Pixel Bakery', 'hi@pixelbake.example']];
        rows.forEach(([n, e], i) => {
          const y = cy + 44 + i * 52;
          g.fillStyle = '#eef0f4'; g.beginPath(); g.arc(lx + 16, y + 6, 16, 0, 7); g.fill();
          g.fillStyle = '#1c1c22'; g.font = '600 15px Quicksand, sans-serif'; g.fillText(n, lx + 44, y);
          g.fillStyle = '#6a6a74'; g.font = '500 14px Quicksand, sans-serif'; g.fillText(e, lx + 44, y + 19);
          g.fillStyle = '#ececf1'; g.fillRect(lx, y + 32, lw, 1);
        });
        LAYOUT.emails = rows.map((r, i) => ({ x: lx + 40, y: cy + 44 + i * 52 + 6, w: Math.min(lw - 44, 200), h: 20 }));
      }
    }
  }

  // ---------------------------------------------------------------- drawing the shapes
  function strokeOf(s) { return { pen: 4, marker: 18, arrow: 4, rect: 4 }[s.tool] * s.size; }
  function paint(g, s) {
    g.save();
    g.lineCap = 'round'; g.lineJoin = 'round';
    if (s.tool === 'censor') {
      const r = norm(s); if (r.w < 2 || r.h < 2) { g.restore(); return; }
      const cell = 7, sw = Math.max(1, Math.round(r.w / cell)), sh = Math.max(1, Math.round(r.h / cell));
      const t = document.createElement('canvas'); t.width = sw; t.height = sh;
      const tg = t.getContext('2d'); tg.imageSmoothingEnabled = true;
      tg.drawImage(base, r.x * dpr, r.y * dpr, r.w * dpr, r.h * dpr, 0, 0, sw, sh);
      g.imageSmoothingEnabled = false; g.drawImage(t, 0, 0, sw, sh, r.x, r.y, r.w, r.h);
    } else if (s.tool === 'sticker') {
      const im = imgs[s.name], d = 44 * s.size;
      if (im && im.complete) g.drawImage(im, s.x - d / 2, s.y - d / 2, d, d);
    } else {
      g.strokeStyle = s.colour; g.lineWidth = strokeOf(s);
      if (s.tool === 'marker') { g.globalAlpha = 0.38; g.globalCompositeOperation = 'multiply'; }
      if (s.tool === 'pen' || s.tool === 'marker') {
        const p = s.pts; g.beginPath(); g.moveTo(p[0].x, p[0].y);
        for (let i = 1; i < p.length - 1; i++) { const mx = (p[i].x + p[i + 1].x) / 2, my = (p[i].y + p[i + 1].y) / 2; g.quadraticCurveTo(p[i].x, p[i].y, mx, my); }
        const l = p[p.length - 1]; g.lineTo(l.x, l.y); g.stroke();
      } else if (s.tool === 'rect') {
        const r = norm(s); roundRect(g, r.x, r.y, r.w, r.h, 6); g.stroke();
      } else if (s.tool === 'arrow') {
        const { x0, y0, x1, y1 } = s, a = Math.atan2(y1 - y0, x1 - x0), hl = 16 + strokeOf(s) * 2;
        g.beginPath(); g.moveTo(x0, y0); g.lineTo(x1, y1); g.stroke();
        g.beginPath(); g.moveTo(x1 - hl * Math.cos(a - .45), y1 - hl * Math.sin(a - .45)); g.lineTo(x1, y1); g.lineTo(x1 - hl * Math.cos(a + .45), y1 - hl * Math.sin(a + .45)); g.stroke();
      }
    }
    g.restore();
  }
  function draw() {
    if (!W) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    ctx.drawImage(base, 0, 0, W, H);
    for (const s of shapes) paint(ctx, s);
    if (cur) paint(ctx, cur);
  }

  // the finished example on load, so the window never opens empty
  function example() {
    shapes = [];
    const p = LAYOUT.peak;
    if (p) {
      const pts = []; const rx = p.bw * 0.62, ry = 46;
      for (let k = 0; k <= 40; k++) { const t = -0.4 + (k / 40) * Math.PI * 2.1; pts.push({ x: p.x + rx * Math.cos(t), y: p.y + 10 + ry * Math.sin(t) }); }
      shapes.push({ tool: 'pen', colour: COLOURS[0], size: 1, pts });
      shapes.push({ tool: 'arrow', colour: COLOURS[0], size: 1, x0: p.x - p.bw * 2.4, y0: p.y - 40, x1: p.x - rxSafe(p), y1: p.y - 6 });
    }
    if (LAYOUT.emails) for (const e of LAYOUT.emails.slice(0, 3)) shapes.push({ tool: 'censor', x0: e.x, y0: e.y, x1: e.x + e.w, y1: e.y + e.h });
  }
  const rxSafe = p => p.bw * 0.7;

  // ---------------------------------------------------------------- size and input
  function resize() {
    const r = root.getBoundingClientRect();
    const w = Math.round(r.width), h = Math.round(r.height);
    if (!w || !h || (w === W && h === H)) return;
    const first = !W;
    W = w; H = h; dpr = Math.min(2, window.devicePixelRatio || 1);
    cv.width = W * dpr; cv.height = H * dpr;
    drawBase();
    if (first || !started) example();
    draw();
  }
  const pos = e => { const r = cv.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
  cv.addEventListener('pointerdown', e => {
    if (e.button !== 0) return;
    cv.setPointerCapture(e.pointerId); cv.focus({ preventScroll: true });
    started = true;
    const p = pos(e), c = COLOURS[colour];
    if (tool === 'sticker') { shapes.push({ tool, name: STICKERS[sticker], x: p.x, y: p.y, size }); sticker = (sticker + 1) % STICKERS.length; draw(); return; }
    cur = (tool === 'pen' || tool === 'marker') ? { tool, colour: c, size, pts: [p] } : { tool, colour: c, size, x0: p.x, y0: p.y, x1: p.x, y1: p.y };
  });
  cv.addEventListener('pointermove', e => {
    if (!cur) return;
    const p = pos(e);
    if (cur.pts) cur.pts.push(p); else { cur.x1 = p.x; cur.y1 = p.y; }
    draw();
  });
  const end = () => { if (!cur) return; if (cur.pts ? cur.pts.length > 1 : Math.hypot(cur.x1 - cur.x0, cur.y1 - cur.y0) > 4) shapes.push(cur); cur = null; draw(); };
  cv.addEventListener('pointerup', end); cv.addEventListener('pointercancel', end);

  function setTool(t) {
    tool = t;
    root.querySelectorAll('[data-tool]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.tool === t)));
  }
  function setColour(i) { colour = (i + COLOURS.length) % COLOURS.length; root.style.setProperty('--dot', COLOURS[colour]); }
  function undo() { started = true; shapes.pop(); draw(); }
  function clear() { started = true; shapes = []; draw(); }
  async function copy() {
    draw();
    const url = cv.toDataURL('image/png');
    let ok = false;
    try {
      const blob = await new Promise(r => cv.toBlob(r, 'image/png'));
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
      ok = true;
    } catch { ok = false; }
    toast.innerHTML = `<img src="${url}" alt="">${ok ? 'Copied to clipboard' : 'Your browser blocked the clipboard'}`;
    toast.classList.add('is-on');
    clearTimeout(copy.t); copy.t = setTimeout(() => toast.classList.remove('is-on'), 1900);
  }
  root.querySelectorAll('[data-tool]').forEach(b => b.addEventListener('click', () => { setTool(b.dataset.tool); cv.focus({ preventScroll: true }); }));
  root.querySelector('[data-act="colour"]').addEventListener('click', () => setColour(colour + 1));
  root.querySelector('[data-act="undo"]').addEventListener('click', undo);
  root.querySelector('[data-act="clear"]').addEventListener('click', clear);
  root.querySelector('[data-act="copy"]').addEventListener('click', copy);
  root.addEventListener('keydown', e => {
    const k = e.key.toLowerCase();
    if ((e.ctrlKey || e.metaKey) && k === 'z') { undo(); e.preventDefault(); return; }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const map = { p: 'pen', h: 'marker', a: 'arrow', r: 'rect', c: 'censor', k: 'sticker' };
    if (map[k]) { setTool(map[k]); e.preventDefault(); }
    else if (k >= '1' && k <= '8') { setColour(+k - 1); e.preventDefault(); }
    else if (k === 's') { copy(); e.preventDefault(); }
    else if (k === 'delete') { clear(); e.preventDefault(); }
    else if (k === '+' || k === '=') { size = Math.min(3, size * 1.25); }
    else if (k === '-') { size = Math.max(0.5, size / 1.25); }
  });

  setColour(0);
  new ResizeObserver(resize).observe(root);
  (document.fonts ? document.fonts.ready : Promise.resolve()).then(() => { W = 0; H = 0; resize(); });
}

function norm(s) { return { x: Math.min(s.x0, s.x1), y: Math.min(s.y0, s.y1), w: Math.abs(s.x1 - s.x0), h: Math.abs(s.y1 - s.y0) }; }
function roundRect(g, x, y, w, h, r) {
  r = Math.min(r, w / 2, h / 2);
  g.beginPath(); g.moveTo(x + r, y); g.arcTo(x + w, y, x + w, y + h, r); g.arcTo(x + w, y + h, x, y + h, r);
  g.arcTo(x, y + h, x, y, r); g.arcTo(x, y, x + w, y, r); g.closePath();
}
