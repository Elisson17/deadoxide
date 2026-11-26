# DeadOxide: resumo para continuar no Claude Code

> Arquivo local de passagem de contexto. **Não commitar.**

## O projeto

- DeadOxide (zomboid-rs) é um port em Rust do Project Zomboid 42.21 (build Steam 25485521). Ele roda sobre a instalação
  do próprio jogador.
- Método do projeto, descrito no `CLAUDE.md`: portar o Java decompilado classe por classe e provar cada passo com
  `sh tools/oracle.sh <caso>`. Esse script compara o original rodando sem janela com o port, byte a byte.
- Upstream: `deadoxide-rust/deadoxide`, licença MIT. Mantenha o `LICENSE`.

## Onde está cada coisa

| O quê | Caminho |
|---|---|
| Checkout principal | `~/Documentos/projects_private/project_zomboid_rust`, na branch `main` |
| Worktree do port do menu | `~/.local/share/Steam/steamapps/common/ProjectZomboid/projectzomboid/zomboid-rs` (branch `feat/main-menu-port`). Precisa ficar dentro da pasta do jogo, porque o `oracle.sh` procura o jogo em `..`. Para trabalho novo, crie outro worktree a partir da `main` |
| Jogo | `~/.local/share/Steam/steamapps/common/ProjectZomboid/projectzomboid` |
| **Projeto próprio, privado (remoto `origin`)** | `git@github.com:Elisson17/project_zomboid_rust.git` (https://github.com/Elisson17/project_zomboid_rust). A `main` já tem o launcher Linux e o port do menu |
| DeadOxide original (remoto `upstream`) | `https://github.com/deadoxide-rust/deadoxide.git`, só para buscar novidades: `git fetch upstream` |
| Fork público (remoto `fork`) | `git@github.com:Elisson17/deadoxide.git`, mantido só por causa da PR #4 |

O clone foi "desraso" com `git fetch --unshallow`, então o histórico está completo.

## Branches

A `main` do `project_zomboid_rust` é a `main` do DeadOxide (9668c05) com dois merges: `fix/launcher-linux-steam` e
`feat/main-menu-port` (merge 97b31ad). Depois do merge, os testes do launcher (7) e do engine (77) passaram. As
branches abaixo continuam lá como histórico.

- **`fix/launcher-linux-steam`:** o launcher funcionando no Linux. É a PR #4 no upstream, aberta e ainda sem revisão.
  - `find_game` acha o Steam do Linux (nativo, `~/.steam` e Flatpak), lendo também o `libraryfolders.vdf`.
  - `play_original` usa `jre64/bin/java`, `natives/` e `:` no Linux.
  - CI com um job Linux que gera `deadoxide-linux-x64.tar.gz`.
- **`feat/rust-main-menu`:** um menu imitação feito à mão, com a legenda "R U S T   E D I T I O N" debaixo do logo.
  - Não segue o método do projeto. Fica guardado e não deve ir para PR.
  - Para abrir: `PZ_ROOT=<jogo> sh menu.sh`.
- **`feat/main-menu-port`:** o port de verdade do menu original, sem janela (headless). São 29 commits.
  - Spec: `docs/superpowers/specs/2026-11-23-main-menu-port-design.md`
  - Plano: `docs/superpowers/plans/2026-11-23-main-menu-port.md`

## O que a fatia do menu fez (`feat/main-menu-port`)

- **`org.lwjglx.input.Keyboard.initKeyNames`:** portado, com os nomes das teclas iguais aos do original.
- **`GlChecksAgent` (sonda do original, só no luagame):** faz uma chamada de OpenGL sem contexto lançar a
  `IllegalStateException` do próprio LWJGL, em vez de derrubar a JVM.
  - Com isso, o original monta o menu inteiro sem janela, porque ele mesmo captura esses erros.
- **Portados do Java, literalmente:**
  - `JoypadButton.getButtons`, `JoypadAxis*`, os `findBindings` dos controles, `Input.getControllerCount`/`getController`
  - `typeof`, `LogSeverity`, `DebugType.printStackTrace` (parcial, só o log)
  - `Core.setOptionActiveController`, `Core.getMpTextColor` (mesma ordem de `Rand.Next`)
  - `triggerEvent`, `SurvivorFactory.CreateSurvivor`
  - o construtor de `UI3DModel` e `UIManager.toTop`
- **Corte documentado em `zombie.ui.UI3DModel.setState`, igual nos dois lados:** a sonda e o `pz-dump` lançam
  `RuntimeException("slice cut: ...")` nesse ponto.
  - Depois dele, o menu precisa do AnimatedModel e de mais uns 100 métodos, listados no COMPATIBILITY.md.
- **Idioma:** a sonda do original roda com `-Duser.language=en -Duser.country=US`, porque esta máquina está em pt_BR e o
  port usa `en` fixo.
- **Oracle no Linux:**
  - idênticos: `luagame` 228.482 linhas, `luaboot` 155.934, `luaclient` 146.715, `luaload` 104.755, `luaserver`
    271.055, `translator` 119.451;
  - `sandbox` não roda aqui, porque falta o save do autor.
- **Revisões:** uma por tarefa e uma final da branch inteira, sem nada crítico em aberto. As observações menores
  estão em `.superpowers/sdd/2026-11-23-main-menu-port/` dentro do worktree, fora do git.

### Pendências para quem integrar no upstream (precisa do macOS do mantenedor)

- ~~Regenerar `tests/golden/engine/*.sha256`~~ (resolvido em 2026-11-26): os hashes agora são por sistema,
  `tests/golden/engine/<caso>.<os>.sha256` (`windows`, `linux`, `macos`); os antigos do macOS viraram `.macos.sha256`.
  No Linux, rode `sh tools/oracle.sh <caso>` para gerar os `.linux.sha256`; o `oracle_hashes` pula o caso que ainda
  não tem hash do sistema.
- Regenerar `exposed_table.rs` a partir de uma medição feita no macOS. As entradas `LogSeverity` e `UI3DModel` foram
  medidas no Linux e encaixadas à mão; há um aviso no topo do arquivo.
- Rodar o caso `sandbox`.
- Não vêm desta branch: o `cargo fmt` acusa `launcher/src/lib.rs` no `main`, e o clippy dá 25 lints, que já existiam.

## Ambiente para o oracle (local, não commitar)

```bash
source ~/Documents/Codex/2026-11-23/referenced-chatgpt-conversation-this-is-an/outputs/ativar-ambiente.sh   # JDK 25, cargo, PZ_ROOT, PZ_JRE
export PZ_NATIVES=$PZ_ROOT/natives
```

- O `oracle.sh` passa `--enable-final-field-mutation`, uma flag que só existe no JDK 26. Aqui foi usado um wrapper
  `java` que remove essa flag; ele ficava em `/tmp/claude-1000/javawrap/java` e pode ter sumido.
- Os hashes que o oracle grava são do sistema em que ele rodou (`<caso>.<os>.sha256`) e podem ser commitados.

## Como rodar o launcher e iniciar o jogo por ele no Linux

A `main` do `project_zomboid_rust` já tem o suporte a Linux (o `main` do DeadOxide original não tem).

1. Dependências de sistema (as mesmas do CI):
   ```bash
   sudo apt-get install -y libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev libxcb-shape0-dev libxcb-xfixes0-dev libegl1-mesa-dev libclang-dev cmake pkg-config
   ```
2. Compilar e abrir. O `cargo` fica em `~/.cargo/bin`, que já está no `~/.zshrc`. Os 7 testes do launcher passam:
   `cargo test --release -p deadoxide-launcher`.
   - A pasta foi renomeada de `deadoxide` para `project_zomboid_rust`. Se algum teste ou binário reclamar de
     "No such file" com o caminho antigo, rode `cargo clean -p <pacote>`, porque os binários guardam o caminho em que
     foram compilados.
   ```bash
   cd ~/Documentos/projects_private/project_zomboid_rust && git switch main && cargo run --release -p deadoxide-launcher
   ```
   - Se ele não achar o jogo:
     `PZ_ROOT=~/.local/share/Steam/steamapps/common/ProjectZomboid/projectzomboid cargo run --release -p deadoxide-launcher`.
3. No launcher, escolha o modo **Original** e clique em **Play**. Ele roda:
   ```
   <jogo>/jre64/bin/java --enable-native-access=ALL-UNNAMED --add-exports=java.base/jdk.internal.misc=ALL-UNNAMED \
     -Xmx3072m -XX:+UseZGC -Djava.library.path=natives/ -cp .:projectzomboid.jar zombie.gameStates.MainScreenState \
     -nosteam -cachedir=<jogo>/zomboid-rs/profile
   ```
   - O jogo abre num perfil separado, `<jogo>/zomboid-rs/profile`, sem mexer nos seus saves reais.
   - **Não verificado:** nesta sessão só testei o `find_game` (ele achou o jogo). O clique em Play no Linux ainda não foi
     testado. Se der erro, compare com os argumentos do `ProjectZomboid64.json` do próprio jogo.
4. O modo **Port** chama o `zomboid-client` em Rust. Antes, compile o cliente com
   `cargo build --release -p zomboid-client`. **Hoje ele abre direto no mapa experimental**: ainda não passa pelo
   logo nem pelo menu (veja "O que fazer a seguir").

## Como testar o menu portado (sem janela)

O teste compara o original com o port, byte a byte. Ele precisa rodar no worktree dentro da pasta do jogo:

```bash
cd ~/.local/share/Steam/steamapps/common/ProjectZomboid/projectzomboid/zomboid-rs && source ~/Documents/Codex/2026-11-23/referenced-chatgpt-conversation-this-is-an/outputs/ativar-ambiente.sh && export PZ_NATIVES=$PZ_ROOT/natives PATH=$HOME/.local/share/pz-javawrap:$PATH && sh tools/oracle.sh luagame luaboot luaclient; git checkout -- tests/golden/engine/
```

- Esperado: três linhas `OK`, sendo a do luagame `OK   luagame: 228482 lines identical`.
- O wrapper `~/.local/share/pz-javawrap/java` chama o `jre64/bin/java` do próprio jogo e remove a flag
  `--enable-final-field-mutation`, que só existe no JDK 26.
- Para ver a árvore do menu que o port montou: `grep -n '^UI' target/oracle/luagame.rust.txt | head -50`.
- O worktree está na branch `feat/main-menu-port`. Para trabalho novo, crie um worktree a partir da `main`, também
  dentro da pasta do jogo.

## O que fazer a seguir: o fluxo do launcher até o menu portado

**Objetivo:** clicar em **Play** no modo **Port** e ver a mesma sequência do jogo original: o logo da Indie Stone (e
o aviso de saúde), depois o menu principal original desenhado pelo port, e, no menu, o botão que leva ao mundo
experimental.

**Hoje:** o menu original só é **montado** em memória, provado idêntico ao original até o corte em
`UI3DModel.setState`. Nada disso é desenhado, e o Play do modo Port vai direto para o mapa.

Cada passo abaixo é uma fatia própria, feita com o método do projeto: portar do decompilado, provar com oracle ou
screenshot, documentar no COMPATIBILITY.md. Uma branch e um worktree por fatia.

1. **Testar o Play do launcher no modo Original, no Linux** (passo 3 da seção do launcher) e corrigir na `main` o que
   falhar.
2. **Desenho do menu.** Fazer o cliente Rust desenhar a árvore que o `MainScreen.lua` monta: portar
   `UIElement.render`, `DrawTexture*`, `DrawText*`, o `SpriteRenderer` e as fontes AngelCode, a partir do decompilado.
   - Prova: screenshot do jogo real (skill `zomboid-oracle`, perfil isolado) comparado com `zomboid-ctl imgdiff`, na
     mesma resolução.
   - É a fatia que faz o menu original aparecer na tela pela primeira vez.
3. **Input e loop de frames.** `OnFETick`, mouse e teclado no menu, para os botões responderem como no original.
4. **Avançar o corte**, para o menu ficar completo: AnimatedModel/AdvancedAnimator (o `UI3DModel.setState`),
   IsoSurvivor, `setSurvivorDesc` e HumanVisual, UITextBox2, os presets de sandbox, UIWorldMap e os demais (são cerca de
   100 métodos, listados e agrupados no COMPATIBILITY.md).
5. **Telas antes do menu:** o logo da Indie Stone e o aviso de saúde. No original são estados de jogo em Java
   (`zombie.gameStates`: ver qual estado mostra o logo e a ordem até o `MainScreenState`). Portar com a mesma prova
   por screenshot.
6. **Ligar no launcher:** o modo Port abre o cliente na sequência logo → aviso → menu, em vez de ir direto para o
   mapa.
7. **Botão de jogar dentro do menu → mundo experimental.** No original, esse caminho passa pela criação de
   personagem e pelo carregamento do mundo. No início, o botão pode levar ao mapa experimental que o cliente já mostra,
   **identificado como experimental**. Depois, o caminho real vai sendo portado.

O menu imitação da branch `feat/rust-main-menu` **não** faz parte desse fluxo: ele não segue o método do projeto. Se
a legenda "Rust Edition" voltar, ela entra como uma camada separada desenhada por cima do menu original, sem mudar o
Lua nem os assets.

Regras pessoais: mensagem de commit em uma linha, sem corpo e sem assinatura do Claude. Nada de push sem você pedir.
O projeto agora é próprio: o trabalho vai para o `origin` (`project_zomboid_rust`), e não se abrem mais PRs no
DeadOxide. As pendências de macOS listadas acima viram limitações conhecidas: os hashes de referência podem ser
regenerados no Linux (`sh tools/oracle.sh` reescreve os `.sha256`), se você quiser que a suíte completa passe aqui.
