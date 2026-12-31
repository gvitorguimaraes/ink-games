# Ajustes de usabilidade do Sócios de merda

## Objetivo

Melhorar a usabilidade do módulo Sócios de merda: código de sala curto só com letras, feedback ao confirmar apelido, placar e perguntas pontuadas recolhidos durante a partida, rolagem automática para resultados e para a carta nova, e listagem da rodada do mais votado para o menos votado.

## Critérios de aceite

- Toda sala nova é criada com código de exatamente 3 letras, sem números. O código continua sem distinguir maiúsculas de minúsculas na entrada.
- O campo de entrar na sala na landing de Sócios de merda aceita esse código de 3 letras.
- Na tela de preparação da sala (lobby), depois que o jogador confirma o apelido com sucesso, a interface mostra um snackbar ou um popup dizendo que o apelido foi confirmado.
- Se a confirmação do apelido falhar, esse feedback de sucesso não aparece; o erro continua visível como hoje.
- Durante a partida, na tela do jogador (incluindo o host jogando), a seção do placar começa recolhida e só aparece quando o jogador clica para expandir. Um novo clique recolhe de novo.
- Na mesma tela, a seção "Perguntas em que você pontuou" segue o mesmo comportamento de dropdown: começa recolhida e só aparece quando o jogador expande.
- Quando a rodada termina e os resultados da rodada aparecem, a tela do jogador rola automaticamente até a seção de resultados.
- Quando uma nova rodada começa e uma nova carta de pergunta aparece, a tela do jogador rola automaticamente até essa carta, para cima ou para baixo conforme a posição atual.
- A listagem de resultado da rodada fica em ordem decrescente de votos: o mais votado no topo e o menos votado no final. Empate mantém os empatados juntos, sem ordem extra exigida.
- Essa ordenação vale na tela do jogador e na tela compartilhada, porque as duas mostram o resultado da rodada.
- Testes unitários cobrem o comportamento desta tarefa.
- O build do projeto funciona e todos os testes passam sem erros.

## Fora do escopo

- Alterar regras de pontuação, votação, privacidade dos votos, faixa de jogadores, faixa de rodadas ou API de perguntas.
- Mudar o ranking da tela de resultados finais da partida.
- Recolher o placar na tela compartilhada ou na tela de resultados finais.
- Implementar outro jogo, commit ou push, salvo pedido explícito.
- Migrar ou reescrever salas antigas já gravadas com código de 6 caracteres.

## Observações

- Trabalho na branch `modulo-amigos-de-merda`.
- Hoje o código da sala tem 6 caracteres e usa o conjunto `ABCDEFGHJKLMNPQRSTUVWXYZ23456789`. O código novo usa só letras; pode manter a exclusão de I e O para evitar confusão visual.
- A geração do código fica no núcleo da plataforma. Nesta branch o único jogo registrado é Sócios de merda, então o código curto vale para as salas criadas aqui.
- O campo de código na landing hoje tem `maxlength="6"`; precisa acompanhar o tamanho novo.
- Entrar por link `/sala/:code` continua igual.
- O feedback de apelido vale para host e demais jogadores no lobby. Snackbar ou popup, qualquer um dos dois atende, desde que fique visível depois do sucesso.
- Os dropdowns começam fechados a cada visita da tela da partida. O divider entre a pergunta e o placar permanece.
- A rolagem automática acontece na tela do jogador. A carta some na revelação e volta só na rodada seguinte; a rolagem até a carta ocorre quando essa carta nova entra na tela.
- Hoje o resultado da rodada lista os jogadores na ordem da sala, não por votos.
- Celular continua sendo a superfície principal. Estilo novo pode acrescentar classes no CSS do app, sem tema paralelo ao casco InkGames.
