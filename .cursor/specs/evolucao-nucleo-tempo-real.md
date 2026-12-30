# Evolução do núcleo — atomicidade, cronômetros e tempo real

## Objetivo

Preparar `party-core` para módulos com submissões e votações simultâneas e fases temporizadas, sem codificar regras do Resenha ou do Infiltrado no núcleo. Manter o comportamento de Sócios de Merda (fases sem cronômetro) e compatibilidade com bancos existentes.

## Critérios de aceite

- Uma mutação da sala é uma transação SQLite `IMMEDIATE`: validação, leitura do estado, consumo da confirmação, escrita do estado, persistência do módulo e geração das projeções. Qualquer erro faz rollback antes da publicação. Leituras de snapshots também usam uma transação consistente.
- Ações simultâneas na mesma sala não perdem votos/respostas; o mesmo vale para conexões distintas ao SQLite. Ações recusadas não consomem uma confirmação nem incrementam a revisão.
- O módulo fornece configuração padrão e pode validar configurações antes de o núcleo gravá-las; o núcleo não conhece o formato específico dos parâmetros de cada jogo.
- Cada fase temporizada tem um identificador opaco e prazo absoluto Unix em milissegundos persistidos na sala. Ações dentro da mesma fase não prolongam o prazo. Transições criam um identificador e prazo novos; finalizar/fechar limpa o prazo. Módulos sem timer não necessitam enviar o identificador.
- O servidor recusa ações vencidas ou de uma fase anterior, inclusive quando a fase seguinte aceita a mesma ação. Identificadores de confirmação de módulos temporizados são escopados automaticamente à fase.
- O worker da aplicação busca prazos expirados e avança cada sala em uma transação independente; não depende de WebSocket ou interação de jogador. Em reinício do processo, recupera os prazos do SQLite. Se um módulo falhar, sua transação é revertida e as outras salas continuam avançando.
- Publicações contêm revisão monotônica persistida. O Hub entrega apenas o estado mais recente via `watch`, sem reverter a interface quando publicação ou resposta HTTP antiga chega depois da nova. A inscrição seguida de leitura fecha a lacuna da captura inicial.
- Duas conexões com o mesmo token contam como um jogador; fechar a antiga não desconecta a nova. Ao fechar a última, atualizar presença. Sessões e progresso persistem na reconexão.
- Migrações SQLite preservam salas existentes e adicionam colunas e índice de prazos. Testes cobrem rollback, concorrência, migração, prazo, finalização e reabertura, ordenação de publicações e presença. O jogo existente permanece operacional.

## Contrato para módulos

- `GameModule::default_settings() -> Value`: objeto de parâmetros padrão, persistido ao criar sala e mesclado superficialmente com os parâmetros fornecidos ao salvar/iniciar/reiniciar. `GameModule::validate_settings(&Value)`: opcional; retornar erro caso os parâmetros não sejam válidos. O núcleo valida o objeto efetivo.
- `GameModule::phase_timer(&Value) -> Option<PhaseTimer>`: retornar `None` em fases sem prazo. Em fases com prazo, retornar chave estável da fase (por exemplo `round:3:vote`) e duração positiva em milissegundos. A chave deve mudar em cada transição, mesmo quando a mesma categoria de fase se repete em outra rodada.
- `GameModule::on_timeout(TimeoutContext)`: opcional para jogos sem cronômetro; para jogos temporizados, finalizar a partida ou avançar para outra chave de fase/uma fase sem prazo. Não retornar `Continue` mantendo a fase vencida. Um prazo novo inicia quando a transição é processada, não retroativamente a partir do prazo anterior.
- `StartContext`, `GameActionContext`, `TimeoutContext` e `MatchEndContext` expõem a conexão SQLite da transação do núcleo. Os módulos devem usar essa conexão para leituras e escritas de dados ligados à partida. Não abrir uma transação de escrita separada ou fazer efeitos externos não reversíveis nesses hooks. O hook `on_match_end` recebe `MatchEndContext`.
- `PublicView.timer`: `None` ou `{ id, deadline_at_ms }`; `PublicView.server_now_ms`: referência de tempo do servidor para exibição; `PublicView.revision`: versão persistida do snapshot. A chave interna do módulo não é enviada ao cliente.
- Na chamada existente `submit_player_action`, ações de jogo temporizadas incluem `"_phase_id": public.timer.id` no payload JSON. Ações gerais da plataforma e de jogos sem cronômetro continuam com o contrato anterior. O núcleo verifica o identificador e o prazo antes de chamar o módulo. O módulo permanece responsável pela autorização e validade do conteúdo da ação e pela projeção pública/privada.
- `Platform::advance_due()` é chamado pelo worker com intervalo de 250 ms, usando um `spawn_blocking` para não bloquear o executor assíncrono durante o acesso ao SQLite. A precisão de aceitação de uma ação vem do prazo persistido (não do intervalo de polling). Testes podem injetar um relógio determinístico com `Platform::open_with_clock`.

## Fora do escopo

- Implementação das regras, telas e banco de conteúdo do Resenha/Infiltrado.
- Cronômetro visual de cada jogo: o núcleo já fornece a referência temporal; os módulos definirão sua exibição.
- Reconexão automática com retentativas no navegador após perda de rede; a reconexão por nova conexão/reabertura preserva o estado, e o servidor evita a corrida de presença entre sockets. Implementar a política de retentativas no cliente em tarefa posterior caso necessário.
- Configuração de acesso à rede local, deploy, autenticação externa ou múltiplas instâncias do servidor. O deploy permanece de processo único, com SQLite local.
