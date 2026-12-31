# Módulo Resenha — especificação funcional

## Objetivo

Jogo original de criatividade e humor integrado ao InkGames. Todos respondem simultaneamente à mesma pergunta e votam na resposta favorita. A partida alterna rodadas convencionais com o evento colaborativo **Porque...**, sorteado por sacola sem reposição. Reutilizar o núcleo de salas, lobby, host, sessões, SQLite, WebSocket e o tema existente, sem dependência do módulo Sócios de Merda.

Esta especificação detalha as decisões do Resenha e prevalece, para este módulo, sobre os itens em aberto da especificação funcional geral.

## Configuração do lobby

O host joga como os demais. Mínimo de 3 e máximo de 16 jogadores, como Sócios de Merda. Todos precisam de apelido confirmado para iniciar. Os parâmetros ficam no estado da sala e são validados no servidor; valores ausentes recebem os padrões. O lobby deve funcionar sem o host precisar editar qualquer configuração. Exibir configurações avançadas de forma recolhível e permitir restaurar os padrões.

| Parâmetro | Padrão proposto | Limites propostos |
| --- | --- | --- |
| Rodadas totais | 10 | 5–50 |
| Tempo de resposta — pergunta curta | 60 s | 15–180 s |
| Tempo de resposta — pergunta longa | 80 s | 15–240 s |
| Tempo de votação | 50 s | 15–120 s |
| Tempo de cada etapa de escrita do Porque... | 60 s | 15–180 s |
| Tempo de revelação | 5 s | 3–30 s |
| Limite de caracteres por parte/resposta | 300 | 50–500 |
| Proporção de eventos especiais | 25% | 0–50% |
| Multiplicador de pontuação especial | 1,20 | 1,00–2,00 |
| Pontos por voto válido | 1,00 | 0,10–10,00 |
| Peso da preferência proporcional | 1,00 | 0,00–5,00 |
| Limite de preferência para bônus | 75% | 50–100% |
| Valor do bônus de preferência | 1,00 | 0,00–10,00 |
| Mínimo de votos elegíveis para bônus | 3 | 1–14 |

O tempo de pergunta longa não pode ser inferior ao da curta. Configurações são alteráveis apenas no lobby, não durante uma partida. Mostrar estimativa máxima de duração no lobby conforme a quantidade de rodadas convencionais e especiais. O catálogo de perguntas foi aprovado pelo usuário e fica separado das regras do jogo.

## Sacola de eventos especiais

- Para N rodadas, montar N entradas: K especiais e N−K convencionais. Se a proporção for maior que zero e houver pelo menos 4 jogadores, K = max(1, floor(N × proporção)), limitado a N. Se a proporção for zero ou houver apenas 3 jogadores, K = 0.
- Embaralhar a sacola uma única vez no início da partida e consumir uma entrada por rodada, sem reposição. Persistir o restante da sacola, sem expô-lo ao cliente.
- Com 5 rodadas e 25%, existe exatamente 1 evento especial; com 10, 2; com 12, 3. A proporção efetiva pode diferir da configurada devido ao arredondamento inteiro. Mostrar a quantidade efetiva no lobby.
- O evento só é anunciado quando a rodada começa. Não há sorteio independente por rodada e não há restrição adicional de adjacência; eventos consecutivos são possíveis.

## Rodada convencional

1. Sortear uma pergunta ainda não utilizada na sala. Todos recebem a mesma pergunta, com classificação curta ou longa que determina o cronômetro.
2. Todos escrevem simultaneamente uma única resposta privada, não vazia, respeitando o limite de caracteres. Durante a edição, o navegador sincroniza rascunhos com o servidor. Confirmar uma única vez, sem editar depois. Se o jogador não confirmar, o último rascunho recebido antes do prazo é submetido automaticamente, mesmo que a frase esteja incompleta. Rascunho vazio ou ausência de rascunho fica registrada como não respondida e não concorre. Pular descarta o rascunho.
3. A fase termina quando todos os participantes responderem/pularem ou quando o cronômetro expirar. O host não pode encerrar a fase antecipadamente.
4. Se houver menos de duas respostas válidas, encerrar a rodada sem pontuação, mostrar o motivo e avançar normalmente.
5. Apresentar todas as respostas válidas em ordem embaralhada, anônimas, na TV e nos celulares. Há uma única votação coletiva, com uma janela de tempo para toda a rodada, independentemente do número de jogadores. Não há duelos sequenciais nem pareamento convencional.
6. Cada jogador pode votar em uma resposta que não seja a sua. Quem não respondeu pode votar. A UI não deve mostrar a autoria, escolhas de terceiros ou contagens enquanto a votação estiver aberta.
7. A votação finaliza quando todos os eleitores elegíveis votarem/pularem ou quando o cronômetro expirar. Sem edição de voto; ausência é abstenção. Quem não tiver resposta elegível não bloqueia a fase.
8. Revelar autores, respostas, totais agregados de votos, pontuação daquela rodada e placar acumulado; nunca revelar a identidade de quem votou em cada resposta. Após o tempo de revelação, avançar automaticamente à próxima rodada ou ao resultado final.

