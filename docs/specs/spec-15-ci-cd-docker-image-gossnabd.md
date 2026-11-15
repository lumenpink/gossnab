# Especificação Técnica — Ticket #15
# Esteira de CI/CD para Compilação, Publicação da Imagem Docker `gossnabd` e Deploy em `obizero`

- **Ticket:** #15
- **Tipo:** `ci(docker)`
- **Escopo:** Automação de compilação da imagem Docker, publicação no registry da forja (`gambi.2lp.in/lumen/gossnab:latest`) e deploy contínuo (CD) na stack `obizero` com verificação de integridade e rollback determinístico.

---

## 1. Contexto & Motivação

O daemon HTTP REST do Gossnab (`gossnabd`) foi segregado no Ticket #14 e a infraestrutura de stacks e roteamento reverso HTTPS (`gossnab.lohn.in`) foi provisionada no Ticket #87 do repositório `tulipa-infra`.

A execução em produção requer a imagem de container `gambi.2lp.in/lumen/gossnab:latest`. De acordo com as diretrizes da arquitetura e da plataforma:
1. **Compilação Hermética na Esteira:** A imagem **NÃO PODE** ser construída manualmente ou no ambiente local do host. A compilação deve ser realizada exclusivamente pela esteira de CI do Forgejo (`.forgejo/workflows/ci.yml`), garantindo imutabilidade, proveniência e rastreabilidade total de cada versão entregue.
2. **Entrega Contínua (CD) com Healthcheck:** O acionamento de push na branch `main` (ou tags `v*`) deve disparar o deploy contínuo no nó `obizero` através de SSH, realizando o pull da imagem recém-gerada, restart do container na stack `~/stacks/gossnab` e aferição ativa de saúde (`/healthz`).
3. **Resiliência e Rollback:** Caso o novo container não atinja o estado operacional saudável dentro da janela limite, a automação deve reverter imediatamente para o ID da imagem anterior (rollback), evitando interrupção de serviço.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Por que compilar na esteira de CI em vez de `docker build` no host?**
  - *Alternativa descartada:* Fazer `docker build` manual no nó de produção `obizero`.
  - *Motivo do descarte:* Viola a separação de responsabilidades da infraestrutura, deixa artefatos e ferramentas de compilação no nó de produção, e não gera registro canônico nem hash imutável na forja. Natasha não conseguiria rastrear qual commit originou a imagem em execução.
- **Por que reaproveitar o padrão testado em `mocambo`?**
  - O pipeline de `mocambo` já implementa com sucesso o fluxo de build multi-etapa via Dockerfile, push autenticado com secrets no registry `gambi.2lp.in` e CD via SSH no nó `obizero` com verificação de `docker inspect` e rollback automático.
- **Fail-Fast no Registry:** Se os tokens de autenticação (`GAMBI_2LP_IN_TOKEN` ou `GIT_2LP_TOKEN`) não estiverem configurados no repositório, o pipeline deve alertar e falhar de forma determinística em vez de prosseguir com tags não autenticadas.

---

## 3. Especificação do Pipeline `.forgejo/workflows/ci.yml`

### 3.1 Job `check` (Qualidade e Conformidade)
- **Disparador:** Push em qualquer branch ou Pull Request.
- **Etapas:**
  1. Checkout do código-fonte.
  2. Verificação de formatação (`cargo fmt --check`).
  3. Verificação de lint (`cargo clippy --all-targets -- -D warnings`).
  4. Execução de testes unitários e de integração (`cargo test --all-targets`).
  5. Auditoria estrita do GOST (`cccp check --strict`).

### 3.2 Job `build-and-deploy-docker` (Container & CD)
- **Disparador:** Push na branch `main` ou tags `v*` (após aprovação do job `check`).
- **Etapas:**
  1. Checkout do repositório.
  2. Determinação do ID da imagem Docker anterior no runner (para suporte a rollback).
  3. Compilação da imagem com o `Dockerfile` do repositório (`docker build -t gambi.2lp.in/lumen/gossnab:latest .`).
  4. Login autenticado no registry `gambi.2lp.in` via `docker login -u lumen --password-stdin`.
  5. Envio da imagem ao registry (`docker push gambi.2lp.in/lumen/gossnab:latest`).
  6. CD no nó `obizero` via SSH:
     - Navega até `~/stacks/gossnab`.
     - Executa `docker compose pull gossnabd`.
     - Executa `docker compose up -d --no-build gossnabd`.
     - Executa polling de estabilidade (15 tentativas a cada 1s):
       - Verifica se o status do container é `running` e se responde `200` em `/healthz`.
       - Se falhar, realiza rollback restaurando a imagem anterior e restabelecendo o serviço.
     - Executa `docker image prune -f` para limpeza de camadas órfãs.

---

## 4. Critérios de Aceitação

- [x] O workflow `.forgejo/workflows/ci.yml` contém a definição sintática válida dos jobs `check` e `build-and-deploy-docker`.
- [x] A compilação é estritamente vinculada ao `Dockerfile` multi-stage do repositório `gossnab`.
- [x] O teste automatizado de validação do workflow é adicionado e passa na suíte de testes.
- [x] O repositório passa integralmente em `cccp check --strict`.
