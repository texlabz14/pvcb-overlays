/* Serve o overlay em http://localhost:8080 e passa-lhe o chat da tua live do TikTok. */
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';

const PASTA = path.dirname(fileURLToPath(import.meta.url));
const FICHEIROS = { '/': 'index.html', '/index.html': 'index.html', '/campeonato': 'campeonato.html', '/painel': 'painel.html', '/estilo.css': 'estilo.css', '/ecra.js': 'ecra.js', '/calendario.js': 'calendario.js', '/logica.js': 'logica.js' };
const ESPN = 'https://site.api.espn.com/apis/site/v2/sports/soccer/por.1/scoreboard?limit=200&dates=';
const espera = ms => new Promise(r => setTimeout(r, ms));

/* Os nomes dos campos mudam entre versões do protocolo do TikTok; aceita os dois. */
export function traduzir(tipo, d) {
  const u = d.user || {};
  const uid = String(u.uniqueId || u.displayId || u.userId || u.id || '');
  const base = { tipo, uid, nome: u.nickname || uid };
  if (!uid) return null;
  if (tipo === 'chat') return { ...base, texto: String(d.comment ?? d.content ?? '').slice(0, 200) };
  if (tipo === 'gosto') return { ...base, n: Number(d.likeCount ?? d.count) || 1 };
  if (tipo === 'presente') {
    const g = d.giftDetails || d.gift || {};
    /* os presentes em série mandam um evento por unidade; só conta o último */
    if ((g.giftType ?? g.type) === 1 && !d.repeatEnd) return null;
  }
  return base;
}

const cache = new Map();
function resultados(d) {
  const v = cache.get(d);
  if (v && Date.now() - v.t < 10000) return v.p;
  const p = fetch(ESPN + d, { signal: AbortSignal.timeout(15000) }).then(r => { if (!r.ok) throw new Error('ESPN ' + r.status); return r.text(); });
  cache.set(d, { t: Date.now(), p });
  p.catch(() => cache.delete(d));
  return p;
}

export function criarServidor(porta) {
  const ecras = new Set();
  let texto = 'A arrancar';
  const enviar = ev => { if (ev) for (const r of ecras) r.write(`data: ${JSON.stringify(ev)}\n\n`); };
  const srv = http.createServer((q, r) => {
    const host = (q.headers.host || '').replace(/:\d+$/, '');
    if (host !== 'localhost' && host !== '127.0.0.1') { r.writeHead(403).end(); return; }
    const url = q.url.split('?')[0];
    if (url === '/eventos') {
      r.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
      r.write(': ok\n\n'); ecras.add(r); q.on('close', () => ecras.delete(r)); return;
    }
    if (url === '/resultados') {
      const d = new URL(q.url, 'http://localhost').searchParams.get('d') || '';
      if (!/^\d{6}(\d\d)?$/.test(d)) { r.writeHead(400).end(); return; }
      resultados(d).then(t => r.writeHead(200, { 'content-type': 'application/json' }).end(t), () => r.writeHead(502).end());
      return;
    }
    if (url === '/estado') { r.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ texto })); return; }
    if (url === '/enviar' && q.method === 'POST') {
      /* exigir JSON impede que outros sites abertos no browser mandem comandos */
      if (!/^application\/json/.test(q.headers['content-type'] || '')) { r.writeHead(415).end(); return; }
      let b = ''; q.on('data', c => { b += c; if (b.length > 4000) q.destroy(); });
      q.on('end', () => { try { enviar(JSON.parse(b)); r.writeHead(204).end(); } catch { r.writeHead(400).end(); } });
      return;
    }
    const f = FICHEIROS[url];
    if (!f) { r.writeHead(404).end(); return; }
    r.writeHead(200, { 'content-type': f.endsWith('.js') ? 'text/javascript; charset=utf-8' : f.endsWith('.css') ? 'text/css; charset=utf-8' : 'text/html; charset=utf-8', 'cache-control': 'no-store' });
    fs.createReadStream(path.join(PASTA, f)).pipe(r);
  });
  const pulso = setInterval(() => { for (const r of ecras) r.write(': \n\n'); }, 20000); pulso.unref();
  return { srv, enviar, estado: t => { if (t !== texto) console.log(t); texto = t; }, ouvir: () => new Promise((ok, ko) => srv.once('error', ko).listen(porta, '127.0.0.1', ok)) };
}

async function tiktok(utilizador, s) {
  const { TikTokLiveConnection, WebcastEvent, ControlEvent } = await import('tiktok-live-connector');
  for (;;) {
    const c = new TikTokLiveConnection(utilizador, { processInitialData: false });
    try {
      s.estado(`À procura da live de @${utilizador}`);
      const passa = (nome, tipo) => c.on(nome, d => { try { s.enviar(traduzir(tipo, d)); } catch (e) { console.error(e.message); } });
      passa(WebcastEvent.CHAT, 'chat'); passa(WebcastEvent.LIKE, 'gosto'); passa(WebcastEvent.GIFT, 'presente'); passa(WebcastEvent.FOLLOW, 'segue');
      c.on(ControlEvent.ERROR, () => {});
      const fim = new Promise(r => { c.once(ControlEvent.DISCONNECTED, r); c.once(WebcastEvent.STREAM_END, r); });
      await c.connect();
      s.estado(`Ligado ao chat de @${utilizador}`);
      await fim;
      s.estado('O chat desligou-se. Nova tentativa daqui a 10 segundos');
      try { await c.disconnect(); } catch {}
      await espera(10000);
    } catch (e) {
      s.estado(`Chat de @${utilizador} ainda não disponível (${e.message || e}). Nova tentativa daqui a 40 segundos`);
      await espera(40000);
    }
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const porta = Number(process.env.PORTA) || 8080, cfg = path.join(PASTA, 'config.json');
  let u = process.argv[2];
  if (!u) try { u = JSON.parse(fs.readFileSync(cfg, 'utf8')).utilizador; } catch {}
  if (!u) { const l = readline.createInterface({ input: process.stdin, output: process.stdout }); u = await l.question('O teu nome de utilizador do TikTok (sem @): '); l.close(); }
  u = String(u).trim().replace(/^@/, '');
  if (!u) { console.error('Falta o nome de utilizador.'); process.exit(1); }
  fs.writeFileSync(cfg, JSON.stringify({ utilizador: u }, null, 2));
  const s = criarServidor(porta);
  try { await s.ouvir(); } catch (e) {
    console.error(e.code === 'EADDRINUSE' ? `A porta ${porta} já está ocupada. O servidor já está aberto noutra janela?` : e.message); process.exit(1);
  }
  console.log(`\n  Campeonato do chat: http://localhost:${porta}/campeonato\n  Resultados reais:   http://localhost:${porta}/\n  Painel:             http://localhost:${porta}/painel\n\n  Deixa esta janela aberta durante a live.\n`);
  await tiktok(u, s);
}
