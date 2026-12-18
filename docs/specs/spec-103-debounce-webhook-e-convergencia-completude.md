# Spec 103 — Debounce de borda final no webhook de pacote e convergência com prova de completude

> Ticket: gossnab#103
> Caso real: tatupeba `0.1.0-dev.88+20261124.85d3b1f-dev.20261214.9b6c869`
> (tatupeba#29), publicado em 2026-12-14 16:09 -03, entregue à Banca
> com 2 de 6 artefatos e eternizado parcial pela convergência.

## Problema

Duas peças se combinam para eternizar uma entrega parcial à Banca:

1. **Dedup que descarta, não agrupa** (`src/lib.rs`, handler do webhook
   `package` do Forgejo): a CI sobe os arquivos do pacote em laço rápido,
   um webhook `package: created` por arquivo. O handler despacha o
   `kn delivery` no **primeiro** evento e descarta os seguintes dentro
   da janela de dedup de 15s (`app:versão:tipo`). O delivery lista o
   pacote naquele instante — lista parcial — e entrega o que viu.
2. **Convergência que aceita sucesso parcial** (`src/convergence.rs`):
   `filter_eligible_packages_to_reconcile` pula qualquer pacote que já
   tenha um dispatch com `status == "success"` para app+versão, sem
   conferir se a entrega foi completa. Como o delivery parcial termina
   com sucesso (o Kombinat grava o `catalog.json` ao fim do laço, com a
   lista parcial que viu), a reconciliação que deveria corrigir a
   entrega incompleta é quem a torna permanente.

## Correção (duas camadas)

### (a) Debounce de borda final no webhook

Novo módulo `src/package_debounce.rs`, com a lógica pura separada do
relógio do sistema para ser testável sem sleeps:

- `PendingPackageDispatch { app, version, pkg_type, channel, first_seen,
  last_seen, events }` — o pacote aguardando a janela de silêncio.
- `PackageDebouncer`:
  - `note_event(app, version, pkg_type, channel, now) -> bool` — registra
    o evento na chave `app:versão:tipo`; devolve `true` se é o primeiro
    evento da janela (pacote novo) e `false` se apenas renovou a janela
    de um pacote já pendente. Cada evento renova `last_seen`.
  - `take_due(now) -> Vec<PendingPackageDispatch>` — remove e devolve os
    pacotes cujo silêncio (`now - last_seen`) atingiu a janela
    configurada. Cada pacote sai **uma única vez**.
  - `pending_count()`.
- Janela de silêncio: padrão **15s** (a mesma ordem da antiga janela de
  dedup), configurável por `GOSSNAB_PACKAGE_DEBOUNCE_SECS` (inteiro > 0;
  valor inválido cai no padrão, sem derrubar o daemon).
- `AppState` ganha `package_debounce: RwLock<PackageDebouncer>`; o campo
  `recent_dispatches` e o dedup-descarta saem do handler.
- O handler do webhook `package` (Forgejo), depois dos filtros já
  existentes (ação suportada, artefato ignorado), apenas **registra o
  evento** no debouncer e responde 202. Nenhum dispatch nasce no handler.
- O despacho acontece em `flush_due_package_dispatches(state)` /
  `flush_due_package_dispatches_at(state, now)` (em `src/lib.rs`): para
  cada pacote vencido, executa exatamente o que o handler fazia —
  artefato de staging + `kn delivery` (generic), cascata `cargo`
  (pacotes cargo) e cascata de imagem de CI (ferramentas base). A lógica
  de despacho por pacote é extraída para `dispatch_package_now`, usada
  só pelo flush.
- O daemon (`src/server_cli.rs`) ganha uma tarefa periódica de **5s**
  chamando o flush. É timer interno, sem requisição externa: não fere o
  orçamento de carga da casa (webhook gerencia o estado, polling só
  reconcilia — aqui nem polling é, é a borda final do próprio webhook).

### (b) Convergência com prova de completude

Dispatch `success` deixa de bastar para pacotes `generic`: ele só conta
como entrega completa se o catálogo da Banca tiver **todos os arquivos
entregáveis do pacote**.

- `ForgeClient::fetch_package_files(host, owner, pkg_type, name, version)`
  — `GET /api/v1/packages/{owner}/{tipo}/{nome}/{versão}/files` (o mesmo
  endpoint que o Kombinat usa para listar o pacote), devolvendo os nomes
  dos arquivos.
- `ForgeClient::fetch_banca_catalog(url)` — busca o `catalog.json`
  público da Banca e devolve `BancaCatalogEntry { app, version,
  file_name }`, com `file_name` extraído do último segmento da `url` de
  cada entrada. URL padrão
  `https://bucket.2lp.in/downloads/catalog.json`, configurável por
  `GOSSNAB_BANCA_CATALOG_URL`.
- `convergence::deliverable_package_files(files)` — aplica a mesma regra
  de entregáveis do Kombinat (`deliver_binaries_from_gambi`): fora
  `*.apk`, `site.tar.gz`, `book.tar.gz` e `dist.tar.gz`. É essa lista
  que a completude exige no catálogo (no caso real: 6 arquivos).
- `convergence::is_delivery_complete(expected, catalog_file_names)` —
  `true` só se a lista esperada é não-vazia e **todo** arquivo esperado
  está no catálogo para aquele app+versão. Lista esperada vazia é
  `false`: sem prova, não há completude.
- `convergence::filter_eligible_packages_to_reconcile_with_completeness(
  packages, dispatches, completeness)` — mesma regra da função atual,
  exceto que `already_successful` só vale quando
  `completeness[(app, versão)] == Some(true)`. Chave ausente no mapa =
  pacote não verificado = comportamento atual (o sucesso conta). A
  função atual passa a delegar para esta com o mapa vazio, preservando
  assinatura e comportamento para os demais chamadores e testes.
- `reconcile_forge_packages` monta o mapa de completude **antes** de
  filtrar: para cada pacote `generic` não ignorado que já tenha dispatch
  `success`, busca os arquivos do pacote na forja e confere contra o
  catálogo (buscado no máximo **uma vez por ciclo**). Erro de rede numa
  verificação deixa o pacote fora do mapa (sem re-despacho por chute) e
  é registrado em `errors` do relatório. Pacotes `cargo` não passam pela
  verificação: o destino deles não é a Banca.
- O restante do comportamento fica intacto: teto de 3 **falhas** por
  app+versão, nightlies obsoletas ignoradas, purga de nightlies
  obsoletas e o evento de falha repetida do #85. Sucesso parcial
  repetido (dispatch `success` com catálogo incompleto) torna o pacote
  elegível de novo a cada ciclo — a rede de proteção é eventual (1
  ciclo/hora), e a camada (a) é quem impede o parcial de nascer.

## Testes (aceite)

Arquivo `tests/dispatch_debounce_and_completeness_test.rs`:

1. Rajada de 6 eventos do mesmo pacote no debouncer → nada vence antes
   do silêncio; vencida a janela, sai **exatamente 1** pendente com
   `events == 6`.
2. Pacotes distintos vencem separados; evento após o flush abre janela
   nova.
3. Via HTTP com estado compartilhado e banco temporário: 3 webhooks
   `package` do mesmo pacote → **zero** dispatches e pending-cd vazio;
   após `flush_due_package_dispatches_at` além da janela → exatamente
   **1** dispatch `cd` e o artefato em pending-cd.
4. Completude pura: arquivos entregáveis filtrados como no Kombinat;
   catálogo completo → `true`; faltando um arquivo → `false`; esperado
   vazio → `false`.
5. Elegibilidade com completude: `success` + catálogo incompleto →
   elegível de novo; `success` + completo → fora; `success` sem
   verificação → fora (comportamento atual); incompleto com 3 falhas →
   fora (teto preservado).

## Adendo (2026-12-18) — completude é cobertura de plataformas

A primeira versão desta camada (b), mergeada no PR #107, media a
completude por **nome de arquivo** no catálogo. A conferência do código
do Kombinat (`src/cd/banca.rs`, `BancaManifest::upsert_entry`) mostrou
que o catálogo guarda **uma entrada por (app, versão, plataforma)**: ao
entregar o binário puro e o pacote da mesma plataforma, a segunda
entrada substitui a primeira. Exigir os 6 nomes era, portanto,
insatisfatível — todo pacote multi-plataforma ficaria elegível a
re-despacho a cada ciclo, para sempre.

A prova correta é **cobertura de plataformas**: toda plataforma
coberta pelos arquivos entregáveis do pacote precisa ter entrada no
catálogo para aquele app+versão. A plataforma de cada arquivo segue a
regra do próprio Kombinat (`banca_platform_for_file`): nome com
`arm64`/`aarch64` → `linux-arm64`; `windows`, `.exe` ou `.zip` →
`windows-amd64`; demais → `linux-amd64`. As plataformas entregues vêm
do campo `platform` de cada entrada do catálogo, coletadas pela função
pura `delivered_platforms_for` (que deriva a plataforma do nome do
arquivo quando a entrada não a declara). O caso real continua
distinguível: a entrega parcial tinha 1 de 3 plataformas; a completa,
as 3. Limite assumido: dentro de uma plataforma, o catálogo não
distingue pacote de binário puro — é a prova que o catálogo oferece; a
presença dos objetos no bucket não é consultável pelo Gossnab.

## Fora de escopo

- O re-despacho operacional do tatupeba (endpoint `retry`, segmento
  admin) continua ato de quem tem acesso de escrita; a expectativa é a
  camada (b) tornar o pacote elegível e a própria convergência completar
  a entrega no ciclo seguinte ao deploy.
- Nenhuma mudança no Kombinat: o comportamento de `banca.rs` (catálogo
  ao fim do laço) é o esperado; a causa mora neste repo.
