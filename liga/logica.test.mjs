import test from 'node:test';
import assert from 'node:assert/strict';
import './calendario.js';
import './logica.js';
import { traduzir } from './servidor.mjs';
const L = globalThis.Liga, CAL = globalThis.CALENDARIO;
const jogo = (id, gc, gf, estado = 'fim') => ({ id, casa: id.split('-')[0], fora: id.split('-')[1], gc, gf, estado, data: 0 });

test('calendário: 34 jornadas, 306 jogos, 18 equipas em cada', () => {
  assert.equal(CAL.length, 34);
  assert.equal(new Set(CAL.flat()).size, 306);
  for (const r of CAL) assert.equal(new Set(r.flatMap(x => x.split('-'))).size, 18);
});
test('chat: comandos e conversa', () => {
  const i = L.interpretar;
  assert.deepEqual(i('J5'), { tipo: 'jornada', n: 5 });
  assert.deepEqual(i('jornada 12!'), { tipo: 'jornada', n: 12 });
  assert.equal(i('j35'), null);
  assert.equal(i('Força Benfica 🦅').id, '1929');
  assert.equal(i('vitória').id, '5309');
  assert.equal(i('Gil Vicente gil vicente GIL VICENTE').id, '3699');
  assert.equal(i('golo porto').id, '437');
  assert.equal(i('o benfica joga mal'), null);
  assert.equal(i('boa noite'), null);
  assert.equal(i('20-1'), null);
  assert.equal(i('classificação').tipo, 'tabela');
  const p = i('2-1'); assert.deepEqual([p.tipo, p.a, p.b], ['palpite', 2, 1]);
});
test('palpite com clubes fica na ordem casa-fora', () => {
  const j = { casa: '1929', fora: '2250' }, o = t => L.orientar(L.interpretar(t), j);
  assert.deepEqual(o('2-1'), { c: 2, f: 1 });
  assert.deepEqual(o('sporting 2-1'), { c: 1, f: 2 });
  assert.deepEqual(o('Sporting 0 - 3 Benfica'), { c: 3, f: 0 });
  assert.equal(o('porto 2-0'), null);
});
test('pontos dos palpites', () => {
  const j = jogo('1929-2250', 2, 1);
  assert.deepEqual([{ c: 2, f: 1 }, { c: 1, f: 0 }, { c: 1, f: 1 }].map(p => L.pontosPalpite(p, j)), [3, 1, 0]);
  assert.equal(L.ligaPalpites({ [j.id]: { a: { nome: 'A', c: 2, f: 1 } } }, { [j.id]: { ...j, estado: 'vivo' } }).length, 0);
});
test('confronto direto só conta depois dos dois jogos', () => {
  const cal = [['1929-2250', '437-2994'], ['2250-1929', '2994-437']];
  const m = {}; const por = (id, a, b) => m[id] = jogo(id, a, b);
  por('1929-2250', 1, 0); por('437-2994', 5, 0);
  assert.equal(L.classificacao(cal, m, 1)[0].id, '437');
  por('2250-1929', 3, 0);
  assert.ok(L.classificacao(cal, m, 2).findIndex(r => r.id === '2250') < L.classificacao(cal, m, 2).findIndex(r => r.id === '1929'));
});
test('um resultado final não é apagado por uma leitura atrasada', () => {
  const m = { '1929-2250': jogo('1929-2250', 2, 1) };
  L.juntar(m, [jogo('1929-2250', 0, 0, 'porjogar')]);
  assert.equal(m['1929-2250'].gc, 2);
});
test('mensagens do TikTok, formato antigo e novo', () => {
  assert.equal(traduzir('chat', { user: { uniqueId: 'x', nickname: 'X' }, comment: 'J5' }).texto, 'J5');
  assert.equal(traduzir('chat', { user: { displayId: 'x', nickname: 'X' }, content: 'J5' }).texto, 'J5');
  assert.equal(traduzir('gosto', { user: { displayId: 'x' }, count: 15 }).n, 15);
  assert.equal(traduzir('presente', { user: { displayId: 'x' }, gift: { type: 1 }, repeatEnd: 0 }), null);
  assert.equal(traduzir('chat', { content: 'J5' }), null);
});
