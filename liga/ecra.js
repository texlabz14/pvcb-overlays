/* Peças de ecrã usadas pelos dois modos. Precisa de logica.js antes. */
const L = Liga, CAL = CALENDARIO, $ = s => document.querySelector(s);
const Q = new URLSearchParams(location.search);
if (Q.get('camara')) document.body.classList.add('camara');
const LOCAL = /^(localhost|127\.0\.0\.1)$/.test(location.hostname);

/* ---------- ajudas de ecrã ---------- */
function el(tag, cls, ...filhos) {
  const e = document.createElement(tag); if (cls) e.className = cls;
  for (const f of filhos) if (f != null) e.append(f);
  return e;
}
const nome = id => L.EQUIPAS[id].nome;
function escudo(id) {
  const e = el('span', 'esc', nome(id).replace(/^(FC|SC|V\.|E\.|Ac\.) /, '').slice(0, 3).toUpperCase());
  e.style.background = L.EQUIPAS[id].cor;
  const i = new Image(); i.alt = '';
  i.onload = () => e.classList.add('ok'); i.onerror = () => i.remove();
  i.src = `https://a.espncdn.com/i/teamlogos/soccer/500/${id}.png`;
  e.append(i); return e;
}
function escala() {
  const k = Math.min(innerWidth / 1080, innerHeight / 1920);
  $('#tela').style.transform = `translate(${(innerWidth - 1080 * k) / 2}px,${(innerHeight - 1920 * k) / 2}px) scale(${k})`;
}
addEventListener('resize', escala); escala();

function cabecalho(t, s) { $('#titulo').textContent = t; $('#sub').textContent = s || ''; }
const plural = (n, a, b) => `${n} ${n === 1 ? a : b}`;

/* Tabela animada: cada linha parte do lugar antigo (pa) para o novo. */
function cenaTabela(t, pa, semAnim) {
  const c = el('div', 'cena'), h = el('div', 'colunas');
  for (const x of ['', '', '', '', 'J', 'DG', 'Pts']) h.append(el('span', '', x));
  c.append(h);
  const y = p => `translateY(${38 + (p - 1) * 54.5}px)`, linhas = [];
  for (const r of t) {
    const d = pa[r.id] - r.pos;
    const l = el('div', 'lin' + (r.pos === 1 ? ' lider' : r.pos === 16 ? ' play' : r.pos > 16 ? ' desce' : ''),
      el('span', 'p', String(r.pos)), el('span', 'mv' + (d > 0 ? ' s' : d < 0 ? ' b' : ''), d > 0 ? '▲' + d : d < 0 ? '▼' + -d : '–'),
      escudo(r.id), el('span', 'nome', nome(r.id)), el('span', 'n', String(r.j)),
      el('span', 'n', (r.dg > 0 ? '+' : r.dg < 0 ? '−' : '') + Math.abs(r.dg)), el('span', 'pts', String(r.pts)));
    l.style.top = 0; l.style.transform = y(semAnim ? r.pos : pa[r.id]);
    linhas.push([l, r.pos]); c.append(l);
  }
  if (!semAnim) setTimeout(() => linhas.forEach(([l, p]) => l.style.transform = y(p)), 1300);
  return c;
}

/* ---------- faixa ---------- */
let DICAS_ATIVAS = [], dica = 0, faixaLivre = 0;
function faixa(partes, cls) { const d = el('div'); d.append(partes[0], partes[1] ? el('b', '', partes[1]) : '', partes[2] || ''); $('#faixa').className = cls || ''; $('#faixa').replaceChildren(d); }
function acao(quem, oque) { faixa(['', quem, oque], 'acao'); faixaLivre = Date.now() + 4000; }
function rodarDica() { if (Date.now() >= faixaLivre) faixa(DICAS_ATIVAS[dica++ % DICAS_ATIVAS.length]); }
function iniciarFaixa(d) { DICAS_ATIVAS = d; setInterval(rodarDica, 5000); rodarDica(); }


/* Eventos do servidor local: chat do TikTok e botões do painel. */
function ligar(aoChat, aoComando) {
  if (!LOCAL) return;
  new EventSource('/eventos').onmessage = m => { const e = JSON.parse(m.data); e.tipo === 'comando' ? aoComando(e.valor) : aoChat(e); };
}
