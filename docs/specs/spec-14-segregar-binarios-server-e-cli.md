# Especificação Técnica — Ticket #14
# Segregação Arquitetural dos Binários de Servidor HTTP (`gossnabd`) e Cliente CLI (`gossnab`/`gn`)

- **Ticket:** #14
- **Tipo:** `refactor(arch)`
- **Escopo:** Desacoplamento da camada de daemon/servidor REST (Axum) da ferramenta de linha de comando operacional (CLI).

---

## 1. Contexto e Motivação

Atualmente, o binário principal `gossnab` (e o atalho `gn`) acumula simultaneamente o papel de servidor de infraestrutura (`serve`, exportador OpenAPI) e de interface de cliente para o desenvolvedor (`ticket`, `divan`, `catalog`, `batch`, `new`).

Essa aglutinação viola o Princípio da Responsabilidade Única (SRP) e cria fricção operacional:
1. Em ambientes de container de produção ou nós de infraestrutura, executa-se o daemon HTTP sem necessidade dos comandos interativos de terminal.
2. Na estação de desenvolvimento, o cliente CLI não deve carregar a semântica ou o subcomando de iniciar um serviço de longa duração que bloqueia a linha de comando.
3. A clareza de nomes canônicos no ecossistema de sistemas Unix/Linux reserva o sufixo `d` (daemon) para processos em segundo plano (como `systemd`, `dockerd`, `sshd`), enquanto utilitários interativos preservam o nome base.

---

## 2. Desenho Arquitetural da Segregação

```text
                               ┌────────────────────────────────┐
                               │       Crate: gossnab (lib)     │
                               │  (models, tickets, webhooks,   │
                               │   catalog, scaffold, ai, ...)  │
                               └───────────────┬────────────────┘
                                               │
                      ┌────────────────────────┴────────────────────────┐
                      ▼                                                 ▼
     ┌─────────────────────────────────┐               ┌─────────────────────────────────┐
     │      Daemon HTTP: gossnabd      │               │     Cliente CLI: gossnab / gn   │
     │      (src/bin/gossnabd.rs)      │               │ (src/bin/gossnab.rs, gn.rs)     │
     ├─────────────────────────────────┤               ├─────────────────────────────────┤
     │ • Inicia servidor Axum REST     │               │ • ticket (gestão forja remota)  │
     │ • Swagger UI / OpenAPI docs     │               │ • divan (triagem de tickets)    │
     │ • Webhooks de forjas e eventos  │               │ • catalog (inventário de repos) │
     │ • Subcomando: openapi           │               │ • batch (ações em lote)         │
     │ • Flags: -p/--port, -h/--host   │               │ • new (scaffolding GOST)        │
     └─────────────────────────────────┘               └─────────────────────────────────┘
```

### 2.1 Especificação do Binário `gossnabd`
- **Ponto de entrada:** `src/bin/gossnabd.rs`.
- **Papel:** Servidor HTTP REST e OpenAPI do Órgão Central de Abastecimento (Gossnab).
- **Interface de linha de comando (`DaemonCli`):**
  - Opções globais:
    - `-p, --port <PORT>`: Porta de escuta (padrão: `8080` ou env `GOSSNAB_PORT`).
    - `-H, --host <HOST>`: Endereço de bind (padrão: `0.0.0.0` ou env `GOSSNAB_HOST`).
    - `-c, --catalog-dir <DIR>`: Diretório do catálogo (padrão: `./catalog` ou env `GOSSNAB_CATALOG_DIR`).
  - Subcomandos opcionais:
    - `openapi`: Emite a especificação OpenAPI 3.1 em formato JSON ou YAML para stdout.
    - Se nenhum subcomando for fornecido, inicia a execução do daemon HTTP diretamente.

### 2.2 Especificação dos Binários `gossnab` e `gn`
- **Pontos de entrada:** `src/bin/gossnab.rs` e `src/bin/gn.rs`.
- **Papel:** Cliente de terminal interativo para desenvolvedoras e automações.
- **Interface de linha de comando (`ClientCli`):**
  - Comandos suportados: `ticket`, `divan` (alias `triage`), `catalog`, `batch`, `new` (alias `init`).
  - O subcomando `serve` é expurgado da CLI de cliente.

### 2.3 Declaração de Manifestos (`Cargo.toml`)
- Adicionar `[[bin]]` para `gossnabd`:
  ```toml
  [[bin]]
  name = "gossnabd"
  path = "src/bin/gossnabd.rs"
  ```

---

## 3. Árvore de Decisões e Alternativas Descartadas (Para a Natasha)

- **Alternativa Descartada 1: Manter `gossnab serve` como atalho secundário que invoca `gossnabd`.**
  - *Motivo do Descarte:* Fere o princípio constitucional de Unicidade Canônica de Interface (Seção 2.4 do GOST). Manter múltiplos caminhos para iniciar o servidor reintroduz confusão sobre qual binário é o canônico e perpetua acoplamento desnecessário.
- **Alternativa Descartada 2: Separar o servidor em uma crate completamente desacoplada (`crates/gossnab-server`).**
  - *Motivo do Descarte:* Introduzir um workspace multi-crate neste momento adicionaria complexidade de compilação e versionamento desnecessária. O padrão multi-binário da mesma crate em Cargo (`src/bin/gossnabd.rs`) atende perfeitamente ao desacoplamento de responsabilidades mantendo a biblioteca compartilhada em `src/lib.rs`.

---

## 4. Critérios de Aceite e Matriz de Testes

1. `test_binary_declaration_in_cargo_toml`:
   - Assegura que `gossnab`, `gn` e `gossnabd` estão registrados em `Cargo.toml`.
2. `test_client_cli_has_no_serve_command`:
   - Verifica que `gossnab --help` e a gramática da CLI de cliente não expõem o subcomando `serve`.
3. `test_server_daemon_cli_starts_and_exposes_openapi`:
   - Verifica que `gossnabd --help` expõe parâmetros de porta/host e subcomando `openapi`.

---

## 5. Resultados do Quality Gate (Fase 8)
- `cargo fmt --check`: Aprovado (0 inconsistências de estilo).
- `cargo clippy --all-targets -- -D warnings`: Aprovado (0 warnings/erros).
- `cargo test --test binary_segregation_test`: Aprovado (6/6 testes aprovados, incluindo mutações).
- Testes de regressão (`openapi_conformance_test`, `container_conformance_test`): Aprovados.