## Evento especial Porque...

1. Atribuir duas palavras originais a cada jogador. As palavras são privadas na fase de escrita. Cada jogador escreve o início de uma frase que utiliza ambas as palavras. O sistema acrescenta automaticamente o conector `porque...` na interface e na composição da frase; não é necessário digitá-lo. O servidor valida uso das palavras e o limite de caracteres.
2. Todos escrevem simultaneamente, com confirmação única. Após todas as ações válidas ou o prazo, criar uma redistribuição circular aleatória dos jogadores: embaralhar seus IDs e enviar exclusivamente as duas palavras originais de cada início ao próximo jogador do círculo. Nunca enviar a frase inicial, fragmentos ou identidade do autor. Nenhum jogador recebe as próprias palavras atribuídas à sua frase, independentemente de o número de participantes ser par ou ímpar.
3. Cada jogador escreve uma continuação que deve fazer sentido após `porque`, com a mesma duração e limite de caracteres configuráveis. Todos participam das duas etapas simultâneas; não há jogador extra nem perda de direito a pontuar.
4. Ao final, concatenar início + ` porque ` + continuação, normalizando o conector para não duplicá-lo. Se faltar uma das partes, a colaboração fica incompleta e não concorre. Com menos de duas colaborações completas, a rodada termina sem pontuação.
5. Exibir todas as frases completas, em ordem anônima embaralhada, e iniciar votação coletiva. Cada jogador pode votar em uma frase de que não participou nem como autor inicial nem como autor da continuação. Quem não tiver alternativa elegível não bloqueia a fase. Com nove jogadores e todas as respostas completas, existem nove frases e sete opções elegíveis por jogador.
6. Revelar os dois autores de cada frase, votos agregados e placar, sem revelar quem votou em quem. Calcular a pontuação da frase com o mesmo método convencional, multiplicar por 1,20 (configurável) e dividir igualmente entre os dois autores. Cada jogador pode receber pontos pelas suas duas colaborações.

## Pontuação

Proposta detalhada, parametrizável no lobby:

- V = votos válidos recebidos pela resposta/frase.
- E = quantidade de eleitores elegíveis para aquela resposta/frase que efetivamente votaram na rodada; excluir seus próprios autores e abstenções. A preferência P = V/E quando E > 0, caso contrário P = 0. Este denominador mede apoio entre quem podia votar nela, evitando reduzir a preferência por causa da proibição de autovoto. Não é a porcentagem do total global de votos.
- Base = V × pontos_por_voto + P × peso_proporcional.
- Bônus = valor configurado se P >= limite de preferência (padrão 75%) e E >= mínimo de eleitores válidos para bônus (padrão 3); caso contrário, zero. Sem votos recebidos, pontuação zero.
- Pontuação convencional = Base + Bônus.
- Pontuação de cada autor do Porque... = (Base + Bônus) × multiplicador_especial / 2.

Exemplo: 6 votos de 8 eleitores elegíveis que votaram, com padrões: 6 + 0,75 + 1 = 7,75 pontos convencionais. Para uma frase especial com os mesmos dados: 9,30 pontos totais, 4,65 para cada autor.

Usar aritmética decimal de precisão fixa/determinística, com pelo menos quatro casas decimais na pontuação acumulada; apresentar duas casas normalmente (exibir mais quando valores distintos parecerem empatados). Arredondamentos não podem depender da ordem de recebimento dos votos. A pontuação só é aplicada uma vez ao concluir a votação. Empate na primeira posição mantém todos os vencedores empatados; não há desempate.

## Cronômetros, reconexão e encerramento

