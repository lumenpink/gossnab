# Changelog

## [Unreleased]

- chore(#69): atualizar `DEFAULT_PROFILE_VERSION` do `gossnab new` de `2.2.0` para `2.3.0` após publicação da cascata Lilya `2.3.0`.
- feat(#67): incorporar monitor interativo de CI (`gossnab catalog top` / `repo monitor`), `add`, `remove` (`--delete-dir`), `alias`, filtros avançados (`--dirty`, `--unpushed`, `--ci`, `-t`, `--sort`, `-r`) e `update-tickets` no `gossnab catalog`.
- feat(#66): atingir paridade funcional no `gossnab divan` com seleção `-r/--repo` ou posicional, provedor `local`, `--direct`, `--comment <id>`, `--dry-run`, editor embutido (`crossterm`) e recuperação `retry/edit/abort`.
- feat(#65): adicionar `--remote` e `--private` em `gossnab new` para executar o Protocolo do Dia Zero remoto (criação na Gambi, `origin` SSH, Ticket #1 de gênese, registro no catálogo SSOT e webhook).
- feat(#68): adicionar subcomandos `gossnab forge` (`detect`, `issues`, `prs`), fechamento em lote em `gossnab ticket close <id1> <id2>...`, corrigir filtro `pull_request: null` no parser de issues do Forgejo e omitir `labels` vazias/não-numéricas em `create_issue`.
- feat(#64): reescrever `gossnab new` (`init`) para anatomia GOST v3 e perfil Lilya 2.2.0 com `.gost/profile.toml` como SSOT e integração com `cccp gost setup` e `cccp hook --install`.
- feat(#31): adicionar painel web embutido de CD (`GET /`), endpoints de histórico/detalhes de dispatches (`/api/v1/dispatches` e `/api/v1/dispatches/:id`), captura sanitizada de logs do Kombinat e alinhamento do teste de conformidade de container com `.gost/delivery.toml`.
