# Spec 92 — `gn new`: o rito do Dia Zero (verificar, iniciar, `cccp start`, anatomia)

> Ticket: gossnab#92 (pacote de revisão da norma, macro lumen/gost#50)
> Grupo Dia Zero: critérios em lumen/gost#59, rito em lumen/gosplan#20,
> contrato do start em lumen/cccp#209 (spec-209 naquele repo).
> Emenda 14747 neste ticket: parâmetros obrigatórios e verificação
> prévia do ticket de inauguração.

## Problema

O `gn new` atual inverte o rito decidido: grava a anatomia primeiro e,
com `--remote`, **cria ele mesmo** o repo na forja e o ticket de
gênese — quando a ordem normativa é a operadora criar o repo e abrir o
ticket de inauguração **antes**, e o `gn new` apenas executar o rito
local sobre esse fato verificado. Sem a verificação prévia, o fluxo
nasce sobre um ticket que pode não existir, e o `cccp start` — que
abre o ciclo do ticket — nunca é invocado.

## Desenho

### Ordem do rito (`scaffold::run_day_zero`)

1. **Parâmetros obrigatórios resolvidos**: nome, forja (host) e
   norma/perfil. Ausência é erro nomeado, sem criar nada:
   `ERR_DAYZERO_FORGE_REQUIRED`, `ERR_DAYZERO_PROFILE_REQUIRED`.
   (Na CLI, parâmetro ausente é **perguntado** no terminal; em modo
   não interativo, a ausência é o erro acima.)
2. **Perfil válido**: `resolve_profile_url` precisa render uma URL
   `http(s)`; qualquer outra coisa é `ERR_DAYZERO_PROFILE_INVALID`.
3. **Verificação prévia do ticket de inauguração** — antes de qualquer
   ação local (nem o diretório de destino é criado):
   - número: `genesis_ticket` (padrão 1; parâmetro opcional para
     quando a inauguração não é o #1);
   - a forja responde e o ticket não existe →
     `ERR_DAYZERO_TICKET_NOT_FOUND` (com o detalhe da forja);
   - o ticket existe mas não está aberto →
     `ERR_DAYZERO_TICKET_CLOSED`.
4. **Init local sem arquivos**: cria o diretório e roda
   `git init -b main` — nenhum arquivo gravado ainda.
5. **`cccp start <ticket> --forge <host> --repo <dono/nome>`**
   (contrato do cccp#209). Falha é fatal:
   `ERR_DAYZERO_START_FAILED`, e o diretório criado no passo 4 (que
   contém só `.git`) é removido — sem estado parcial silencioso.
6. **Anatomia**: só agora os escritores existentes
   (`write_gost_anatomy`, `write_common_files`, `write_stack_files`)
   gravam os arquivos, sobre a branch que o start abriu — a ordem é
   verificável pelo histórico: a branch do ticket é anterior ao
   primeiro arquivo.
7. **Origin**: `origin` aponta para a URL SSH do repo que já existe
   na forja (`build_ssh_remote_url`).
8. **Pós-passos** (avisos, não fatais, comportamento existente):
   `cccp gost setup`, hooks, ingest no catálogo e registro de webhook
   quando há servidor Gossnab configurado.

### Costuras

- `ScaffoldOptions` ganha `forge_host: Option<String>` e
  `genesis_ticket: u64` (padrão 1). `remote`/`private` permanecem no
  struct e na CLI por compatibilidade de parse, sem efeito de criação.
- `run_day_zero(opts, &DayZeroDeps)` recebe as dependências injetáveis:
  `check_ticket` (produção: `ForgeClient::fetch_single_issue`) e
  `run_start` (produção: executa o `cccp start` do contrato e trata
  falha como fatal — diferente do `run_cccp_step`, que só avisa).
- `scaffold_repository` é decomposto em `init_local_repo` +
  `write_anatomy`, sem mudança de comportamento — os testes
  existentes de scaffold seguem valendo, e o `run_day_zero` reusa as
  mesmas peças.
- `provision_remote_day_zero` (que criava repo e ticket) é
  **aposentada**: o `gn new` não cria repo nem ticket — verifica os
  que a operadora criou. A parte de catálogo/webhook vira o pós-passo
  `finish_remote_day_zero`.
- CLI: `NewArgs` ganha `--forge <host>` e `--genesis-ticket <n>`;
  `--remote`/`--private` seguem aceitos, com aviso de legado impresso
  quando usados. O handler pergunta forja e perfil quando ausentes e
  o stdin é um terminal.

### Alternativas recusadas

- **Manter a criação de repo/ticket atrás de uma flag**: dois ritos
  concorrentes para o mesmo comando foi exatamente a confusão que o
  ticket registra ("ela e a AGY nunca se entenderam neste fluxo").
  Um rito só, verificável.
- **Confiar no `cccp start` para verificar o ticket e pular a
  verificação própria**: o contrato do start verifica, mas tarde
  demais na ordem errada — a emenda exige a verificação do gn new
  **antes de qualquer ação**, inclusive do init local.
- **Biblioteca de prompts (inquire/dialoguer)**: dependência nova
  para duas perguntas; `read_line` sobre stdin resolve, com o
  fail-fast nomeado fora do terminal.

## Testes (`tests/day_zero_test.rs`)

Com dependências falsas que gravam a ordem das chamadas:

1. Fluxo completo: check → start → anatomia; no instante do start, o
   `.git` existe e nenhum arquivo de anatomia existe; ao fim, a
   anatomia está gravada, a branch ativa é a que o start criou e o
   `origin` é a URL SSH esperada.
2. Ticket inexistente → `ERR_DAYZERO_TICKET_NOT_FOUND` e o diretório
   de destino **não** é criado.
3. Ticket fechado → `ERR_DAYZERO_TICKET_CLOSED`, idem.
4. Sem forja → `ERR_DAYZERO_FORGE_REQUIRED`; sem perfil →
   `ERR_DAYZERO_PROFILE_REQUIRED`; perfil inválido →
   `ERR_DAYZERO_PROFILE_INVALID` — sempre sem criar o destino.
5. Falha do start → `ERR_DAYZERO_START_FAILED` e o diretório criado
   é removido.
6. `genesis_ticket = 7`: é o número 7 que é verificado e passado ao
   start.
