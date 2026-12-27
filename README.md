# InkGames

Plataforma web de party games presenciais. Cada pessoa joga pelo celular; a TV ou o PC pode abrir a tela compartilhada. Não há contas de usuário. O servidor é a autoridade do estado da partida, e informação secreta de um jogador nunca vai para a tela pública.


## Arquitetura

Um único processo Rust serve o site Leptos, a API HTTP e o WebSocket. Salas, jogadores, papel de host e andamento da partida ficam em SQLite no disco local. Não há escala horizontal: um processo, um arquivo SQLite.

O **core centraliza** o que todo jogo precisa:

- homepage e lista de jogos registrados
- criar sala, entrar por código, apelido, lobby e host
- fases genéricas: lobby, partida, resultados, sala fechada
- ações de plataforma (`platform:nickname`, `platform:start`, `platform:end`, `platform:restart`, `platform:close`)
- WebSocket da tela do jogador (`/ws/player`) e da tela compartilhada (`/ws/screen`)
- persistência, reconexão e visão pública sem segredos
- casco visual: cabeçalho, CSS e layout comuns em `crates/party-app`

Cada jogo é um **módulo de extensão**. O módulo traz regras, estado da partida e telas próprias. Ele não depende de outro jogo e não coloca `if` de jogo dentro de `party-core`.

```
crates/party-types     tipos compartilhados (GameInfo, views, fases)
crates/party-core      Platform, SQLite, GameRegistry, trait GameModule
crates/party-app       Leptos + Axum, registro dos módulos, UI comum
crates/<jogo>          crate do módulo (quando o jogo existir)
```

Nesta branch o núcleo ainda não registra nenhum jogo. A homepage fica vazia até um módulo ser ligado em `crates/party-app/src/register.rs`.

### Contrato do módulo

O backend do jogo implementa `GameModule` em `party-core`:

- `info()` — `id`, nome, `path`, mínimo e máximo de jogadores
- `start(players)` — estado inicial da partida (JSON)
- `handle_action(...)` — ações do jogo; use `consume_once` para recusar repetição
- `public_state` — o que todos podem ver, inclusive a TV
- `player_state` — o que só aquele jogador vê
- `available_actions` — botões daquele jogador naquela fase
- `results` — payload da tela final

O core chama o módulo. A homepage lista o que o `GameRegistry` devolve. A rota do jogo é `/jogo/{path}`; a sala do jogador é `/sala/{code}`; a TV é `/sala/{code}/tela`.

`party-core` só entra no binário SSR. O WASM do navegador não pode depender dele.

### Front

O CSS único está em `crates/party-app/style/main.css`. Telas novas devem reutilizar as classes do core (`panel`, `actions`, botões, listas) em vez de criar um tema paralelo. Assets estáticos ficam em `crates/party-app/public`.

A UI específica do jogo entra em `party-app` e é escolhida pelo `id`/`path` registrado. O núcleo continua dono da sala, do lobby e da tela compartilhada genérica.

## Branches

Não existe `master`. O fluxo local é:

| Branch | Papel |
| --- | --- |
| `main` | ponto inicial do repositório |
| `nucleo-plataforma-party-games` | core da plataforma |
| `modulo-<jogo>` | um módulo de jogo, criado a partir do núcleo |
| `dev` | branch de testes: merge do núcleo e dos módulos |

Regras práticas:

1. Mudança de plataforma (sala, WS, SQLite, casco visual, contrato `GameModule`) vai na branch do núcleo.
2. Jogo novo ganha branch `modulo-<nome>` a partir de `nucleo-plataforma-party-games`.
3. Se o jogo precisar de um gancho genérico que ainda não existe no core (por exemplo configuração de lobby), acrescente o gancho sem ramificar `party-core` por nome de jogo.
4. Para testar o conjunto, faça merge do núcleo e das branches de módulo em `dev`. Não desenvolva direto em `dev` nem em `main`.
5. Commit e push só quando forem pedidos.

O primeiro módulo vive em `modulo-amigos-de-merda` (nome de exibição **Sócios de merda**; id e rota continuam `amigos-de-merda`).

## Como criar um módulo novo

1. Atualize o núcleo e crie a branch do jogo:

```bash
git checkout nucleo-plataforma-party-games
git checkout -b modulo-nome-do-jogo
```

2. Crie o crate `crates/nome-do-jogo` e inclua-o em `Cargo.toml` do workspace.

3. Implemente `GameModule`. Guarde no JSON da partida só o que o servidor precisa. Em `public_state`, omita papéis, votos e qualquer dado privado. Em `player_state`, devolva só o necessário para aquele `player_id`.

4. Dependência em `crates/party-app/Cargo.toml`: o crate do jogo no target WASM com `default-features = false`; no feature `ssr`, ligue o que for só de servidor.

5. Registre o jogo em `crates/party-app/src/register.rs`:
   - `game_modules()` no SSR, com `GameRegistry::register`
   - `game_uis()` no frontend, com `id` e `path`

6. Acrescente a UI do celular e, se houver, a da tela compartilhada em `party-app`. Use as classes CSS do core. Ações do jogador passam por `submit_player_action`. Payload JSON vazio (`{}`) precisa de codec JSON na server function; o encoding padrão de formulário descarta objeto vazio.

7. Escreva testes do motor e do fluxo com `Platform` + SQLite temporário. Rode `cargo test --workspace` e `cargo leptos build`.

8. Faça merge da branch do núcleo (se mudou) e da branch do módulo em `dev` para o teste integrado.

Checklist rápido:

- `party-core` sem `if` do jogo novo
- visão pública sem segredo
- módulo registrado só em `register.rs` (além das dependências Cargo)
- UI reutiliza o CSS do core
- testes e build passando

## Como rodar

Pré-requisitos: Rust (o repo fixa o canal em `rust-toolchain.toml`, com target `wasm32-unknown-unknown`) e `cargo-leptos`.

```bash
cargo install cargo-leptos --locked
```

Se a instalação parecer parada no último crate, o `rustc` ainda pode estar linkando com LTO. Nesta branch o `cargo-leptos` 0.3.13 já basta.

Use o `target` do repositório. O target padrão em `/tmp` pode estourar cota de disco:

```bash
export CARGO_TARGET_DIR="$PWD/target"
```

Testes, na raiz:

```bash
cargo test --workspace
```

Build e servidor de desenvolvimento, a partir de `crates/party-app` (o `cargo leptos` desta versão não aceita `--manifest-path`):

```bash
cd crates/party-app
cargo leptos watch
```

O app sobe em [http://127.0.0.1:3000](http://127.0.0.1:3000). Saúde: `GET /healthz`.

Variáveis úteis:

| Variável | Padrão | Uso |
| --- | --- | --- |
| `DATABASE_PATH` | `data/party.sqlite` | arquivo SQLite |
| `PORT` | (usa `site-addr`) | em deploy, escuta em `0.0.0.0` |
| `LEPTOS_SITE_ROOT` | `target/site` | assets gerados, se rodar o binário direto |

Crie `data/` se for usar o caminho padrão. SQLite, WAL e `target/` estão no `.gitignore`.

Nesta branch a lista de jogos vem vazia até existir um módulo registrado. Para jogar o primeiro módulo, use `dev` depois do merge, ou a branch `modulo-amigos-de-merda`.

## Stack

- Rust 1.99
- Leptos 0.8 + Axum 0.8 + cargo-leptos
- WebSocket para atualização em tempo real
- SQLite (`rusqlite`, WAL) no disco local
- um artefato de deploy (site, API e WS no mesmo processo)
