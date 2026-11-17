# Especificação — Ticket #26: Indexação de delivery.toml e Despacho kn

## 1. Contexto e Motivação
Com a adoção do modelo declarativo `.gost/delivery.toml` no ecossistema, os repositórios passam a especificar suas próprias frentes de entrega (binários, artefatos, mobile, sites, serviços) de forma descentralizada.
O Gossnab (`gossnabd` e `gn`) deve:
1. Detectar e inspecionar `.gost/delivery.toml` durante o `gn catalog scan`.
2. Registrar no catálogo e nos modelos os alvos de entrega suportados (`has_delivery: bool`, `delivery_targets: Vec<String>`).
3. No webhook de `package: created`, caso o repositório local possua `.gost/delivery.toml`, despachar `kn delivery <workspace_dir>` em vez do `kn dispatch` legado.

## 2. Contrato de Dados
Em `CatalogEntry`:
- `has_delivery: bool` (default `false`)
- `delivery_targets: Vec<String>` (default vazio, ex: `["binaries", "sites"]`)

## 3. Fluxo de Despacho
Ao receber evento `package: created`:
1. Consulta no catálogo / workspace se o app possui repositório com `.gost/delivery.toml`.
2. Se possuir: dispara assincronamente `kn delivery <repo_path> --channel <channel> --version <version>`.
3. Se não possuir: faz fallback transparente para `kn dispatch <app> <version> --channel <channel>`.

## 4. Árvore de Decisão Técnica (Natasha)
- **Por que `kn delivery <repo_path>` quando houver `delivery.toml`?**
  Porque o `delivery.toml` é a SSOT do repositório. O Gossnab não precisa reimplementar toda a lógica de parsing e despacho do Kombinat; ele apenas delega para o executor especialista passando o workspace.
- **Por que manter fallback para `kn dispatch`?**
  Para manter retrocompatibilidade com pacotes ou repositórios legados que ainda não possuem `.gost/delivery.toml`.
