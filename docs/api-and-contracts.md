# Especificação Técnica — Ticket #3
## Arquitetura, Contratos Canônicos e API do Gossnab

### 1. Escopo e Propósito
O **Gossnab** (Órgão Central de Abastecimento e Estado do Ecossistema) atua como a Fonte Única da Verdade (SSOT) para:
* **Fila Integrada de CI/CD em Tempo Real:** Consolidação de jobs e pipelines em execução através de múltiplas forjas (Gambi/Forgejo, GitHub, SourceHut).
* **Inventário de Artefatos de Staging:** Controle do ciclo de vida de binários efêmeros produzidos pela esteira de CI aguardando despacho pela CD.
* **Catálogo Central Dinâmico:** Substituto do antigo `catalog.json` estático, fornecendo metadados e versões para a Banca (`banca.2lp.in`).
* **Protocolo de Auto-Update XDG:** Endpoint de consulta para ferramentas de linha de comando (`<slug> check-update` / `<slug> update`).
* **Grafo de Cascata:** Mapeamento de dependências entre projetos upstream e downstream para orquestração de bumps pelo Kombinat.

---

### 2. Topologia de Rede e Postura de Segurança
* **Ponto Único de Ingress Público:** O Gossnab é o **único serviço do plano de controle voltado para a internet**, protegido por gateway reverso (Cloudflare Tunnel / Traefik com TLS), aceitando requisições de webhooks externos e consultas públicas da Banca.
* **Isolamento da CD (Kombinat):** O Kombinat opera estritamente na rede privada local, sem qualquer porta de escuta voltada para a internet. O Kombinat atua como cliente ativo unidirecional que consome tarefas do Gossnab via rede interna autenticada.

---

### 3. Modelo de Domínio e Entidades

```
┌─────────┐       ┌─────────────────┐       ┌───────────────────┐
│   App   │◄──────┤   PipelineRun   │◄──────┤  StagingArtifact  │
└────┬────┘       └─────────────────┘       └─────────┬─────────┘
     │                                                │
     │            ┌─────────────────┐                 │
     └───────────►│     Release     │◄────────────────┘
                  └────────┬────────┘
                           │
                  ┌────────▼────────┐
                  │   Deployment    │
                  └─────────────────┘
```

#### 3.1 `App`
Representa um projeto gerenciado no ecossistema:
* `slug`: Identificador único (ex.: `"lauda"`, `"cccp"`, `"kombinat"`).
* `name`: Nome legível de exibição.
* `description`: Descrição sumária do propósito do aplicativo.
* `primary_forge`: URL da forja canônica (ex.: `"https://gambi.2lp.in/lumen/lauda"`).
* `mirrors`: Lista de espelhos passivos (`["https://github.com/lumenpink/lauda"]`).
* `site_url`: URL da vitrine web (ex.: `"https://lauda.2lp.in"`).

#### 3.2 `PipelineRun`
Instância de execução na esteira de integração contínua:
* `run_id`: ID numérico ou hash da execução emitido pela forja.
* `forge`: Identificador da forja (`"forgejo"`, `"github"`, `"sourcehut"`).
* `app`: Slug do projeto associado.
* `commit_sha`: Hash Git SHA-1/SHA-256 de 40 caracteres do commit testado.
* `ref`: Referência Git (`"refs/heads/main"`, `"refs/tags/v1.2.0"`).
* `status`: Estado atual (`"queued"`, `"in_progress"`, `"success"`, `"failure"`).
* `started_at`: Timestamp UTC de início.
* `duration_secs`: Duração total em segundos.

#### 3.3 `StagingArtifact`
Pacote efêmero armazenado no Generic Package Registry da forja aguardando a CD:
* `id`: UUID do artefato.
* `app`: Slug do projeto.
* `version`: Versão semântica (ex.: `"1.4.0"` ou `"1.4.0-dev.1+20261108.c4d5e6f"`).
* `channel`: Canal de distribuição (`"stable"` ou `"dev"`).
* `commit_sha`: Commit associado.
* `file_name`: Nome do arquivo compilado (ex.: `"lauda-x86_64-linux.tar.gz"`).
* `sha256`: Hash SHA-256 canônico gerado hermeticamente pela CI.
* `staging_url`: URL de download no Generic Package Registry da Gambi.
* `status`: `"pending_cd"` | `"processed"` | `"purged"`.

#### 3.4 `Release`
Registro imutável consolidado após a publicação externa definitiva na Banca (Cloudflare R2):
* `app`: Slug do projeto.
* `version`: Versão SemVer 2.0.
* `channel`: `"stable"` (retém últimas 5) ou `"dev"` (retém últimas 10).
* `published_at`: Timestamp UTC de publicação.
* `assets`: Lista de artefatos com seus respectivos SHA-256 e URLs na Banca.

