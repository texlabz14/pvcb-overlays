# teexj.raw (antes Revela)

App pessoal para Windows: importar fotos do cartão, escolher as melhores e ver estatísticas.
Pensada para Canon (CR3/CR2) e Lightroom Classic.

## Instalar

1. No GitHub, abre **Releases** › **teexj.raw (última versão)** e descarrega o `teexj.raw_..._x64-setup.exe`.
   (Também está em **Actions** › última execução › *teexj.raw-instalador-Windows*.)
2. Abre o instalador. Como a app não está assinada, o Windows mostra “O Windows protegeu o PC”:
   carrega em **Mais informações** › **Executar mesmo assim**. Só acontece na instalação.

## Como se usa

1. Insere o cartão: o teexj.raw deteta-o (procura a pasta `DCIM`) e mostra **Abrir cartão**.
   Também podes abrir qualquer pasta com **Abrir pasta…**.
2. Escolhe as fotos:
   - `1`–`5` estrelas, `0` limpar, `P` escolher, `X` rejeitar, `←` `→` navegar
   - `Espaço` vê a foto em tamanho real, `Ctrl+Z` desfaz
   - As rajadas aparecem agrupadas por **Momento**; **Comparar** mostra até 4 lado a lado,
     clicar amplia todas no mesmo ponto e `1`–`4` fica só com essa
   - **Tremida?** marca as fotos com nitidez muito abaixo das outras da sessão
3. **Importar**: copia (ou move) para `PastaDasFotos\Ano\DD-MM-AAAA\`, escreve um `.xmp`
   ao lado de cada RAW com as estrelas e, se quiseres, ejeta o cartão.
   Se a foto já existir no destino com o mesmo tamanho, não é copiada outra vez.
4. No **Lightroom Classic**: Importar › **Adicionar** a partir dessa pasta. As estrelas,
   as rejeitadas e a etiqueta de cor das escolhidas vêm nos `.xmp`.

## Como no Photo Mechanic

- **Teclado:** `1`–`5` estrelas, `0` limpar, `6`–`9` cor (vermelho, amarelo, verde, azul, como no Lightroom), `T` ou `P` escolher, `X` rejeitar, `Espaço` ecrã inteiro, `Z` 100%, `+`/`−` tamanho das miniaturas, `Ctrl+Z` desfazer.
- **Filtros:** escolhidas, sem nota, rejeitadas, nota mínima e cor.
- **Legendas:** cada foto pode ter a sua; "Pôr esta legenda nas escolhidas" copia-a.
- **Janela de importação:** destino, cópia de segurança noutro disco, pastas e nomes com variáveis (`{aaaa}`, `{mm}`, `{dd}`, `{evento}`, `{seq}`, `{original}`, `{camara}`, `{cidade}`…) e metadados IPTC (autor, copyright, local, cidade, país, palavras-chave, título, legenda).
- Tudo vai para o `.xmp` de cada RAW, e o Lightroom Classic lê-o ao importar. Em Definições escolhes se o teu Lightroom usa os nomes das cores em português ou em inglês.

## Escolher no iPhone, fora de casa

O PC fica em casa ligado, com o teexj.raw aberto. As fotos chegam sozinhas a uma **pasta de chegada**
e escolhes no iPhone, onde estiveres.

1. **As fotos chegam ao PC** (escolhe uma forma e aponta-a para a mesma pasta):
   - Canon R7 › Wi-Fi › image.canon (pelo hotspot do iPhone) e, no PC, o *Image Transfer Utility 2*
     da Canon a descarregar para a pasta de chegada; ou
   - no iPhone (Camera Connect ou leitor de cartões) guardas na pasta “teexj.raw” do iCloud Drive ou
     do OneDrive, que o PC sincroniza.
2. No teexj.raw do PC, em **Definições › Escolher no iPhone**: escolhe a pasta de chegada, liga
   “Deixar o iPhone ligar-se” e (aconselhado) “Não deixar o PC adormecer”. Aparece um PIN e os endereços.
3. Instala o **Tailscale** (grátis) no PC e no iPhone, com a mesma conta. Sem ele, só funciona na rede de casa.
4. No iPhone, abre no Safari `http://NOMEDOPC:8737` (ou o endereço 100.x que o teexj.raw mostra), põe o PIN
   e faz Partilhar › Adicionar ao ecrã principal.
5. Escolhe: toca numa foto, desliza para a seguinte, toca para ampliar; estrelas, Escolher, Rejeitar;
   **Comparar** num momento e **Só esta**. Tudo fica gravado no PC na hora.
6. **Importar** no iPhone pede ao PC para importar as escolhidas (com as definições do PC). Também podes
   importar no PC: o botão **Pasta de chegada** em *Importar e escolher* abre as mesmas fotos e marcas.

Segurança: a página só responde à rede de casa e ao Tailscale, e pede o PIN (5 tentativas erradas
bloqueiam 5 minutos). “Novo PIN” nas Definições muda-o.

As definições e as estatísticas ficam em `%APPDATA%\pt.pessoal.revela\`.
As pré-visualizações ficam em `%LOCALAPPDATA%\pt.pessoal.revela\` e podem ser apagadas à vontade.

### Mandar fotos do terreno para o PC

A R7 não tem FTP. Em vez disso: a câmara passa as fotos para o iPhone (Camera Connect, envio automático) e, na página do teexj.raw no iPhone, o botão **Enviar** manda-as para a pasta de chegada do PC, pelo Tailscale. O envio vai aos pedaços de 4 MB: se a rede cair, continua onde parou. Se o Safari fechar a página, escolhe as mesmas fotos outra vez e ele só manda o que falta. Mantém o ecrã ligado enquanto envia.

### Imagem para o Instagram (PC e iPhone)

Três modelos: **Cinema** (foto a toda a altura), **Moldura** (foto num cartão sobre a própria foto desfocada) e **Visor** (cantos de visor e dados da câmara). Formato Story 9:16 ou Post 4:5. Podes mudar o título e pôr a tua assinatura (@). O teu logótipo (PNG com fundo transparente fica melhor) escolhe-se no PC ou no iPhone e fica guardado no PC para os dois. A cor de destaque vem da própria foto.

### No iPhone também há

Estrelas, cores, escolher, rejeitar, legendas (uma foto ou todas as escolhidas), filtros por nota e cor, e o nome do evento ao importar. O PC importa com os nomes, as pastas, a cópia de segurança e os metadados IPTC que definiste lá.

## Para programar

- `src/index.html`: o ecrã (HTML, CSS e JavaScript, sem compilação)
- `src-tauri/src/raw.rs`: leitura dos RAW (pré-visualizações, EXIF, nitidez, XMP)
- `src-tauri/src/main.rs`: comandos da app (cartão, importar, ejetar, guardar)

Compilar no Windows: instala [Rust](https://rustup.rs) e Node.js e corre
`npx @tauri-apps/cli@2 build` dentro de `revela-app`. O GitHub faz isto sozinho a cada push
(ver `.github/workflows/revela-windows.yml`).
