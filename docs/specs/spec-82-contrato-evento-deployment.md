# Spec 82 — Contrato único versionado do evento de deployment Gossnab↔Kombinat

> Ticket: gossnab#82 (parte do ticketzão gossnab#77)
> Par no Kombinat: lumen/kombinat#53 (correção do cliente, frente separada).
> Este documento é a **especificação permanente** do contrato; a descrição
> operacional para quem implementa o cliente vive em
> `docs/api-and-contracts.md` §6.2, e a forma máquina-legível em
> `docs/openapi.yaml` (gerada das anotações `utoipa`, validada em teste).

## Problema

Existiam dois `DeploymentEvent` incompatíveis:

- **Gossnab** (`src/models.rs`, provedor): `artifact_id`, `app`, `version`,
  `channel`, `status`, `staging_purged`, `nodes_updated`, com
  `#[serde(deny_unknown_fields)]`.
- **Cliente legado do Kombinat** (`src/gossnab.rs` dele): `app`, `version`,
  `channel`, `target_hosts`, `status` — e a rota montada como
  `{base}/events/deployment`, **sem** o prefixo `/api/v1`.

Resultado: mesmo se chamado, o cliente legado seria rejeitado pelo
provedor (campos obrigatórios ausentes + campo desconhecido), e a rota
sem versionamento nem chega ao handler.

O módulo de contratos do Kombinat (`src/contracts/gossnab.rs` dele) já
espelha o formato do Gossnab campo a campo — evidência de que o formato
do provedor é o canônico e o cliente legado é o resíduo a corrigir.

## Decisão: o Gossnab é a fonte da verdade do formato

Contrato único, versionado pelo prefixo da rota (`/api/v1`), sem mudança
de formato na ponta do Gossnab:

- **Rota:** `POST /api/v1/events/deployment`
- **Content-Type:** `application/json`
- **Corpo (`DeploymentEvent`, todos os campos obrigatórios):**

| Campo | Tipo | Significado |
|---|---|---|
| `artifact_id` | string (UUID) | `id` do `StagingArtifact` despachado |
| `app` | string | slug do aplicativo |
| `version` | string | versão implantada |
| `channel` | string | canal (`stable`, `dev`, …) |
| `status` | string | resultado do deploy; valores canônicos `success` e `failure` |
| `staging_purged` | boolean | se o pacote de staging foi purgado do registry |
| `nodes_updated` | array de strings | nós atualizados (ex.: `["obizero"]`) |

- **Resposta de sucesso:** `200 OK`, corpo `OK` (texto). Efeito: o
  artefato sai de `GET /api/v1/artifacts/pending-cd` e o evento é
  registrado no histórico de deployments.
- **Erros (fail-fast, nada é registrado nem removido):**
  - campo desconhecido (ex.: o legado `target_hosts`), campo
    obrigatório ausente ou tipo errado → `422` com a mensagem do serde
    nomeando o problema (ex.: `unknown field \`target_hosts\``);
  - JSON sintaticamente inválido → `400`.
- **Estrito nos dois sentidos:** `additionalProperties: false` no
  OpenAPI e `deny_unknown_fields` no serde. Campo novo no contrato só
  entra mudando a versão do contrato (nova versão de rota ou revisão
  coordenada provedor+consumidor via snapshot).

### Decisões recusadas

- **Adotar o formato do cliente legado** (`target_hosts`, sem
  `artifact_id`): perderia o vínculo com o `StagingArtifact`, que é a
  chave da purga de `pending-cd`; e o módulo de contratos do Kombinat já
  usa o formato do Gossnab.
- **Enum fechado de `status` validado no provedor:** o Gossnab registra
  o resultado como fato; quem produz o valor é o Kombinat. Fechar o enum
  agora criaria rejeição nova sem evidência de necessidade — os valores
  canônicos ficam documentados (`success`/`failure`) e o campo segue
  string registrada verbatim.
- **Aceitar os dois formatos (compatibilidade):** viola a unicidade
  canônica (GOST §2.4) e o fail-fast anti-legado (§2.3); o legado é
  corrigido no cliente (kombinat#53), não acomodado no provedor.

## Entregas deste ticket (lado Gossnab)

1. `docs/openapi.yaml` gerado das anotações `utoipa` documentando a rota,
   o schema fechado do `DeploymentEvent` (com descrição por campo) e as
   respostas de erro `400`/`422`; paridade validada pelo teste de
   conformidade OpenAPI existente.
2. `docs/api-and-contracts.md` §6.2 com o contrato completo (rota, tabela
   de campos, exemplo canônico, erros, versionamento) — suficiente para
   implementar o cliente sem ler o código do Gossnab.
3. Teste de contrato cruzado (`tests/deployment_contract_test.rs`):
   - o JSON canônico literal (o que o Kombinat deve enviar) desserializa
     no `DeploymentEvent` do Gossnab e a serialização de volta é o mesmo
     conjunto de campos (ida e volta);
   - o payload legado (`target_hosts`, sem os campos do provedor) é
     rejeitado com erro explícito;
   - payload com campo desconhecido é rejeitado nomeando o campo;
   - integração: `POST` com o JSON canônico cru → `200` e o artefato sai
     de `pending-cd`; `POST` com campo desconhecido → erro explícito
     (`422`) e o artefato **permanece** em `pending-cd`.

## Fora deste ticket

- A correção do cliente do Kombinat (struct legada, rota sem `/api/v1`)
  e a atualização do snapshot `docs/external/gossnab.yaml` **no repo do
  Kombinat** são do lumen/kombinat#53. Este ticket entrega a fonte da
  qual o snapshot deriva (`docs/openapi.yaml` + esta spec + §6.2); a
  identidade entre snapshot e OpenAPI publicado se confere lá.