#### 3.5 `DeploymentEvent`
Evento de deployment notificado pelo Kombinat ao concluir uma implantação; o formato canônico completo (campos, tipos, erros e versionamento) é o do §6.2, que manda neste documento:
* `artifact_id`: UUID do `StagingArtifact` despachado.
* `app`: Slug do serviço implantado.
* `version`: Versão implantada.
* `channel`: Canal de distribuição (`"stable"`, `"dev"`).
* `status`: Resultado do deploy; valores canônicos `"success"` e `"failure"`, registrados como relatados.
* `staging_purged`: Se o pacote de staging foi purgado do registry.
* `nodes_updated`: Lista de servidores atualizados (`["obizero"]`, `["obione", "obitwo"]`).

---

### 4. Endpoints de Ingestão de Webhooks (Multi-Forja)

O Gossnab ingere eventos brutos emitidos pelas forjas em tempo real, sem que a esteira precise de passos acoplados:

#### 4.1 `POST /api/v1/webhooks/forgejo`
* **Autenticação:** Header `X-Gitea-Signature` ou `X-Forgejo-Signature` validado via HMAC-SHA256 com segredo cadastrado.
* **Eventos Processados:**
  * `workflow_job`: Atualiza estados granulares de fila (`queued`, `in_progress`, `completed`).
  * `workflow_run`: Registra a conclusão da esteira com veredito final (`success` ou `failure`).
  * `package`: Identifica a publicação de novo artefato no Generic Package Registry e cria o registro em `StagingArtifact` com status `pending_cd`.

