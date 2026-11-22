# Especificação Técnica — Ticket #42: Migrar Container para Debian com rustc no PATH e Deduplicar Webhooks

- **Ticket:** [#42](https://gambi.2lp.in/lumen/gossnab/issues/42)
- **Branch:** `fix/42-migrar-para-debian-com-rustc-no-path-e-deduplicar-webhooks`
- **Autoridade Normativa:** GOST v3.0.0 (`tier: fundamental`), Kollontai v2.2.0 (`tier: tactical`)

---

## 1. Contexto & Motivação

Durante a operação do Gossnab, foram identificadas duas anomalias operacionais críticas:
1. **Falha de Atualização em Cascata por Ausência do rustc:**
   O comando `kn cascade` executa `cargo update -p <crate>`. O Cargo requer o executável `rustc` no `PATH` (`could not execute process rustc -vV (never executed): No such file or directory`). O container baseado em Alpine continha apenas `/usr/local/cargo/bin/cargo` e um PATH apontando para uma toolchain `stable-...` incompatível com a versão instalada pelo rustup, além de divergências entre binários dinâmicos glibc e musl.
2. **Duplicação de Disparos de Entrega (Double-Run) e Falso Sucesso:**
   A forja Forgejo dispara dois webhooks do tipo `package` em sucessão imediata (`action: "created"` e `action: "published"`). O Gossnab agendava duas execuções concorrentes do `kn delivery`. A primeira concluía com sucesso e expurgava o pacote de staging; a segunda falhava com HTTP 404.

---

## 2. Decisão Arquitetural

### 2.1 Migração para `debian:bookworm-slim`
O `Dockerfile` é migrado para ambiente Debian glibc padrão:
- **Builder:** `rust:slim-bookworm` com `pkg-config`, `libssl-dev`, `make`, `perl`, `curl`.
- **Runtime:** `debian:bookworm-slim` com `ca-certificates`, `openssh-client`, `curl`, `git`, `openjdk-17-jre-headless`, `build-essential`.
- **Toolchain Rust no PATH:** Cópia de `/usr/local/cargo/bin/*` para `/usr/local/bin/` e preservação de `/usr/local/rustup`, garantindo disponibilidade universal de `rustc` e `cargo` para processos de build e automação.
- **Usuário e Segurança:** Preservação estrita de usuário `appuser` (UID `1000:1000`).

### 2.2 Deduplicação e Filtro de Ação no Webhook
1. **Filtro de Ação:** Eventos de `package` com `action: "created"` são ignorados para aguardar a publicação completa do artefato no evento `published`.
2. **Janela de Deduplicação Temporal:** Em `AppState`, mantém-se `recent_dispatches: RwLock<HashMap<String, Instant>>`. Disparos para o mesmo `app:version:pkg_type` dentro de uma janela de 15 segundos são deduplicados e descartados de forma idempotente.

---

## 3. Árvore de Decisões e Alternativas Descartadas (Para a Natasha)

- **Alternativa Descartada 1: Manter Alpine e tentar linkar musl com rustc.**
  - *Motivo do Descarte:* O `rustup` instala toolchains dinâmicas com dependências glibc ou nomes variáveis de target musl. A manutenção de compatibilidade mista gera fragilidade contínua e complexidade no Dockerfile.
- **Alternativa Descartada 2: Deduplicar apenas pelo status do banco de dados.**
  - *Motivo do Descarte:* Webhooks disparados com fração de milissegundos de diferença sofrem de condições de corrida (*race conditions*) antes do primeiro registro persistido no banco. O lock em memória (`RwLock`) com `Instant::now()` bloqueia imediatamente a colisão.

---

## 4. Critérios de Aceite e Matriz de Testes (Fase 4 - Red Test)

1. `test_dockerfile_and_compose_manifest_conformance`:
   - Valida que `Dockerfile` adota `debian:bookworm-slim` e disponibiliza `rustc` e `cargo`.
2. `test_webhook_deduplication`:
   - Valida que dois webhooks sucessivos do mesmo pacote dentro de 15s geram apenas um despacho.
   - Valida que `action: "created"` é ignorado.

---

## 5. Resultados de Validação (Quality Gate)
- **Suíte Normativa:** `container_conformance_test` e `webhooks_test` executados com 100% de sucesso.
- **Deduplicação Comprovada:** Teste `test_forgejo_webhook_package_deduplication` aprovado confirmando rejeição idempotente de webhooks repetidos dentro de 15s.
- **Auditoria Strict:** `cccp check --strict` aprovado com 24/24 (100% de conformidade).
