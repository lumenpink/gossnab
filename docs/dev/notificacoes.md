# Notificações de despacho (ntfy e Telegram)

Contrato permanente de como o Gossnab avisa falhas e marcos de
despacho. Implementado no módulo `src/notifications.rs` (ticket #85,
parte do ticketzão #77).

## Quem emite

Quem emite é o **Gossnab**, nunca o Kombinat: o `kn` é processo curto
com stdout capturada, e é o Gossnab quem observa a transição final do
dispatch no banco. Os pontos de disparo são:

- conclusão do processo `kn` em `enqueue_and_spawn_kn` (transição
  final `success`/`failed` do dispatch);
- recolhimento de órfãos pelo reaper (#81): dispatch que ficou em
  `running`/`pending` além do limiar vira `failed` e gera o evento de
  dispatch preso;
- teto de reconciliação em `convergence.rs`: quando um pacote atinge
  3 falhas de dispatch, ele sai da elegibilidade e gera **um** evento
  de falha repetida por par (app, versão);
- erro de um ciclo de reconciliação (`reconcile_forge_packages`
  devolvendo `Err`, ou o laço periódico do daemon ao recebê-lo).

## Eventos

| Evento | Quando | Notifica |
| --- | --- | --- |
| `DispatchFailed` | dispatch termina `failed` | sim, com link pro detalhe |
| `RepeatedFailure` | (app, versão) atinge 3 falhas na reconciliação | sim, uma vez por par |
| `DispatchStuck` | reaper recolhe dispatch preso além do limiar | sim |
| `ReconcileCycleError` | ciclo de reconciliação termina em erro | sim |
| `DispatchSucceeded` comum | dispatch interno termina `success` | **não** |
| `DispatchSucceeded` externo | entrega externa (kind `cd`, Pratilera/Banca) | só se habilitado na config |
| `SuccessSummary` | flush periódico com sucessos acumulados | um resumo agregado, nunca um a um |

O link de detalhe do dispatch é `{GOSSNAB_PUBLIC_URL}/api/v1/dispatches/{id}`
(quando a URL pública está configurada; sem ela, o corpo traz o id).

## Canais

Reaproveita o desenho dos canais do Esporo (`lumen/esporo`,
`src/channels/`): cada canal monta seus pedidos HTTP de forma pura
(`build_requests`) e envia através da porta `HttpPoster`; o formato de
configuração por mapa de ambiente é o mesmo. Formato comum extraído,
sem duplicar lógica divergente:

- **ntfy** (autohospedado no obione): `POST {url}/{topic}` com
  `Authorization: Bearer <token>`, `Title`, `Priority` (5 em falha,
  3 no resumo) e `Tags: gossnab,despacho`; corpo em Markdown.
- **Telegram**: `POST https://api.telegram.org/bot<token>/sendMessage`
  com JSON `{chat_id, text}` em Markdown. O token faz parte da URL por
  desenho da API do Telegram; ele chega só por configuração.

Falha de um canal **não** bloqueia o outro nem o dispatch: o
despachante coleta o resultado por canal e só registra em log.

## Regras

- **Dedup por `dispatch_id`**: o mesmo dispatch (mesmo tipo de evento)
  notifica no máximo uma vez por processo, mesmo se a transição for
  observada de novo. Falha repetida dedup por (app, versão).
- **Janela de silêncio** configurável, padrão 22h–06h no horário local
  (UTC + deslocamento configurado, sem banco de fusos no domínio puro,
  como no Esporo): o incidente é registrado na hora (log), o push fica
  retido em fila e é liberado, em ordem, ao fim da janela por um flush
  periódico do daemon.
- **Segredos só via env/config**, nunca no repo, em ticket ou em log.
  Sem canal configurado, o notificador fica desligado e nenhuma
  chamada de rede é feita.

## Configuração (ambiente)

| Variável | Significado |
| --- | --- |
| `GOSSNAB_NTFY_URL` | URL base do ntfy (ex.: a do obione) |
| `GOSSNAB_NTFY_TOPIC` | Tópico ntfy |
| `GOSSNAB_NTFY_TOKEN` | Token do ntfy (segredo) |
| `GOSSNAB_TELEGRAM_TOKEN` | Token do bot de Telegram (segredo) |
| `GOSSNAB_TELEGRAM_CHAT_ID` | Chat de destino |
| `GOSSNAB_PUBLIC_URL` | URL pública do Gossnab, base do link de detalhe |
| `GOSSNAB_NOTIFY_EXTERNAL_SUCCESS` | `true` habilita sucesso unitário de entrega externa |
| `GOSSNAB_SILENCE_START` / `GOSSNAB_SILENCE_END` | Janela de silêncio `HH:MM` (padrão `22:00`/`06:00`) |
| `GOSSNAB_UTC_OFFSET_MIN` | Deslocamento UTC em minutos (padrão `-180`) |

Canal com configuração incompleta é ignorado com aviso em log
(fail-visible, sem segredo no aviso); os demais canais seguem ativos.

## Aceite

Teste com canais fake (poster em memória): dispatch falho gera
exatamente 1 notificação por canal; sucesso comum gera 0; dentro da
janela de silêncio o push é retido e liberado ao fim dela.
