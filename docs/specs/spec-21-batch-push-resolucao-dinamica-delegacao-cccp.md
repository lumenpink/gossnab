# Especificação Técnica — Ticket #21
# Resolução Dinâmica de Workspace e Delegação Exclusiva de Push ao `cccp push`

- **Ticket:** #21
- **Tipo:** `feat(batch)`
- **Escopo:** Motor de push em lote no Gossnab operando sobre resolução dinâmica de workspace e delegação de segurança ao CCCP.

---

## 1. Contexto & Motivação

Anteriormente, o `cmd_batch_push` iterava sobre caminhos de arquivos gravados estaticamente em um `catalog.json` local e executava diretamente `git push`.
Isso quebrava em dois pontos fundamentais:
1. **Acoplamento a caminhos de arquivos estáticos:** Repositórios clonados em caminhos diferentes ou em outras máquinas falhavam.
2. **Bypass de Segurança dos Gates do CCCP:** Executar `git push` diretamente burlava a paridade do tracking branch e o ciclo de auditoria do Maestro CCCP, além de falhar em repositórios onde hooks de pré-push exigem execução via CCCP.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Por que descobrir os repositórios dinamicamente em `~/src`?**
  - *Alternativa descartada:* Manter um arquivo de mapa de caminhos locais sincronizado.
  - *Motivo do descarte:* Mapas estáticos ficam obsoletos quando repositórios são renomeados ou movidos. A inspeção dinâmica rasa em `workspace.root` lê o `origin` de cada pasta com `.git` em tempo de execução, garantindo que mesmo pastas renomeadas (ex: `~/src/lalala2`) sejam mapeadas para sua identidade correta.
- **Por que delegar exclusivamente para `cccp push`?**
  - *Alternativa descartada:* Manter chamada a `git push` cru.
  - *Motivo do descarte:* O ecossistema Gosplan requer estrita conformidade com hooks, paridade de tracking branch e validação de gates de release. O `cccp push` é a única autoridade homologada para envio de código.

---

## 3. Fluxo de Execução

1. Resolve `workspace_root` via `crate::config::resolve_workspace_root()`.
2. Varre subdiretórios sob `workspace_root` identificando pastas que contenham `.git`.
3. Para cada repositório:
   - Lê `origin` via `git remote get-url origin`.
   - Verifica se a árvore está limpa via `git status --porcelain`.
   - Verifica se há commits pendentes de envio via `git status -sb` (`[ahead `).
   - Se limpo e com commits à frente:
     Executa `cccp push` no diretório do repositório.
4. Emite relatório consolidado.

---

## 4. Critérios de Aceitação

1. `cmd_batch_push` não deve depender de `catalog.json` local ou caminhos fixos.
2. O binário `cccp` deve ser invocado para o envio de cada repositório elegível.
3. Repositórios sujos (`dirty`) continuam sendo pulados preventivamente para evitar perdas ou envios parciais.
4. Conformidade estrita (100%) no `cccp check --strict`.
