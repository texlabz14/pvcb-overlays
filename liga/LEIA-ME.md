# Liga ao vivo para o TikTok

Dois overlays verticais (1080x1920) para lives:

- **Campeonato do chat** (`http://localhost:8080/campeonato`): começa do zero e o público marca os golos escrevendo o nome do clube.
- **Resultados reais** (`http://localhost:8080/`): jornadas e classificação da Liga Portugal 2026/27, palpites e guerra de adeptos.

## Pôr a funcionar (Windows)

1. Instala o [Node.js](https://nodejs.org), versão LTS (20 ou mais recente).
2. No GitHub, **Code > Download ZIP**, extrai e abre a pasta `liga`.
3. Faz duplo clique em `INICIAR.bat` e escreve o teu nome de utilizador do TikTok, sem @. Não pede palavra-passe.
4. No OBS, com a tela a 1080x1920: **Fontes > + > Navegador**, endereço de um dos dois modos, largura 1080, altura 1920.
5. Abre `http://localhost:8080/painel` no browser para controlar a live.

Deixa a janela preta aberta durante a live. O chat liga-se sozinho quando entrares em direto.
Em Mac ou Linux: `npm install` e depois `npm start`.

Para ensaiar com um chat inventado, junta `?demo=1` ao endereço de qualquer dos modos.

## Campeonato do chat

Os 9 jogos da jornada decorrem ao mesmo tempo durante 90 segundos. Cada mensagem com o nome de um clube é um golo. No fim vêm os resultados, a classificação e a jornada seguinte. Após 34 jornadas aparece o campeão e começa outro campeonato. Tudo demora cerca de 1 hora e 5 minutos. A cada 5 jornadas aparecem os melhores marcadores do chat.

Os golos só contam com o relógio a andar. Se fechares o OBS, o campeonato continua de onde estava. **Novo campeonato**, no painel, volta à jornada 1.

Opções no endereço, por exemplo `/campeonato?duracao=60&mensagens=3`:

- `duracao`: segundos por jornada (90 por omissão).
- `mensagens`: mensagens precisas para um golo (1 por omissão). Sobe se tiveres muita gente e os resultados ficarem enormes.
- `espera`: segundos entre golos da mesma pessoa (2 por omissão).
- `camara=1`: fundo do ecrã transparente.

## Resultados reais: o que o chat pode escrever

| Mensagem | O que faz |
|---|---|
| `J5` ou `jornada 5` | Mostra a jornada 5 e a classificação depois dela |
| `tabela` | Mostra a classificação atual |
| `benfica`, `força porto`... | Entra na guerra de adeptos: 10 pontos, mais 1 por cada 10 gostos |
| `2-1` ou `sporting 2-1` | Palpite para o próximo jogo. Exato dá 3 pontos, vencedor certo dá 1 |

Só conta a mensagem inteira, para as conversas normais não ativarem nada. Os palpites fecham à hora do jogo e cada pessoa pode mudar o seu até lá.

### Opções no endereço

- `?segundos=20`: tempo de cada ecrã (14 por omissão).
- `?camara=1`: deixa o fundo do ecrã transparente, para pores a câmara por trás. O chat do TikTok também aparece nessa zona.

Junta várias com `&`: `http://localhost:8080/?segundos=20&camara=1`.

## A saber

- Os resultados vêm do ESPN e o chat de `tiktok-live-connector`. Nenhum dos dois é uma ligação oficial e podem falhar ou mudar sem aviso. Sem resultados novos, o overlay mostra os últimos guardados e avisa.
- Um jogo adiado conta na jornada a que pertence, mesmo que se jogue meses depois.
- Em igualdade de pontos conta o confronto direto, se as equipas já fizeram todos os jogos entre si. Senão contam diferença de golos, vitórias e golos marcados.
- Adeptos e palpites ficam guardados no OBS. No painel, **Zerar adeptos** começa uma nova.
- Para outra época é preciso atualizar `calendario.js`, os meses em `index.html` e as equipas em `logica.js`.

Mudaste alguma coisa? `npm test`.
