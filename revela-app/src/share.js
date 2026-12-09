/* teexj.raw: the Instagram story/post card, shared by the PC app and the phone page.
   Everything is drawn on a 1080-wide canvas so both give the same picture. */
(function () {
  const DISP = '"Inter Tight",-apple-system,"SF Pro Display","Segoe UI Variable Display","Segoe UI",sans-serif';
  const MONO = '"JetBrains Mono",ui-monospace,"SF Mono",Consolas,monospace';
  const MES = ['jan', 'fev', 'mar', 'abr', 'mai', 'jun', 'jul', 'ago', 'set', 'out', 'nov', 'dez'];
  const UNKNOWN = /^(desconhecid[ao]|unknown|-+|–)$/i;

  let fontsReady = null;
  function fonts(base) {
    if (fontsReady) return fontsReady;
    const add = (fam, file, w) => {
      try {
        const f = new FontFace(fam, `url(${base}fonts/${file})`, { weight: w });
        document.fonts.add(f);
        return f.load().catch(() => null);
      } catch (e) { return Promise.resolve(null); }
    };
    fontsReady = Promise.all([add('Inter Tight', 'InterTight.woff2', '100 900'), add('JetBrains Mono', 'JetBrainsMono.woff2', '100 900')]);
    return fontsReady;
  }

  const ls = (x, px) => { if ('letterSpacing' in x) x.letterSpacing = px + 'px'; };
  const font = (x, w, size, fam = DISP) => { x.font = `${w} ${size}px ${fam}`; };

  function rr(x, X, Y, w, h, r) {
    x.beginPath(); x.moveTo(X + r, Y); x.arcTo(X + w, Y, X + w, Y + h, r); x.arcTo(X + w, Y + h, X, Y + h, r);
    x.arcTo(X, Y + h, X, Y, r); x.arcTo(X, Y, X + w, Y, r); x.closePath();
  }

  /* Draw an image to fill a box, cropping the overflow; fy picks how high the crop sits. */
  function cover(x, im, X, Y, w, h, fy = 0.42) {
    const r = Math.max(w / im.width, h / im.height), dw = im.width * r, dh = im.height * r;
    x.drawImage(im, X + (w - dw) / 2, Y + (h - dh) * fy, dw, dh);
  }

  /* A soft, blurred copy of the photo: shrink it to a few pixels, then let smoothing spread it. */
  function blurred(x, im, W, H) {
    const s = document.createElement('canvas'); s.width = 18; s.height = Math.max(8, Math.round(18 * H / W));
    const sx = s.getContext('2d'); sx.imageSmoothingQuality = 'high'; cover(sx, im, 0, 0, s.width, s.height, 0.5);
    x.save(); x.imageSmoothingEnabled = true; x.imageSmoothingQuality = 'high'; x.drawImage(s, -40, -40, W + 80, H + 80); x.restore();
  }

  /* An accent taken from the photo: its most colourful pixels, brightened to read on dark. */
  function accentOf(im) {
    if (!im) return '#ff4b3e';
    try {
      const c = document.createElement('canvas'); c.width = 48; c.height = 48;
      const cx = c.getContext('2d'); cover(cx, im, 0, 0, 48, 48, 0.5);
      const d = cx.getImageData(0, 0, 48, 48).data, px = [];
      for (let i = 0; i < d.length; i += 4) {
        const r = d[i] / 255, g = d[i + 1] / 255, b = d[i + 2] / 255, mx = Math.max(r, g, b), mn = Math.min(r, g, b);
        const sat = mx ? (mx - mn) / mx : 0; px.push([sat * Math.sqrt(mx), r, g, b]);
      }
      px.sort((a, b) => b[0] - a[0]);
      const top = px.slice(0, Math.max(8, px.length / 12 | 0));
      if (top[0][0] < 0.18) return '#ff4b3e';
      let [r, g, b] = top.reduce((a, p) => [a[0] + p[1], a[1] + p[2], a[2] + p[3]], [0, 0, 0]).map(v => v / top.length);
      const mx = Math.max(r, g, b), mn = Math.min(r, g, b), l = (mx + mn) / 2, dd = mx - mn;
      let h = 0;
      if (dd) h = mx === r ? ((g - b) / dd) % 6 : mx === g ? (b - r) / dd + 2 : (r - g) / dd + 4;
      return `hsl(${Math.round(h * 60 + 360) % 360} ${Math.round(Math.max(65, Math.min(95, (dd / (1 - Math.abs(2 * l - 1) || 1)) * 100)))}% ${Math.round(Math.max(58, Math.min(68, l * 100)))}%)`;
    } catch (e) { return '#ff4b3e'; }
  }

  /* Wrap text into at most `max` lines, shrinking the size until it fits. */
  function fitLines(x, text, maxW, max, from, to, w = 800) {
    const words = String(text || '').trim().split(/\s+/).filter(Boolean);
    for (let s = from; s >= to; s -= 4) {
      font(x, w, s); ls(x, -s * 0.025);
      const lines = []; let cur = '';
      for (const wd of words) {
        const t = cur ? cur + ' ' + wd : wd;
        if (x.measureText(t).width <= maxW || !cur) cur = t; else { lines.push(cur); cur = wd; }
      }
      if (cur) lines.push(cur);
      if (lines.length <= max && lines.every(l => x.measureText(l).width <= maxW)) return { lines, size: s };
    }
    font(x, w, to); ls(x, -to * 0.025);
    const lines = [];
    let cur = '';
    for (const ch of words.join(' ')) { if (x.measureText(cur + ch + '…').width > maxW) { lines.push(cur); cur = ''; if (lines.length === max) break; } cur += ch; }
    if (lines.length < max && cur) lines.push(cur); else if (lines.length) lines[lines.length - 1] = lines[lines.length - 1].trimEnd() + '…';
    return { lines, size: to };
  }

  /* Shrink a single line until it fits, then clip as a last resort. */
  function shrink(x, t, maxW, size, min, w = 800) {
    for (let s = size; s >= min; s -= 2) { font(x, w, s); ls(x, -1); if (x.measureText(t).width <= maxW) return t; }
    return clip(x, t, maxW);
  }

  function clip(x, t, maxW) { t = String(t); while (x.measureText(t).width > maxW && t.length > 3) t = t.slice(0, -2).trimEnd() + '…'; return t; }

  function logoBox(x, o, X, Y, maxW, maxH, align = 'left', color = '#fff') {
    if (o.logo) {
      const r = Math.min(maxW / o.logo.width, maxH / o.logo.height), w = o.logo.width * r, h = o.logo.height * r;
      const lx = align === 'right' ? X - w : align === 'center' ? X - w / 2 : X;
      x.drawImage(o.logo, lx, Y + (maxH - h) / 2, w, h);
      return;
    }
    font(x, 800, Math.round(maxH * 0.42)); ls(x, -1);
    const t = o.brand || 'teexj.raw', tw = x.measureText(t).width, d = maxH * 0.13, total = tw + d * 2 + 14;
    const lx = align === 'right' ? X - total : align === 'center' ? X - total / 2 : X, cy = Y + maxH / 2;
    x.fillStyle = o.accent; x.beginPath(); x.arc(lx + d, cy, d, 0, 7); x.fill();
    x.fillStyle = color; x.textBaseline = 'middle'; x.fillText(t, lx + d * 2 + 14, cy + 2); x.textBaseline = 'alphabetic';
  }

  function stats(o) {
    const s = o.stats || {}, out = [];
    if (s.n) out.push([Number(s.n).toLocaleString('pt-PT'), s.n === 1 ? 'foto' : 'fotos']);
    if (s.f) out.push(['f/' + s.f, 'abertura']);
    if (s.iso) out.push([Number(Math.round(s.iso / 10) * 10).toLocaleString('pt-PT'), 'ISO médio']);
    if (s.cam && !UNKNOWN.test(s.cam)) out.push([s.cam.replace(/^Canon\s+/i, ''), 'câmara']);
    return out;
  }
  const lensOf = o => { const l = (o.stats || {}).lens; return l && !UNKNOWN.test(l) ? l : ''; };
  const dateTxt = o => o.date ? `${o.date.getDate()} ${MES[o.date.getMonth()]} ${o.date.getFullYear()}` : '';

  /* ---------------------------------------------------------------- templates */

  function cinema(x, o, W, H, st) {
    const k = st ? 1 : 0.8, P = 72;
    if (o.cover) cover(x, o.cover, 0, 0, W, H, 0.4);
    else { const g = x.createLinearGradient(0, 0, W, H); g.addColorStop(0, '#2b1d1b'); g.addColorStop(1, '#0c0c0b'); x.fillStyle = g; x.fillRect(0, 0, W, H); }
    let g = x.createLinearGradient(0, 0, 0, 320); g.addColorStop(0, 'rgba(0,0,0,.55)'); g.addColorStop(1, 'rgba(0,0,0,0)'); x.fillStyle = g; x.fillRect(0, 0, W, 320);
    g = x.createLinearGradient(0, H * 0.38, 0, H); g.addColorStop(0, 'rgba(8,8,8,0)'); g.addColorStop(0.45, 'rgba(8,8,8,.72)'); g.addColorStop(1, 'rgba(8,8,8,.96)'); x.fillStyle = g; x.fillRect(0, H * 0.38, W, H * 0.62);

    logoBox(x, o, P, P - 6, 340, 104 * k);
    const dt = dateTxt(o).toUpperCase();
    if (dt) {
      font(x, 500, 27, MONO); ls(x, 3); const tw = x.measureText(dt).width, pw = tw + 56, ph = 62;
      rr(x, W - P - pw, P + 14 * k, pw, ph, ph / 2); x.fillStyle = 'rgba(255,255,255,.14)'; x.fill();
      x.strokeStyle = 'rgba(255,255,255,.28)'; x.lineWidth = 2; x.stroke();
      x.fillStyle = '#fff'; x.textBaseline = 'middle'; x.fillText(dt, W - P - pw + 28, P + 14 * k + ph / 2 + 1); x.textBaseline = 'alphabetic';
    }

    const items = stats(o), lens = lensOf(o);
    const statH = items.length ? 132 * k : 0, bottom = H - (st ? 110 : 76);
    const t = fitLines(x, o.title, W - 2 * P, 3, st ? 150 : 124, 64);
    const lh = t.size * 0.98;
    let y = bottom - statH - (items.length ? 64 * k : 0) - (lens ? 58 : 0) - lh * (t.lines.length - 1);
    // kicker
    const kick = o.kicker || 'FOTOGRAFIA';
    x.fillStyle = o.accent; x.fillRect(P, y - t.size - 58 * k, 56, 7);
    font(x, 500, 28, MONO); ls(x, 5); x.fillText(clip(x, kick, W - 2 * P), P, y - t.size - 18 * k);
    // title
    x.fillStyle = '#fff'; font(x, 800, t.size); ls(x, -t.size * 0.025);
    t.lines.forEach((l, i) => x.fillText(l, P, y + i * lh));
    y += lh * (t.lines.length - 1);
    if (lens) { font(x, 500, 30); ls(x, 0); x.fillStyle = 'rgba(255,255,255,.7)'; x.fillText(clip(x, lens, W - 2 * P), P, y + 58); y += 58; }
    if (items.length) {
      y += 52 * k;
      x.fillStyle = 'rgba(255,255,255,.22)'; x.fillRect(P, y, W - 2 * P, 2);
      const cw = (W - 2 * P) / items.length;
      items.forEach(([v, l], i) => {
        const cx = P + i * cw;
        if (i) { x.fillStyle = 'rgba(255,255,255,.16)'; x.fillRect(cx - 1, y + 30 * k, 2, statH - 30 * k); }
        const px = cx + (i ? 28 : 0);
        x.fillStyle = '#fff'; x.fillText(shrink(x, v, cw - 40, 54 * k, 30), px, y + 30 * k + 56 * k);
        x.fillStyle = 'rgba(255,255,255,.6)'; font(x, 500, 22, MONO); ls(x, 3); x.fillText(clip(x, l.toUpperCase(), cw - 40), px, y + 30 * k + 98 * k);
      });
    }
  }

  function moldura(x, o, W, H, st) {
    const P = 72;
    x.fillStyle = '#0f0f0e'; x.fillRect(0, 0, W, H);
    if (o.cover) { blurred(x, o.cover, W, H); x.fillStyle = 'rgba(12,12,11,.62)'; x.fillRect(0, 0, W, H); }
    logoBox(x, o, W / 2, st ? 70 : 46, 380, st ? 96 : 76, 'center');
    const cy = st ? 220 : 160, cw = W - 2 * P;
    const ratio = o.cover ? o.cover.width / o.cover.height : 1.5;
    const ch = Math.round(st ? (ratio >= 1 ? Math.min(cw, cw / ratio * 1.3) : Math.min(cw / ratio, 1100)) : Math.min(cw / ratio, 640));
    x.save(); x.shadowColor = 'rgba(0,0,0,.55)'; x.shadowBlur = 70; x.shadowOffsetY = 26;
    rr(x, P, cy, cw, ch, 30); x.fillStyle = '#1a1a19'; x.fill(); x.restore();
    if (o.cover) { x.save(); rr(x, P, cy, cw, ch, 30); x.clip(); cover(x, o.cover, P, cy, cw, ch, 0.42); x.restore(); }
    x.save(); rr(x, P, cy, cw, ch, 30); x.strokeStyle = 'rgba(255,255,255,.14)'; x.lineWidth = 2; x.stroke(); x.restore();

    let y = cy + ch + (st ? 96 : 70);
    const dt = dateTxt(o).toUpperCase();
    x.fillStyle = o.accent; font(x, 500, 28, MONO); ls(x, 5); x.fillText(dt || o.kicker || 'FOTOGRAFIA', P, y);
    const room = H - y - (st ? 330 : 190);
    const t = fitLines(x, o.title, cw, room > 300 ? 3 : 2, st ? 124 : 96, 56);
    const lh = t.size * 1.0;
    y += 20 + t.size;
    x.fillStyle = '#fff'; font(x, 800, t.size); ls(x, -t.size * 0.025); t.lines.forEach((l, i) => x.fillText(l, P, y + i * lh));
    y += lh * (t.lines.length - 1);
    const lens = lensOf(o);
    if (lens) { font(x, 500, 30); ls(x, 0); x.fillStyle = 'rgba(255,255,255,.66)'; x.fillText(clip(x, lens, cw), P, y + 56); y += 56; }
    const items = stats(o);
    if (items.length) {
      const top = st ? Math.max(y + 70, H - 300) : y + 52, n = items.length, colW = cw / n;
      x.fillStyle = 'rgba(255,255,255,.2)'; x.fillRect(P, top, cw, 2);
      items.forEach(([v, l], i) => {
        const cx = P + i * colW;
        x.fillStyle = '#fff'; x.fillText(shrink(x, v, colW - 24, st ? 52 : 44, 28), cx, top + (st ? 82 : 66));
        x.fillStyle = 'rgba(255,255,255,.58)'; font(x, 500, 22, MONO); ls(x, 3); x.fillText(clip(x, l.toUpperCase(), colW - 24), cx, top + (st ? 124 : 102));
      });
    }
    if (o.kicker && dt && st) { x.fillStyle = 'rgba(255,255,255,.55)'; font(x, 500, 26, MONO); ls(x, 4); x.textAlign = 'center'; x.fillText(o.kicker, W / 2, H - 70); x.textAlign = 'left'; }
  }

  function minimal(x, o, W, H, st) {
    const P = 64;
    if (o.cover) cover(x, o.cover, 0, 0, W, H, 0.45); else { x.fillStyle = '#1a1a19'; x.fillRect(0, 0, W, H); }
    x.fillStyle = 'rgba(0,0,0,.12)'; x.fillRect(0, 0, W, H);
    let g = x.createLinearGradient(0, 0, 0, H * 0.34); g.addColorStop(0, 'rgba(0,0,0,.6)'); g.addColorStop(1, 'rgba(0,0,0,0)'); x.fillStyle = g; x.fillRect(0, 0, W, H * 0.34);
    g = x.createLinearGradient(0, H * 0.66, 0, H); g.addColorStop(0, 'rgba(0,0,0,0)'); g.addColorStop(1, 'rgba(0,0,0,.75)'); x.fillStyle = g; x.fillRect(0, H * 0.66, W, H * 0.34);
    // viewfinder corners
    const I = 44, L = 84; x.strokeStyle = 'rgba(255,255,255,.92)'; x.lineWidth = 5; x.lineCap = 'square';
    for (const [cx, cy, dx, dy] of [[I, I, 1, 1], [W - I, I, -1, 1], [I, H - I, 1, -1], [W - I, H - I, -1, -1]]) {
      x.beginPath(); x.moveTo(cx, cy + dy * L); x.lineTo(cx, cy); x.lineTo(cx + dx * L, cy); x.stroke();
    }
    // title and date, top left
    const t = fitLines(x, o.title, W - 2 * P - 40, 2, st ? 104 : 88, 52);
    let y = P + 60 + t.size;
    x.fillStyle = '#fff'; font(x, 800, t.size); ls(x, -t.size * 0.025); t.lines.forEach((l, i) => x.fillText(l, P + 20, y + i * t.size));
    y += t.size * (t.lines.length - 1) + 64;
    const dt = dateTxt(o).toUpperCase();
    const s0 = o.stats || {}, head = [dt, s0.n ? s0.n + (s0.n === 1 ? ' FOTO' : ' FOTOS') : ''].filter(Boolean).join('  ·  ');
    if (head) { x.fillStyle = o.accent; x.beginPath(); x.arc(P + 34, y - 10, 12, 0, 7); x.fill(); x.fillStyle = '#fff'; font(x, 500, 28, MONO); ls(x, 4); x.fillText(head, P + 60, y); }
    // exif strip, bottom left; logo, bottom right
    const s = o.stats || {}, bits = [];
    if (s.cam && !UNKNOWN.test(s.cam)) bits.push(s.cam.replace(/^Canon\s+/i, ''));
    if (s.f) bits.push('f/' + s.f);
    if (s.iso) bits.push('ISO ' + Math.round(s.iso / 10) * 10);
    const by = H - P - 40;
    logoBox(x, o, W - P - 20, by - 70, 260, 82, 'right');
    const maxW = W - 2 * P - 330;
    font(x, 500, 26, MONO); ls(x, 1); x.fillStyle = '#fff';
    x.fillText(clip(x, bits.join('  ·  ').toUpperCase(), maxW), P + 20, by);
    const lens = lensOf(o);
    if (lens) { x.fillStyle = 'rgba(255,255,255,.7)'; x.fillText(clip(x, lens.toUpperCase(), maxW), P + 20, by - 46); }
    if (o.kicker) { x.fillStyle = 'rgba(255,255,255,.7)'; x.fillText(clip(x, o.kicker, maxW), P + 20, by - (lens ? 92 : 46)); }
  }

  const TPL = { cinema, moldura, minimal };

  function draw(canvas, o) {
    const W = 1080, H = o.fmt === 'post' ? 1350 : 1920, st = o.fmt !== 'post';
    canvas.width = W; canvas.height = H;
    const x = canvas.getContext('2d');
    x.textAlign = 'left'; x.textBaseline = 'alphabetic';
    o = { ...o, accent: o.accent || accentOf(o.cover), title: (o.title || '').trim() || 'Sem título' };
    (TPL[o.tpl] || cinema)(x, o, W, H, st);
    ls(x, 0);
  }

  window.TeexShare = { draw, fonts, accentOf, TEMPLATES: [['cinema', 'Cinema'], ['moldura', 'Moldura'], ['minimal', 'Visor']] };
})();