#### 4.2 `POST /api/v1/webhooks/github`
* **Autenticação:** o `check_suite` usa o header `X-Hub-Signature-256` (HMAC-SHA256 do corpo bruto com o segredo da env `GOSSNAB_GITHUB_WEBHOOK_SECRET`). Sem segredo configurado, o `check_suite` recusa tudo (503, fail-closed); assinatura inválida recebe 401. O `ci_ready` **não** usa esse segredo: autentica com o token OIDC do GitHub Actions (§4.2.1, gossnab#119).
* **Eventos Processados:** `check_suite` concluída (`action = completed`) e `ci_ready` (notificação explícita, §4.2.1). Os demais eventos são aceitos (202) e ignorados.
* **Efeito (gossnab#94, contrato com o kombinat#58):** suíte verde (`conclusion = success`) de repo catalogado, com SHA íntegro e ainda não despachado, gera exatamente um despacho `publish-dev` pro Kombinat: `kn publish crate --repo <dono/nome> --sha <sha>` — exatamente um por (repo, SHA). Webhook perdido é recuperado pela reconciliação por polling das check suites (mesma decisão, mesma idempotência).

#### 4.2.1 Notificação explícita de CI pronta — evento `ci_ready` (gossnab#111, autenticação OIDC do gossnab#119)

Decisão da Lumen (2026-12-20): a última fase da CI no GitHub (job `notify`, molde no gossnab#112) avisa o Gossnab **uma única vez por (repo, SHA)**, com o **manifesto de artefatos** — o conjunto fechado do que ficou pronto. Substitui o disparo por pacote da forja (que obrigava a CD a adivinhar completude) e padroniza a publicação. A CI não regrava nada na forja: quem recebe, decide e despacha é o Gossnab.

* **Transporte:** o mesmo endpoint do §4.2; o evento é `ci_ready` no header `X-GitHub-Event`. O corpo é o manifesto em JSON, sem assinatura HMAC.
* **Autenticação (OIDC, gossnab#119):** o workflow envia `Authorization: Bearer <jwt>` com o **token OIDC efêmero do GitHub Actions** do próprio run (molde no §4.2.2). Não existe segredo compartilhado neste caminho — o HMAC do #111 está aposentado aqui, sem fallback: `ci_ready` sem token OIDC válido é recusado. O receptor valida, fail-closed:
  * assinatura RS256 contra o JWKS de `https://token.actions.githubusercontent.com` (busca com cache; `kid` desconhecido força uma rebusca, cobrindo a rotação de chaves do GitHub);
  * `iss` igual a `https://token.actions.githubusercontent.com`;
  * `aud` igual à audiência declarada do Gossnab: **`gossnab.2lp.in`**;
  * `exp` no futuro e `iat` não no futuro (token efêmero, janela do run);
  * **vínculo com o manifesto:** os claims `repository` e `sha` iguais ao `repo` e ao `sha` do manifesto; `workflow_ref` (e `job_workflow_ref`, quando presente) apontando pro workflow de CI do repo (`<dono>/<repo>/.github/workflows/ci.yml@<ref>`); `event_name` igual a `push` (tag chega como `push` com `ref_type` de tag);
  * **replay:** o `jti` de um token já aceito é recusado enquanto o token estiver na janela de validade; a idempotência de despacho por (repo, SHA) segue valendo por cima.
  * Recusas de autenticação são **401** com o erro nomeado: `ERR_CI_READY_OIDC_MISSING` (sem header), `ERR_CI_READY_OIDC_MALFORMED` (não é um JWT RS256 íntegro), `ERR_CI_READY_OIDC_UNKNOWN_KID`, `ERR_CI_READY_OIDC_SIGNATURE_INVALID`, `ERR_CI_READY_OIDC_ISSUER_INVALID`, `ERR_CI_READY_OIDC_AUDIENCE_INVALID`, `ERR_CI_READY_OIDC_EXPIRED`, `ERR_CI_READY_OIDC_REPO_MISMATCH`, `ERR_CI_READY_OIDC_SHA_MISMATCH`, `ERR_CI_READY_OIDC_WORKFLOW_MISMATCH`, `ERR_CI_READY_OIDC_EVENT_MISMATCH`, `ERR_CI_READY_OIDC_REPLAY`. JWKS indisponível é **503** `ERR_CI_READY_OIDC_JWKS_UNAVAILABLE` — o receptor não aceita o que não consegue validar.
* **Payload (JSON):**
  ```json
  {
    "repo": "lumenpink/<nome>",
    "sha": "<hex de 40 caracteres>",
    "artifacts": [
      {"type": "crate", "name": "<nome>", "version": "<versão>",
       "location": "https://<onde o artefato está>", "digest": "sha256:<hex de 64>"}
    ]
  }
  ```
  `type` ∈ {`crate`, `image`, `apk`, `binary`, `site`}. Artefatos de entrega (todos exceto `crate`) compartilham uma única `version` por notificação — é a versão da entrega.
* **Validação (parse, na borda — qualquer falha recusa tudo, sem despacho parcial, HTTP 400 com o erro nomeado):**
  * `ERR_CI_READY_REPO_INVALID` — `repo` fora da forma `<dono>/<nome>`;
  * `ERR_CI_READY_SHA_INVALID` — `sha` não é hex de 40;
  * `ERR_CI_READY_MANIFEST_EMPTY` — `artifacts` ausente ou vazio;
  * `ERR_CI_READY_ARTIFACT_INVALID` — artefato com tipo desconhecido, campo vazio, `location` que não é URL http(s), `digest` fora da forma `sha256:<64 hex>` ou versões de entrega divergentes (o erro nomeia o índice e o campo).
* **Decisão (pura, a mesma nos dois canais):** repo fora do catálogo → nenhum despacho (202, motivo `UnknownRepo`); (repo, SHA) já despachado → nenhum segundo despacho (idempotência). Caso contrário, **exatamente um despacho**:
  * manifesto com artefato `crate` → despacho `publish-dev`, comando `kn publish crate --repo <dono/nome> --sha <sha>` (o contrato do §4.2 — a guarda do Kombinat reconhece o par (kind, SHA); a chave de idempotência é a mesma do caminho `check_suite`, então os dois sinais convergem pro mesmo despacho único);
  * manifesto só de entrega → despacho `cd`, comando `kn delivery --app <nome> --channel dev --version <versão da entrega>`, com a chave de idempotência (app, `cd`, SHA) — o SHA vai no campo `version` do registro, como já acontece no `publish-dev`.
* **Recuperação pelo manifesto publicado (pull):** o workflow publica o **mesmo JSON** junto dos artefatos, numa URL padronizada (padrão `latest`, contrato do molde no #112). O disparo por recuperação — `POST /api/v1/webhooks/github/recover` com `{"manifest_url": "<url>"}`, autenticado por token de serviço (`goss_svc_`, Bearer) — busca o manifesto na URL, valida com o mesmo parse e aplica **a mesma decisão pura e a mesma idempotência**: notify perdido não é entrega perdida, e recuperação depois do notify não duplica a CD.
* **Árvore de decisão (Natasha):** por que um evento novo em vez de estender o `check_suite`? O `check_suite` é fato do GitHub (não carrega manifesto) e só cobre publish de crates; a notificação explícita é fato da CI do repo e cobre CD em geral. *Alternativa descartada:* despachar um `kn` por artefato — recria o fan-in que a decisão de 2026-12-20 eliminou; o despacho é um por (repo, SHA) e o manifesto é a carga dele. *Alternativa descartada:* aceitar manifesto parcial e despachar o que validar — despacho parcial é exatamente a adivinhação de completude que o desenho aposenta. *Alternativa descartada (gossnab#119):* manter o HMAC com um segredo por repo espelho — conta pessoal no GitHub não tem segredo em nível de conta, então cada espelho provisionaria (e rotacionaria) o mesmo segredo na mão; o OIDC ancora a confiança na identidade que o próprio GitHub assina a cada run, sem segredo guardado em repo nenhum. *Alternativa descartada:* janela de dupla aceitação (OIDC + HMAC) na transição — o único consumidor do molde era o cccp com PR ainda não mergeado, então a troca é direta e o HMAC sai neste ciclo, sem compatibilidade ad-hoc.

#### 4.3 `POST /api/v1/webhooks/sourcehut`
* **Autenticação:** Assinatura do webhook validada via segredo da SourceHut.
* **Eventos Processados:** Builds do `builds.sr.ht` concluídos.

#### 4.4 Auto-Registro de Webhooks
* Ao cadastrar um novo aplicativo no Gossnab (`POST /api/v1/apps`), o Gossnab conecta-se à API da respectiva forja e provisiona automaticamente o webhook apontando para o endpoint correspondente com secret dedicado.

---

### 5. Fila Integrada em Tempo Real & Anti-Drift

#### 5.1 Fila Unificada (`GET /api/v1/queue`)
Retorna a visão panorâmica consolidada em tempo real para o Cockpit Mayak e dashboards:
```json
{
  "active_jobs_count": 2,
  "queue": [
    {
      "app": "lauda",
      "forge": "forgejo",
      "status": "in_progress",
      "job": "build-binaries",
      "commit": "a1b2c3d",
      "started_at": "2026-11-08T11:45:00Z"
    },
    {
      "app": "cccp",
      "forge": "forgejo",
      "status": "queued",
      "job": "test-suite",
      "commit": "f4e5d6a",
      "started_at": "2026-11-08T11:47:12Z"
    }
  ]
}
```

#### 5.2 Loop de Reconciliação Anti-Drift
* Rotina periódica em background a cada $N$ minutos (padrão: 15 min).
* Faz consultas a `/api/v1/repos/{owner}/{repo}/actions/runs` em cada forja cadastrada.
* Utiliza cabeçalhos HTTP condicionais `If-None-Match` (`ETag`) e `If-Modified-Since` para evitar consumo de banda e rate limits.
* Atualiza qualquer transição de estado que tenha sido perdida por instabilidades transientes de rede.
* O estado em memória é sincronizado atomicamente via `RwLock`, garantindo leituras < 5ms em `GET /api/v1/queue`.

#### 5.3 Estado de CI persistido: webhook como fonte primária (Ticket #78)

Princípio do ecossistema: **webhook gerencia, polling só reconcilia**.

* As transições de CI entram pelos webhooks do Forgejo (`workflow_job` e `workflow_run`) e são persistidas em SQLite, na tabela `ci_runs` (repo, chave da run/job, título, status normalizado, status bruto, commit, URL e `updated_at` da transição real).
* `GET /api/v1/ci/runs` e `GET /api/v1/queue` leem dessa mesma fonte persistida quando há banco configurado: a fila ativa é derivada das runs persistidas em `running`/`na fila`, e o painel exibe o `updated_at` da transição, não a hora de uma varredura.
* Restart do `gossnabd` não perde o estado de CI.
* Sem banco configurado (testes e uso efêmero), o comportamento em memória anterior é mantido como fallback.
* O polling periódico não é fonte: ele apenas reconcilia o estado persistido com a forja, sob orçamento de carga próprio (Ticket #79).

#### 5.4 Reconciliação com orçamento de carga (Ticket #79)

A Gambi é um servidor fraco que roda quase tudo (~40 projetos); a reconciliação obedece a um orçamento explícito (`ReconcileBudget`, configurável por ambiente):

* Varredura completa no máximo 1x/hora, diluída em fatias rotativas por minuto — nunca rajada, inclusive no boot, que lê o estado persistido e agenda a primeira fatia.
* Concorrência máxima de 3 consultas simultâneas à forja e teto de requisições por minuto (padrão 12) com marcapasso (pacer); o que excede o orçamento é adiado, não descartado.
* Repo ativo (`running`/`na fila`) é reconsultado como rede de segurança a cada ~5 min; repo finalizado não tem polling periódico.
* Erro, timeout ou 429 aumenta o intervalo daquele repo (backoff exponencial de 60s até 1h) e marca o dado como velho.
* Cada divergência corrigida (estado persistido diferente da forja) é contada e exposta em `GET /api/v1/ci/runs` (`divergences_corrected`), junto do `fetched_at` por repo/run — perda de webhook é visível, nunca silenciosa.
* Requisições condicionais (ETag/If-Modified-Since) serão adotadas quando o cliente da forja as suportar; hoje a proteção de carga é o orçamento + backoff acima.

#### 5.5 Dispatches: filtro no SQL e totais reais (Ticket #80)

* `GET /api/v1/dispatches` aplica os filtros `app` (substring, sem distinção de caixa), `status` e `kind` no `WHERE` do SQL, **antes** do `LIMIT` — filtrar em memória depois do limite escondia registros fora da primeira página.
* `GET /api/v1/dispatches/summary` devolve os totais calculados no banco (`total`, `success`, `failed`, `running`, `pending`, `bumps` e `latest_updated_at`). Os cartões do painel usam esse resumo, nunca a contagem da página filtrada exibida.
* O selo de frescor do painel mostra `Dados até <latest_updated_at>` (o dado mais recente no banco), não a hora do navegador de quem está olhando.

#### 5.6 Estado de CD persistido e reaper de órfãos (Ticket #81)

* Artefatos de staging (`staging_artifacts`) e deployments (`deployments`) são persistidos em SQLite: `GET /api/v1/artifacts/pending-cd` e o registro de `POST /api/v1/events/deployment` leem e escrevem no banco quando ele existe, e restart do `gossnabd` não perde pendência de CD nem histórico de deployments. Sem banco, a memória segue como fallback.
* Dispatches não sobrevivem ao processo que os executa: na subida do daemon, todo dispatch `pending`/`running` é recolhido como órfão (`failed`, erro `órfão por restart/interrupção`), e um reaper periódico recolhe os que ultrapassam a idade máxima configurável (`GOSSNAB_ORPHAN_MAX_AGE_SECS`, padrão 1800s). Cada recolhimento é contado e registrado em log — nada de `running` eterno silencioso.

#### 5.7 Log do dispatch: flush parcial, teto e truncamento sinalizado (Ticket #87)

* O Kombinat (`kn`) não tem log próprio: a stdout/stderr dele é capturada pelo Gossnab em fluxo (streaming), não mais só ao fim do processo via `Command::output()`. Cada trecho lido é sanitizado com `sanitize_log_output` antes de persistir — segredo que aparece no fluxo sai redigido (`[REDACTED]`) também no log parcial.
* Trechos são gravados em `dispatches.log_output` periodicamente durante a execução (flush a cada trecho, com coalescência mínima de 100 ms entre gravações). Como `GET /api/v1/dispatches/{id}` lê do banco, um dispatch `running` devolve o log parcial já capturado, sem esperar o processo terminar.
* Teto por dispatch: o log guardado mantém os **últimos N bytes** do fluxo combinado (stdout, depois stderr separada por `--- stderr ---`), com N configurável pela variável de ambiente `GOSSNAB_DISPATCH_LOG_MAX_BYTES` (padrão 65536 = 64 KiB; valor inválido ou zero volta ao padrão). O corte respeita fronteira de caractere UTF-8.
* Corte nunca é silencioso: quando bytes são descartados, o log persistido começa com o marcador `[log truncado: X bytes descartados]`, onde X é o total acumulado de bytes descartados naquele dispatch. O marcador é metadado e não conta no teto.
* Ao fim do processo, o resultado (`success`/`failed`, duração e mensagem de erro derivada de stderr/stdout) é gravado como antes, com o log final já truncado e sinalizado quando aplicável.

#### 5.8 Releases de apps: fonte única da verdade (Ticket #86)

`GET /api/v1/apps/{slug}/update` e o campo `apps` de `GET /api/v1/catalog` leem uma única fonte real: a tabela persistida `app_releases` (com fallback em memória sem banco, no mesmo padrão das seções 5.3 e 5.6). Nenhuma versão, SHA-256, URL ou data é constante no código.

* **Como uma release nasce:** somente de um `DeploymentEvent` com `status = "success"` (`POST /api/v1/events/deployment`, §6.2). No ato do registro, o Gossnab faz snapshot do `StagingArtifact` referenciado por `artifact_id` — `version`, `channel`, `sha256` e `staging_download_url` são os valores reais registrados para aquele artefato — e grava a release com `published_at` igual ao instante do registro, **antes** de purgar o artefato de staging. Evento de deployment sem artefato correspondente, ou com `status != "success"`, não publica release nenhuma: sem dado real, não há versão a anunciar.
* **Por que esta fonte, e não o `banca.json`:** no momento da implementação não existe no Gossnab nenhum leitor nem produtor de `banca.json`; a cadeia staging → deployment já é persistida (Tickets #81/#82) e é a única que carrega SHA-256 e URL reais por versão. Inventar um leitor de manifesto externo criaria uma segunda fonte sem produtor conhecido.
* **`GET /api/v1/apps/{slug}/update?channel=...`:** devolve a release mais recente (maior `published_at`/ordem de registro) daquele slug **naquele canal** (padrão `stable`), com `latest_version`, `sha256`, `download_url` e `published_at` da release. Slug sem release no canal → `404` explícito, nunca uma versão inventada.
* **`GET /api/v1/catalog`:** `apps` é derivado das mesmas releases — uma entrada por app, com a release mais recente dele (qualquer canal), `name`/`description` vindos do `RepoEntry` catalogado de mesmo slug/nome quando ele existe (senão o slug como nome e descrição vazia). Sem releases, `apps` é lista vazia. Os `repos` do catálogo não mudam.

#### 5.9 Token de serviço e leitura pela Blau (Ticket #84)

A spec permanente é `docs/specs/spec-84-token-servico-blau-e-cliente.md`. Em resumo: os tokens de serviço do #83 são emitidos e geridos pelos subcomandos do `gossnabd` (`create-service-token`, `list-service-tokens`, `revoke-service-token`), que operam sobre a própria representação que o servidor autentica — a env `GOSSNAB_SERVICE_TOKENS` (`nome:sha256hex:escopos`, entradas separadas por `;`). Não há tabela de tokens: o valor aparece uma única vez na criação, na sessão da operadora, e só o hash é guardado/comparado. O middleware registra auditoria de cada acesso com token (`[AUDITORIA] token=<nome> <método> <rota>`, nunca o valor). O cliente `gossnab` lê com o token da env `GOSSNAB_TOKEN`: `gossnab dispatches [--app X] [--status Y]` e `gossnab dispatches <id>` (detalhe com log), `gossnab queue` e `gossnab ci`.

---

### 6. Contratos de API para a CD (Kombinat)

Acesso restrito à rede privada interna (§2). **Estado como implementado (conferido no router em gossnab#82):** estas rotas não validam token — não há middleware de autenticação no `gossnabd` para elas; o controle de acesso é a própria rede interna. O cliente não deve enviar `Authorization` esperando validação, e nenhuma rejeição `401` faz parte destes contratos hoje.

#### 6.1 `GET /api/v1/artifacts/pending-cd`
Retorna todos os artefatos em staging prontos para despacho:
```json
[
  {
    "id": "550e8400-e29b-41d4-a716-446655440000",
    "app": "lauda",
    "version": "1.4.0",
    "channel": "stable",
    "commit_sha": "a1b2c3d4e5f67890abcdef1234567890abcdef12",
    "file_name": "lauda-x86_64-linux.tar.gz",
    "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    "staging_download_url": "https://gambi.2lp.in/api/packages/lumen/generic/lauda/1.4.0/lauda-x86_64-linux.tar.gz"
  }
]
```

#### 6.2 `POST /api/v1/events/deployment`
Notificação enviada pelo Kombinat após concluir a publicação externa e a implantação nos servidores. **Contrato único Gossnab↔Kombinat (gossnab#82): o Gossnab é a fonte da verdade do formato**; a forma máquina-legível é o schema `DeploymentEvent` em `docs/openapi.yaml` (gerado das anotações `utoipa` e validado em teste de integração), e o consumidor versiona um snapshot dela em `docs/external/gossnab.yaml` no repo do Kombinat. A correção do cliente do Kombinat para este contrato é o ticket lumen/kombinat#53.

* **Rota exata:** `POST /api/v1/events/deployment` — o prefixo `/api/v1` é a versão do contrato e faz parte da rota; a forma sem `/api/v1` não existe e retorna `404`.
* **Content-Type:** `application/json`.
* **Corpo (`DeploymentEvent`) — todos os campos são obrigatórios, nenhum outro campo é aceito:**

| Campo | Tipo | Descrição |
|---|---|---|
| `artifact_id` | string (UUID) | `id` do `StagingArtifact` que foi despachado |
| `app` | string | Slug do aplicativo implantado |
| `version` | string | Versão implantada (ex.: `"1.4.0"`) |
| `channel` | string | Canal de distribuição (ex.: `"stable"`, `"dev"`) |
| `status` | string | Resultado do deploy; valores canônicos `"success"` e `"failure"`, registrados como relatados |
| `staging_purged` | boolean | `true` se o pacote de staging foi purgado do registry |
| `nodes_updated` | array de strings | Nós atualizados (ex.: `["obizero"]`) |

Exemplo canônico (é este JSON, campo a campo, que o cliente do Kombinat deve enviar):
```json
{
  "artifact_id": "550e8400-e29b-41d4-a716-446655440000",
  "app": "lauda",
  "version": "1.4.0",
  "channel": "stable",
  "status": "success",
  "staging_purged": true,
  "nodes_updated": ["obizero"]
}
```
* **Sucesso:** `200 OK`, corpo `OK` (texto puro).
* **Erros (fail-fast — em caso de erro, nada é registrado e nenhum artefato é removido):**
  * Campo desconhecido, campo obrigatório ausente ou tipo errado → `422` com mensagem nomeando o problema (ex.: ``unknown field `target_hosts` ``). A deserialização é estrita (`deny_unknown_fields` no serde, `additionalProperties: false` no OpenAPI): o formato legado do cliente antigo do Kombinat (`target_hosts`, sem `artifact_id`/`staging_purged`/`nodes_updated`) é rejeitado, não acomodado.
  * JSON sintaticamente inválido → `400`.
* **Efeito no Gossnab (somente no sucesso):**
  1. Remove o `StagingArtifact` de `pending-cd` (em memória e no SQLite, quando há banco).
  2. Registra o `DeploymentEvent` no histórico de deployments.
  3. Se `status = "success"` e o artefato referenciado existe, publica a release do app (§5.8): snapshot de versão, canal, SHA-256 e URL do artefato em `app_releases`, feito antes da purga do item 1.
* **Versionamento:** campo novo ou mudança de tipo exige revisão coordenada do contrato (provedor publica nova revisão do OpenAPI e o consumidor atualiza o snapshot no mesmo ciclo); não há compatibilidade silenciosa com formatos anteriores.

---

### 7. Contratos de API para a Vitrine e Clientes (Banca & CLIs)

Endpoints públicos de alta performance em cache:

#### 7.1 `GET /api/v1/apps/{slug}/update?channel={stable|dev}`
Suporta o subcomando de auto-atualização do perfil Kollontai (`<slug> check-update` / `<slug> update`). Os valores vêm da release registrada mais recente do slug naquele canal (§5.8); slug sem release no canal recebe `404`. Exemplo de resposta para uma release registrada:
```json
{
  "app": "lauda",
  "channel": "stable",
  "latest_version": "1.4.0",
  "download_url": "https://banca.2lp.in/downloads/lauda/lauda-latest-x86_64-linux.tar.gz",
  "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
  "published_at": "2026-11-08T11:50:00Z"
}
```

#### 7.2 `GET /api/v1/catalog`
Alimenta dinamicamente a vitrine web da Banca (`banca.2lp.in`), listando todos os aplicativos, canais ativos, contagem de downloads e histórico auditado. O campo `apps` é derivado das releases registradas (§5.8), nunca de constantes; sem releases, é lista vazia.

---

### 8. Conteinerização e Implantação (`compose.yaml`)

Em estrita conformidade com a Seção 5 do GOSPLAN e Seção 8 do perfil Kollontai:
* **Dockerfile Multi-Stage:** Compilação hermética com `target = "x86_64-unknown-linux-musl"` e runtime em imagem `alpine` enxuta.
* **Usuário:** `user: "1000:1000"` mandatório.
* **Orquestração:** Reside em `~/stacks/gossnab/compose.yaml` com volume persistente SQLite/PostgreSQL e probe ativa de saúde em `/healthz`.

---

### 9. Governança de Contratos OpenAPI 3.1 (`docs/openapi.yaml`)

Em conformidade com a Seção 6 do GOSPLAN v1.0.0:
* O Gossnab é o **provedor canônico** da especificação `docs/openapi.yaml`.
* Todos os modelos e endpoints expostos utilizam anotações `utoipa` e `utoipa-swagger-ui`.
* A suíte de testes de integração garante a paridade determinística de `docs/openapi.yaml` com as structs compiladas, falhando o CI em caso de divergência.
* A interface Swagger UI fica disponível localmente em `/swagger-ui/` e o raw schema em `/api/v1/openapi.yaml`.

---

### 10. Ingestão de Catálogo de Repositórios e Gestão de Webhooks (Ticket #8)

#### 10.1 Ingestão Dinâmica (`POST /api/v1/catalog/ingest`)
Permite ao Maestro (`cccp`) ou a rotinas de seed registrar o catálogo de repositórios do ecossistema:
* Recebe um array de `RepoEntry` com metadados de cada projeto (`name`, `forge`, `slug`, `aliases`, `description`, `topics`, `license`, `website`, etc.).
* Alimenta `AppState.catalog_repos`, que é servido dinamicamente via `GET /api/v1/catalog`.

#### 10.2 Gestão de Webhooks por Repositório (`POST /api/v1/repos/{owner}/{repo}/hooks`)
* Registra os eventos necessários para cada repositório individualmente.
* Aponta os hooks para o ingress do Gossnab (`/api/v1/webhooks/forgejo`).

#### 10.3 Health Check do Repositório (`GET /api/v1/repos/{owner}/{repo}/health`)
* Fornece diagnóstico ao `cccp check` indicando se o projeto está catalogado e com webhooks ativos.
* Preserva a auditoria do cliente sem expor tokens de administração da forja.

#### 10.4 Laudo de Conclusão e Resolução (Ticket #8 - Fase 9)
* **Status**: Concluído e homologado.
* **Cobertura**: Endpoints `POST /api/v1/catalog/ingest`, `POST /api/v1/repos/{owner}/{repo}/hooks` e `GET /api/v1/repos/{owner}/{repo}/health` implementados com schemas OpenAPI 3.1.
* **Validação**: Testes de integração `tests/catalog_and_webhooks_management_test.rs` aprovados com zero warnings em `clippy` e conformidade estrita em `tests/test_spec_contracts.sh`.


---

### TLS de saída: store de certificados da plataforma

As chamadas HTTPS de saída (forjas e demais serviços) verificam
certificados contra o **store da plataforma**
(`RootCerts::PlatformVerifier`), e não apenas contra as raízes webpki
embutidas. Ambientes com proxy de saída que intercepta TLS com CA
instalada no sistema (`SSL_CERT_FILE`/store do SO) funcionam como
`curl`/`git`, mantendo verificação estrita, sem fallback inseguro.

#### 4.2.2 O molde do notify no Dia Zero (Ticket #112)

O `gossnab new` nasce com a fase final de notificação no workflow
gerado: o job `notify` é **canônico** — o snippet abaixo é a única
forma aprovada dele, e repo que o altera à mão sai do contrato.

- **Posição:** `notify` é o último job. `needs` lista **todos** os
  demais jobs do workflow; quando o workflow tiver o job
  `version-bump` do molde do gossnab#109, ele entra no `needs` como
  qualquer outro — o notify continua sendo a última fase, depois do
  bump, nunca em paralelo com ele.
- **Gatilho:** `if: success()` — CI que não fechou verde inteira
  não notifica.
- **Manifesto por descritores:** cada job que produz artefato
  publica um artefato de workflow nomeado `descriptor-<nome>`,
  contendo um JSON com os campos do manifesto (`type`, `name`,
  `version`, `location`, `digest`). O `notify` baixa todos
  os descritores (`actions/download-artifact`, padrão
  `descriptor-*`, mesclados num diretório só) e monta o
  `ci-manifest.json` com `jq` sobre os JSONs baixados:
  `{repo, sha, artifacts: [...]}` — `repo` de `github.repository`,
  `sha` de `github.sha`. Sem descritores, não há artefato a
  entregar: os passos de publicação e envio não rodam (o receptor
  recusaria um manifesto vazio com `ERR_CI_READY_MANIFEST_EMPTY`;
  o molde não dispara à toa).
- **Publicação antes do envio:** o mesmo arquivo `ci-manifest.json`
  é primeiro publicado como asset da release fixa `latest`
  (`gh release upload latest --clobber`), ficando legível na URL
  padronizada
  `https://github.com/<dono>/<repo>/releases/latest/download/ci-manifest.json`
  — a fonte do disparo por recuperação do §4.2.1 — e só então
  enviado. Se o envio se perde, a recuperação tem de onde ler.
- **Envio único autenticado por OIDC (gossnab#120):** um único
  `POST` pro endpoint do §4.2.1 com o corpo sendo **o próprio
  arquivo publicado** (`--data-binary @ci-manifest.json` —
  conteúdo idêntico por construção, não por cópia), cabeçalhos
  `X-GitHub-Event: ci_ready` e `Authorization: Bearer <jwt>`, onde
  o JWT é o **token OIDC efêmero do próprio run**: o job declara
  `permissions: id-token: write` (além do `contents: write` que a
  publicação usa) e pede o token ao endpoint OIDC do Actions com
  a audiência declarada do Gossnab (`gossnab.2lp.in`, §4.2.1).
  **Não há segredo de notify** — nada a provisionar nos Actions
  secrets na adoção, nada a rotacionar: a confiança ancora na
  identidade que o GitHub assina a cada run, e o receptor valida
  emissor, audiência, janela e o vínculo dos claims com o
  manifesto (§4.2.1). O HMAC com segredo por repo do #112 está
  aposentado.

O snippet é gerado pela função `notify_job_yaml` do scaffold e
entrado no workflow do Dia Zero com o `needs` dos jobs que o molde
gera; a suíte de contrato do molde confere forma, ordem e
identidade de conteúdo entre o arquivo publicado e o enviado.
