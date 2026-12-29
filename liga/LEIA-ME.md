# Liga ao vivo para o TikTok

Overlay vertical (1080x1920) com os resultados de cada jornada da Liga Portugal 2026/27, a classificação depois de cada uma e jogos com o chat.

## Pôr a funcionar (Windows)

1. Instala o [Node.js](https://nodejs.org), versão LTS (20 ou mais recente).
2. No GitHub, **Code > Download ZIP**, extrai e abre a pasta `liga`.
3. Faz duplo clique em `INICIAR.bat` e escreve o teu nome de utilizador do TikTok, sem @. Não pede palavra-passe.
4. No OBS, com a tela a 1080x1920: **Fontes > + > Navegador**, endereço `http://localhost:8080/`, largura 1080, altura 1920.
5. Abre `http://localhost:8080/painel` no browser para controlar a live.

Deixa a janela preta aberta durante a live. O chat liga-se sozinho quando entrares em direto.
Em Mac ou Linux: `npm install` e depois `npm start`.

Para ensaiar com um chat inventado: `http://localhost:8080/?demo=1`.

## O que o chat pode escrever

| Mensagem | O que faz |
|---|---|
| `J5` ou `jornada 5` | Mostra a jornada 5 e a classificação depois dela |
| `tabela` | Mostra a classificação atual |
| `benfica`, `força porto`... | Entra na guerra de adeptos: 10 pontos, mais 1 por cada 10 gostos |
| `2-1` ou `sporting 2-1` | Palpite para o próximo jogo. Exato dá 3 pontos, vencedor certo dá 1 |

Só conta a mensagem inteira, para as conversas normais não ativarem nada. Os palpites fecham à hora do jogo e cada pessoa pode mudar o seu até lá.

## Opções no endereço

- `?segundos=20`: tempo de cada ecrã (14 por omissão).
- `?camara=1`: deixa o fundo do ecrã transparente, para pores a câmara por trás. O chat do TikTok também aparece nessa zona.

Junta várias com `&`: `http://localhost:8080/?segundos=20&camara=1`.

## A saber

- Os resultados vêm do ESPN e o chat de `tiktok-live-connector`. Nenhum dos dois é uma ligação oficial e podem falhar ou mudar sem aviso. Sem resultados novos, o overlay mostra os últimos guardados e avisa.
- Um jogo adiado conta na jornada a que pertence, mesmo que se jogue meses depois.
- Em igualdade de pontos conta o confronto direto, se as equipas já fizeram todos os jogos entre si. Senão contam diferença de golos, vitórias e golos marcados.
- Adeptos e palpites ficam guardados no OBS. No painel, **Zerar guerra de adeptos** começa uma nova.
- Para outra época é preciso atualizar `calendario.js`, os meses em `index.html` e as equipas em `logica.js`.

Mudaste alguma coisa? `npm test`.
