# Especificação do Ticket #31: Painel Web de CD com Logs do Kombinat e Histórico de Bumps

## 1. Contexto e Motivação
Com toda a entrega contínua (Cloudflare, Banca, Pratilera e resets SSH de containers) centralizada no Kombinat (`kn`) acionado via webhooks do `gossnabd`, é necessário ter observabilidade direta sobre:
- quais dispatches de CD e bumps de cascata foram acionados;
- o status em tempo real (`pending` → `running` → `success` | `failed`);
- o log completo de execução (`stdout` + `stderr` sanitizados contra vazamento de tokens) e a duração de cada execução do Kombinat.

Além disso, o teste legado `tests/container_conformance_test.rs::test_ci_docker_pipeline_conformance` ainda exigia passos SSH diretos no `ci.yml` do `gossnab` (removidos no Ticket #30).

## 2. Requisitos Funcionais e Arquiteturais
1. **Evolução Aditiva do Schema SQLite (`src/db.rs`):**
   - Manter compatibilidade com bancos existentes via `ALTER TABLE` idempotente (ignorando coluna já existente) na tabela `dispatches`:
     - `kind TEXT NOT NULL DEFAULT 'cd'` (`"cd"` ou `"bump"`)
     - `command TEXT` (linha de comando executada do `kn`)
     - `log_output TEXT` (`stdout` + `stderr` combinados e sanitizados)
     - `duration_ms INTEGER` (duração em ms)
   - Adicionar métodos `list_dispatches(app, status, kind, limit)` (ordenado por `created_at DESC`) e `get_dispatch_by_id(id)`.
2. **Sanitização de Segredos nos Logs (`sanitize_log_output`):**
   - Mascarar padrões de tokens (`Bearer ...`, `token ...`, `CLOUDFLARE_API_TOKEN=...`, `GAMBI_2LP_IN_TOKEN=...`) antes de gravar `log_output` no SQLite.
3. **Captura Integral da Execução do Kombinat (`src/lib.rs`):**
   - Marcar status `running` ao iniciar `kn`, medir `Instant::now()`, combinar `stdout` + `stderr`, sanitizar e persistir em `dispatches` tanto em `success` quanto em `failed`.
   - Expor `GET /api/v1/dispatches` (filtros opcionais `app`, `status`, `kind`, `limit`) e `GET /api/v1/dispatches/:id`.
4. **Interface Web Embutida (`GET /` via `include_str!("ui/dashboard.html")`):**
   - Zero dependência de Node/npm no container Docker do `gossnab`.
   - Abas **CD Dispatches** e **Bumps & Cascata**, filtros por app e status, auto-refresh a cada 5 segundos e visualizador expansível do log completo do Kombinat.
5. **Alinhamento de Teste Legado (`tests/container_conformance_test.rs`):**
   - Atualizar `test_ci_docker_pipeline_conformance` para validar build/push para `gambi.2lp.in` e ausência de SSH direto no `ci.yml`, além da presença de `[services]` em `.gost/delivery.toml`.

## 3. Árvore de Decisões (para a Natasha)
- **HTML/CSS/JS embutido via `include_str!` vs SPA separada:** Embutir a UI diretamente no binário `gossnabd` elimina pipeline de frontend, assets externos e risco de arquivos faltantes no container `scratch`/minimalista.
- **Sanitização na escrita (não só na leitura):** Mascarar tokens antes do `INSERT`/`UPDATE` garante que o arquivo SQLite em `/data/gossnab.db` nunca armazene credenciais em texto claro.
