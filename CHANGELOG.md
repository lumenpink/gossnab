# Changelog

## [Unreleased]

- feat(#64): reescrever `gossnab new` (`init`) para anatomia GOST v3 e perfil Lilya 2.2.0 com `.gost/profile.toml` como SSOT e integração com `cccp gost setup` e `cccp hook --install`.
- feat(#31): adicionar painel web embutido de CD (`GET /`), endpoints de histórico/detalhes de dispatches (`/api/v1/dispatches` e `/api/v1/dispatches/:id`), captura sanitizada de logs do Kombinat e alinhamento do teste de conformidade de container com `.gost/delivery.toml`.
