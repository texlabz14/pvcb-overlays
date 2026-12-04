# Revela

App pessoal para Windows: importar fotos do cartão, escolher as melhores e ver estatísticas.
Pensada para Canon (CR3/CR2) e Lightroom Classic.

## Instalar

1. No GitHub, abre **Releases** › **Revela (última versão)** e descarrega o `Revela_..._x64-setup.exe`.
   (Também está em **Actions** › última execução › *Revela-instalador-Windows*.)
2. Abre o instalador. Como a app não está assinada, o Windows mostra “O Windows protegeu o PC”:
   carrega em **Mais informações** › **Executar mesmo assim**. Só acontece na instalação.

## Como se usa

1. Insere o cartão: o Revela deteta-o (procura a pasta `DCIM`) e mostra **Abrir cartão**.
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

As definições e as estatísticas ficam em `%APPDATA%\pt.pessoal.revela\`.
As pré-visualizações ficam em `%LOCALAPPDATA%\pt.pessoal.revela\` e podem ser apagadas à vontade.

## Para programar

- `src/index.html`: o ecrã (HTML, CSS e JavaScript, sem compilação)
- `src-tauri/src/raw.rs`: leitura dos RAW (pré-visualizações, EXIF, nitidez, XMP)
- `src-tauri/src/main.rs`: comandos da app (cartão, importar, ejetar, guardar)

Compilar no Windows: instala [Rust](https://rustup.rs) e Node.js e corre
`npx @tauri-apps/cli@2 build` dentro de `revela-app`. O GitHub faz isto sozinho a cada push
(ver `.github/workflows/revela-windows.yml`).
