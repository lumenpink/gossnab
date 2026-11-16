# Especificação Técnica — Ticket #24
# Persistência de Fila de Entregas no SQLite e Disparo Assíncrono do kn dispatch

- **Ticket:** #24
- **Tipo:** `feat(dispatch)`
- **Escopo:** Tabela `dispatches` no SQLite do `gossnabd`, ingestão de eventos de pacote no webhook e execução em background do binário `kn dispatch`.

---

## 1. Contexto & Motivação

Com o Kombinat convertido em executor CLI puro (`kn`), o servidor central `gossnabd` assume a governança da fila de entregas de CD (Continuous Deployment) e despacho para a Banca.
Quando a esteira de CI da Gambi compila e publica um artefato de staging, ela notifica o `gossnabd` via webhook (`/api/v1/webhooks/forgejo`). O `gossnabd` deve registrar a entrega na base relacional SQLite (`gossnab.db`), responder de forma não bloqueante (`202 Accepted`) e acionar o binário `kn dispatch` em segundo plano para efetivar o upload para o Cloudflare R2 e purga do staging na Gambi.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Onde persistir o estado das entregas?**
  - Na tabela `dispatches` do SQLite embutido (`/data/gossnab.db`), gerenciado via `rusqlite`.
  - Estados: `'pending'` (enfileirado), `'processing'` (executando kn), `'success'` (despachado) e `'failed'` (erro na execução).
- **Como executar o Kombinat sem bloquear o servidor Axum?**
  - O webhook grava o registro como `'pending'` e dispara imediatamente uma task `tokio::spawn`.
  - A task invoca assincronamente `tokio::process::Command::new("kn")` com os argumentos `["dispatch", &app, &version, "--channel", &channel]`.
  - Ao término do processo filho, o banco é atualizado para `'success'` ou `'failed'`.
- **Resiliência a Falhas:**
  - Se o binário `kn` não estiver instalado ou falhar, o status é gravado como `'failed'` com a mensagem de erro no banco, permitindo reexecução sem perda de histórico.

---

## 3. Modelo de Dados & SQLite

```sql
CREATE TABLE IF NOT EXISTS dispatches (
    id TEXT PRIMARY KEY,
    app TEXT NOT NULL,
    version TEXT NOT NULL,
    channel TEXT NOT NULL,
    status TEXT NOT NULL,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
```

---

## 4. Critérios de Aceitação

1. O webhook `/api/v1/webhooks/forgejo` processa eventos de pacote criado, gravando a entrega no SQLite.
2. O servidor dispara a execução assíncrona do `kn dispatch`.
3. O endpoint `GET /api/v1/artifacts/pending-cd` reflete as entregas ativas.
4. Conformidade estrita (100%) no `cccp check --strict`.