- O servidor é a autoridade do prazo, com fim da fase persistido; o celular e a TV exibem a contagem a partir desse prazo. Não confiar no cronômetro do navegador para aceitar ações ou avançar fases.
- As três fases de escrita aceitam `resenha:draft` com texto e sequência crescente enquanto estiverem abertas. O rascunho é privado, persistido na transação da partida e recuperável após reconexão. Não consome a confirmação final nem conta como participação concluída. Uma sequência antiga não pode substituir uma nova. No vencimento, o servidor promove os rascunhos válidos dos jogadores que ainda não confirmaram/pularam. Não aceitar alterações após o prazo. Na abertura do Porque..., continuam obrigatórias as duas palavras; um rascunho incompleto que as contém concorre.
- Transições automáticas por prazo acontecem mesmo sem qualquer requisição ou jogador conectado. Em reinício do servidor, retomar o estado persistido e processar prazos expirados sem duplicar pontuação ou consumir a sacola duas vezes.
- Rejeitar ações repetidas, atrasadas, fora de fase, respostas inválidas e votos em colaboração própria. Serializar/atomizar as alterações de estado concorrentes na sala para impedir perda de respostas, votos e transições.
- Desconexão temporária preserva sessão, resposta, voto e progresso. A contagem não pausa. Ao reconectar, o jogador recebe a projeção privada atual, podendo agir se a fase e o prazo ainda permitirem.
- O host não pode antecipar nenhuma fase do jogo; pode encerrar a partida/sala pelas ações gerais da plataforma. Se encerrada durante fase ainda não pontuada, descartar a rodada aberta, mantendo o placar já consolidado. Abandono permanente do host segue a política geral do núcleo, sem nova regra neste módulo.
- Resultado final mostra classificação, pontuação acumulada, todos os vencedores empatados e ações de nova partida/encerrar sala conforme o núcleo.

## Conteúdo e privacidade

- As perguntas precisam carregar ao menos um identificador, texto e classificação curta/longa; pares de palavras devem ter identidade e texto. Usar as 100 perguntas aprovadas pelo usuário, com IDs estáveis, sem gerar variações automáticas. O gerenciamento de conteúdo no SQLite e a curadoria dos pares de palavras podem ser especificados posteriormente.
- Payload público só inclui dados autorizados na fase atual; respostas, palavras, autoria, voto individual e estado futuro da sacola permanecem privados até o momento previsto. Cada cliente recebe apenas as informações necessárias para sua ação.
- Celulares e TV integram-se ao casco visual InkGames. A TV é opcional; o celular permite jogar, votar, acompanhar a revelação e o placar.

## Critérios de aceite e implementação

- Crate independente `crates/resenha` registrado na plataforma com backend `GameModule` e telas Leptos próprias; reutilizar o núcleo e a configuração de lobby. Alterações no core somente para extensões genéricas, em especial cronômetros persistidos e atomicidade de ações; sem condicionais específicas do Resenha em `party-core`.
- Testes de motor e integração cobrem sacola (quantidade efetiva, sorteio sem reposição, persistência), limites e validação dos parâmetros, distribuição circular sem autocolaboração com número par/ímpar, respostas vazias ou ausentes, votação anônima e sem autovoto, fases e deadlines, pontuação proporcional/bônus/multiplicador, empate, reconexão, concorrência e reabertura do SQLite.
- Testar o fluxo da TV e do celular com múltiplos clientes; nenhuma informação privada pode aparecer nas projeções indevidas. Verificar build e testes dos módulos existentes para evitar regressão.
- Fora do escopo desta especificação: banco definitivo e geração de perguntas/palavras, deploy, correção de acesso pela rede local, novos eventos especiais e mudanças nas regras de Sócios de Merda.

## Implementação inicial

- O crate `resenha` concentra configurações, motor, projeções e integração com `GameModule`. O registro da aplicação carrega, via `catalog.rs`, as 100 perguntas aprovadas (60 curtas, 40 longas) do arquivo `content/questions.tsv` e os 24 pares de palavras. O conteúdo é injetado em `Resenha::new`; não misturar curadoria com a máquina de estados.
- O histórico de perguntas efetivamente apresentadas é persistido em `resenha_room_questions` na mesma transação em que a rodada começa. As perguntas futuras e a sacola ficam no estado privado persistido da partida; não são enviadas ao navegador. Se o catálogo não tiver perguntas inéditas suficientes, a partida é recusada antes de começar.
- A unidade de pontuação é um milionésimo de ponto (`SCORE_SCALE = 1_000_000`). O servidor calcula e arredonda cada parcela usando divisão inteira determinística; a interface apresenta duas casas, ou seis quando a exibição de dois valores distintos aparentaria empate.
- O lobby oferece os valores padrão e configurações avançadas recolhíveis, restauração dos padrões e estimativa máxima. Alterações devem ser salvas antes de iniciar; com os valores padrão basta iniciar.
- O celular e a TV recebem as projeções previstas, além do identificador e prazo da fase. O cronômetro visual usa a referência temporal recebida para estimar o restante; não autoriza ações nem controla transições. A reconexão por reabertura da página restaura sessão e progresso; retentativa automática de WebSocket permanece pendente.
