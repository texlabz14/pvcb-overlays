/* Regras da live, sem nada de ecrã: classificação, jornadas, palpites e leitura do chat. */
(function (g) {
  const EQUIPAS = {
    437:   { nome: 'FC Porto', cor: '#1a3fc4', alias: ['porto', 'fcp', 'fc porto', 'dragoes'] },
    1929:  { nome: 'Benfica', cor: '#d8232a', alias: ['benfica', 'slb', 'sl benfica', 'aguias'] },
    2250:  { nome: 'Sporting', cor: '#008127', alias: ['sporting', 'scp', 'sporting cp', 'leoes'] },
    2994:  { nome: 'SC Braga', cor: '#c4161c', alias: ['braga', 'scb', 'sc braga'] },
    5309:  { nome: 'V. Guimarães', cor: '#1b1b1b', alias: ['vitoria', 'guimaraes', 'vsc', 'v guimaraes', 'vitoria sc', 'vitoria de guimaraes'] },
    12215: { nome: 'Santa Clara', cor: '#b3121a', alias: ['santa clara', 'cdsc'] },
    3699:  { nome: 'Gil Vicente', cor: '#de1f26', alias: ['gil vicente', 'gil', 'gvfc'] },
    15784: { nome: 'Arouca', cor: '#e8b800', alias: ['arouca', 'fca'] },
    21607: { nome: 'Ac. Viseu', cor: '#1b1b1b', alias: ['viseu', 'academico', 'ac viseu', 'academico de viseu', 'acv'] },
    21613: { nome: 'Alverca', cor: '#0047ab', alias: ['alverca', 'alv'] },
    12698: { nome: 'Famalicão', cor: '#183760', alias: ['famalicao', 'fcf', 'fama'] },
    3472:  { nome: 'Nacional', cor: '#1b1b1b', alias: ['nacional', 'cdn', 'nacional da madeira'] },
    3696:  { nome: 'Moreirense', cor: '#288a00', alias: ['moreirense', 'mfc'] },
    21610: { nome: 'E. Amadora', cor: '#3b8132', alias: ['estrela', 'amadora', 'estrela da amadora', 'e amadora'] },
    3822:  { nome: 'Rio Ave', cor: '#2f8a3f', alias: ['rio ave', 'rafc'] },
    21581: { nome: 'Casa Pia', cor: '#1b1b1b', alias: ['casa pia', 'cpac'] },
    552:   { nome: 'Marítimo', cor: '#008222', alias: ['maritimo', 'csm'] },
    12216: { nome: 'Estoril', cor: '#d9a900', alias: ['estoril', 'estoril praia', 'canarinhos'] },
  };
  const ALIAS = {};
  for (const id in EQUIPAS) for (const a of EQUIPAS[id].alias) ALIAS[a] = id;

  const limpar = s => String(s || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
    .replace(/[^a-z0-9:–\- ]+/g, ' ').replace(/\s+/g, ' ').trim();

  function clube(txt) {
    let s = limpar(txt).replace(/[:–-]/g, ' ').replace(/\s+/g, ' ').trim();
    s = s.replace(/^(.+?)(?: \1)+$/, '$1'); /* "benfica benfica benfica" */
    if (ALIAS[s]) return ALIAS[s];
    s = s.replace(/^((golo|forca|viva|sou|eu|allez|vamos|bora|do|da|de|o|a|pelo|somos)\s+)+/, '');
    return ALIAS[s] || null;
  }

  /* Só conta a mensagem inteira: "benfica" é um voto, "o benfica joga mal" é conversa. */
  function interpretar(txt) {
    const s = limpar(txt);
    if (!s || s.length > 60) return null;
    let m = s.match(/^(?:j|jornada)\s*(\d{1,2})$/);
    if (m) return +m[1] >= 1 && +m[1] <= 34 ? { tipo: 'jornada', n: +m[1] } : null;
    if (/^(tabela|classificacao)$/.test(s)) return { tipo: 'tabela' };
    m = s.match(/^([a-z ]*?)\s*(\d{1,2})\s*(?:-|–|:|x|a)\s*(\d{1,2})\s*([a-z ]*)$/);
    if (m) {
      const casa = m[1] ? clube(m[1]) : null, fora = m[4] ? clube(m[4]) : null;
      if ((m[1] && !casa) || (m[4] && !fora) || (fora && !casa) || +m[2] > 15 || +m[3] > 15) return null;
      return { tipo: 'palpite', a: +m[2], b: +m[3], casa, fora };
    }
    const id = clube(txt);
    return id ? { tipo: 'clube', id } : null;
  }

  /* Põe o palpite na ordem casa-fora do jogo; null se falar de outros clubes. */
  function orientar(p, jogo) {
    if (!p.casa) return { c: p.a, f: p.b };
    if (p.casa === jogo.casa && (!p.fora || p.fora === jogo.fora)) return { c: p.a, f: p.b };
    if (p.casa === jogo.fora && (!p.fora || p.fora === jogo.casa)) return { c: p.b, f: p.a };
    return null;
  }

  function lerEspn(json) {
    return (json.events || []).map(e => {
      const c = e.competitions[0], t = e.status.type;
      const casa = c.competitors.find(x => x.homeAway === 'home'), fora = c.competitors.find(x => x.homeAway === 'away');
      const estado = t.completed ? 'fim' : t.state === 'in' ? 'vivo' : t.state === 'post' || /POSTPONED|CANCELED/.test(t.name) ? 'adiado' : 'porjogar';
      return { id: casa.team.id + '-' + fora.team.id, casa: casa.team.id, fora: fora.team.id, data: Date.parse(e.date),
        estado, gc: +casa.score || 0, gf: +fora.score || 0,
        minuto: t.name === 'STATUS_HALFTIME' ? 'Intervalo' : (e.status.displayClock || '') };
    });
  }

  const PESO = { fim: 3, vivo: 2, porjogar: 1, adiado: 0 };
  /* Junta jogos novos ao mapa. Um jogo adiado pode vir duas vezes: na mesma leitura fica o mais avançado. */
  function juntar(mapa, jogos) {
    const novos = {};
    for (const j of jogos) if (!novos[j.id] || PESO[j.estado] > PESO[novos[j.id].estado]) novos[j.id] = j;
    for (const id in novos) {
      const v = mapa[id], n = novos[id];
      if (v && v.estado === 'fim' && n.estado !== 'fim') continue;
      if (v && n.estado === 'adiado' && v.estado === 'porjogar' && v.data > n.data) continue;
      mapa[id] = n;
    }
    return mapa;
  }

  const conta = j => j && (j.estado === 'fim' || j.estado === 'vivo');

  function somar(jogos) {
    const t = {};
    const l = id => t[id] || (t[id] = { id, j: 0, v: 0, e: 0, d: 0, gm: 0, gs: 0, dg: 0, pts: 0 });
    for (const x of jogos) for (const [id, m, s] of [[x.casa, x.gc, x.gf], [x.fora, x.gf, x.gc]]) {
      const r = l(id); r.j++; r.gm += m; r.gs += s; r.dg = r.gm - r.gs;
      if (m > s) { r.v++; r.pts += 3; } else if (m === s) { r.e++; r.pts++; } else r.d++;
    }
    return t;
  }

  /* Classificação só com os jogos das jornadas 1 a n. O confronto direto entra
     quando as equipas empatadas já fizeram todos os jogos entre si. */
  function classificacao(cal, mapa, n) {
    const jogos = cal.slice(0, n).flat().map(id => mapa[id]).filter(conta);
    const t = somar(jogos);
    for (const id in EQUIPAS) if (!t[id]) t[id] = { id, j: 0, v: 0, e: 0, d: 0, gm: 0, gs: 0, dg: 0, pts: 0 };
    const geral = (a, b) => b.dg - a.dg || b.v - a.v || b.gm - a.gm || EQUIPAS[a.id].nome.localeCompare(EQUIPAS[b.id].nome, 'pt');
    const grupos = {};
    for (const r of Object.values(t)) (grupos[r.pts] = grupos[r.pts] || []).push(r);
    return Object.keys(grupos).map(Number).sort((a, b) => b - a).flatMap(p => {
      const g = grupos[p], ids = new Set(g.map(r => r.id));
      const entre = jogos.filter(x => ids.has(x.casa) && ids.has(x.fora));
      if (g.length < 2 || entre.length < g.length * (g.length - 1)) return g.sort(geral);
      const d = somar(entre);
      return g.sort((a, b) => d[b.id].pts - d[a.id].pts || d[b.id].dg - d[a.id].dg || geral(a, b));
    }).map((r, i) => ({ ...r, pos: i + 1 }));
  }

  function jornadaAtual(cal, mapa) {
    let n = 1;
    cal.forEach((r, i) => { if (r.some(id => conta(mapa[id]))) n = i + 1; });
    return n;
  }

  /* Jogo que recebe palpites: o próximo a começar; à mesma hora, o dos clubes com mais pontos. */
  function proximoJogo(mapa, tabela, agora) {
    const pts = Object.fromEntries(tabela.map(r => [r.id, r.pts]));
    return Object.values(mapa).filter(j => j.estado === 'porjogar' && j.data > agora)
      .sort((a, b) => a.data - b.data || (pts[b.casa] + pts[b.fora]) - (pts[a.casa] + pts[a.fora]))[0] || null;
  }

  /* 3 pontos pelo resultado exato, 1 por acertar em quem ganha (ou no empate). */
  function pontosPalpite(p, j) {
    if (p.c === j.gc && p.f === j.gf) return 3;
    return Math.sign(p.c - p.f) === Math.sign(j.gc - j.gf) ? 1 : 0;
  }
  function ligaPalpites(palpites, mapa) {
    const t = {};
    for (const id in palpites) {
      const j = mapa[id];
      if (!j || j.estado !== 'fim') continue;
      for (const u in palpites[id]) {
        const p = palpites[id][u], r = t[u] || (t[u] = { nome: p.nome, pts: 0, exatos: 0, jogos: 0 });
        const x = pontosPalpite(p, j);
        r.nome = p.nome; r.pts += x; r.jogos++; if (x === 3) r.exatos++;
      }
    }
    return Object.values(t).filter(r => r.pts).sort((a, b) => b.pts - a.pts || b.exatos - a.exatos || a.jogos - b.jogos);
  }

  g.Liga = { EQUIPAS, interpretar, orientar, lerEspn, juntar, conta, classificacao, jornadaAtual, proximoJogo, pontosPalpite, ligaPalpites };
})(globalThis);
