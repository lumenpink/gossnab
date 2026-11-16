# Especificação Técnica — Ticket #20
# Persistência SQLite no `gossnabd` e Purga Definitiva de `catalog.json` Local

- **Ticket:** #20
- **Tipo:** `feat(db)`
- **Escopo:** Substituição do armazenamento volátil em memória do daemon por SQLite embutido e consumo exclusivo do catálogo via API HTTP no CLI `gn`.

---

## 1. Contexto & Motivação

Até então, o `gossnabd` mantinha todo o catálogo de repositórios em memória via `Arc<RwLock<HashMap<String, RepoEntry>>>`.
Isso resultava em perda completa de estado a cada reinicialização do container em produção e gerou uma proliferação de arquivos `catalog.json` na máquina do desenvolvedor, quebrando a premissa de Fonte Única da Verdade (SSOT).

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Por que SQLite embutido via `rusqlite` com feature `bundled`?**
  - *Alternativa descartada:* Adicionar dependência externa de PostgreSQL ou continuar em memória com dumps manuais JSON.
  - *Motivo do descarte:* Um banco relacional externo adiciona custos operacionais desnecessários e dependência de rede para um serviço focado em SSOT leve. SQLite embutido com compilação `bundled` roda hermeticamente dentro do container Alpine sem dependências dinâmicas C extras, com integridade ACID completa.
- **Por que purgar `catalog.json` local do cliente `gn`?**
  - *Alternativa descartada:* Manter um cache local offline `catalog.json` e tentar sincronizar via merge bidirecional.
  - *Motivo do descarte:* Merge bidirecional de catálogos gera conflitos de estado e inconsistências ocultas ("split-brain"). O `gossnabd` é a SSOT: o `gn catalog list` consulta a API HTTP `/api/v1/catalog`. O comando `gn catalog scan` faz ingestão direta via `POST /api/v1/catalog/ingest`.
- **Caminho padrão do banco de dados:**
  - Respeita `GOSSNAB_DB_PATH`.
  - Em produção (container): `/data/gossnab.db`.
  - Fallback local: `$XDG_DATA_HOME/gossnab/gossnab.db` ou `~/.local/share/gossnab/gossnab.db`.

---

## 3. Esquema Relacional (`src/db.rs`)

```sql
CREATE TABLE IF NOT EXISTS repos (
    forge TEXT NOT NULL,
    owner TEXT NOT NULL,
    name TEXT NOT NULL,
    slug TEXT NOT NULL,
    description TEXT,
    topics TEXT,          -- JSON Array serializado
    license TEXT,
    website TEXT,
    is_upstream INTEGER NOT NULL DEFAULT 1,
    is_mirror INTEGER NOT NULL DEFAULT 0,
    canonical_url TEXT,
    server_host TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (forge, owner, name)
);
```

---

## 4. Critérios de Aceitação

1. Inicialização do `gossnabd` com banco SQLite criado e migrado automaticamente.
2. Ingestão via `POST /api/v1/catalog/ingest` persiste no banco e sobrevive a reinicializações.
3. Leitura via `GET /api/v1/catalog` retorna os registros gravados no SQLite.
4. Remoção do arquivo estático `catalog.json` no cliente `gn`. O comando `gn catalog list` requisita o servidor remoto.
5. Conformidade estrita (100%) no `cccp check --strict`.
