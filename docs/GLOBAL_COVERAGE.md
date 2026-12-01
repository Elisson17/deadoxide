# Cobertura global do Deadoxide — auditoria de 2026-12-01

**Referência:** Project Zomboid 42.21.0, world/save v249, decompilação local e arquivos Lua/scripts da instalação original. **Estado Rust auditado:** `cab6f15d70f7748e4114fcb19dc2d46ba7db78bf` **mais** alterações já preparadas no working tree para portas, locks e containers aninhados. Esta é uma auditoria do jogo **inteiro**, não uma extrapolação do índice de personagem `48/104`.

## Resultado e interpretação

**Índice global conservador de implementação executável: 50,5 / 200 = 25,25% (aproximadamente 25%).** São 50 domínios de funcionalidades, avaliados de zero a quatro e com o mesmo peso. Esse índice é uma **estimativa manual de cobertura**, não uma medição exata de porcentagem de métodos do original, conformidade de todos os comportamentos, quantidade de trabalho restante ou probabilidade de rodar uma sessão completa. A precisão da divisão é aritmética, **não** uma margem de erro científica; pequenas diferenças como 25,25% versus uma porcentagem externa de 25,6% são irrelevantes sem metodologia idêntica.

Escala: **0** = nenhum fluxo jogável integrado; **0,5** = infraestrutura/dado/oráculo verificado mas essencialmente isolado, ou integração vestigial; **1** = fluxo jogável pequeno, incompleto; **2** = subfluxo controlado de ponta a ponta com regressões; **3** = fluxo principal já jogável e confrontado com original, ainda não completo; **4** = paridade funcional daquela área amplamente verificada, sem lacunas importantes. Meios pontos registram casos intermediários. Se há código de dados sem gameplay, o escore fica no máximo 0,5. Não foi atribuída nota 4 a nenhuma área.

Uma classe Rust, um carregador de asset, um método citado em comentário, um teste unitário, uma fixture Java/Rust e uma interação executada no desktop têm graus de evidência **diferentes**. Esta tabela privilegia o último. A classificação deve ser revisada após cada novo fluxo integrado real; não aumentar a nota pela quantidade de arquivos adicionados.

| # | Domínio funcional global | Nota /4 | Evidência atual e limite decisivo |
|---:|---|---:|---|
| 1 | Mapas, lotheaders, tiles e propriedades | 3 | `iso/lot_header.rs`, `iso/map_files.rs`, tiledefs e oráculos de mapas; conteúdo real alimenta a cena; mods e todos os efeitos incompletos |
| 2 | Carregamento de chunks e objetos nativos | 3 | `iso/cell_loader.rs`, `iso/iso_chunk.rs`, `scene.rs`; chunks reais e objetos com testes diferenciais; subclasses ainda limitadas |
| 3 | Geração procedural de mundo novo | 0,5 | `iso/worldgen/` e oráculos `wg*` cobrem muitos cálculos; fluxo original completo de novo mundo jogável não demonstrado |
| 4 | Erosão, vegetação dinâmica e estações aplicadas | 0 | `erosion/` tem lógica e probes isolados; simulação dinâmica completa na sessão do cliente não demonstrada |
| 5 | Streaming e residência de chunks | 2,5 | `iso/streaming_window.rs`, `scene/async_stream.rs`, cache; unload/reload e snapshots reais; ciclo completo do mundo não idêntico |
| 6 | Salas, edifícios, zonas e mapas internos | 2 | `iso/iso_meta_grid.rs`, `iso/map_zone.rs`; geometria e identidade de save; uso dinâmico de zonas incompleto |
| 7 | Colisão, geometria e obstáculos residentes | 2 | `iso/iso_grid_square.rs`, `scene/context_path.rs`, mover; regressões reais e veículos estáticos; física/dinâmica incompletas |
| 8 | Mutação física de objetos do mundo | 1,5 | Portas, janelas, móveis e barricadas com worker/stream/save; muitos objetos e ações especiais faltam |
| 9 | Clima, tempestades e meteorologia em execução | 0 | `iso/weather/` e `map_t.bin` portam dados/formulações; ciclo meteorológico visual e gameplay não integrado |
| 10 | Eventos aleatórios, histórias e mundo emergente | 0 | `randomizedWorld` e população de eventos não possuem loop equivalente jogável |
| 11 | Renderização de sprites e câmera isométrica | 2,5 | `client/main.rs`, `shader.wgsl`, cena e fontes reais; paridade visual exata não demonstrada |
| 12 | Profundidade GPU, páginas e FBO de chunks | 2,5 | `world_fbo.rs`, `gpu_pages.rs`, `world_depth.rs`; traces GPU reais; cutaways/água/iluminação diferem |
| 13 | Importação de modelos e animações originais | 1,5 | `native/assimp/` e animações originais; oráculos de arquivos e uso do Human; não equivale à composição geral na cena |
| 14 | Renderização de personagens e roupas visuais | 1,5 | `character_renderer.rs`, `equipment_visual.rs`; masculino e acessórios limitados; roupas/mascaras/personagens faltam |
| 15 | Iluminação dinâmica, sombras, telhados e cutaways | 0,5 | `client/light.rs` e visibilidade parcial; componentes originais de lighting e cutaway ainda ausentes |
| 16 | UI de gameplay, inventário, menus e HUD | 1 | `lua/ui_runtime.rs`, `client/lua_inventory.rs`; menus e inventário nativos de Lua em escopo limitado; HUD e outras telas faltam |
| 17 | Entrada, opções e controle | 1,5 | Keyboard/mouse, WASD, aim/context e janela; remapeamento, gamepad e bloqueios completos faltam |
| 18 | Música, FMOD, som espacial e ruído do mundo | 0 | `fmod/` e `audio/` interpretam dados; emissão real ligada ao gameplay e percepção sonora não demonstradas |
| 19 | Criação, identidade, profissão e personagem | 1 | `survivor_factory.rs`, `iso_player.rs`; instância controlada; criador completo e profissões não integrados |
| 20 | Ciclo de player, componentes e estados | 1,5 | `player_runtime.rs`, `player_controller.rs`; subconjunto pre/update/post; ECS e callbacks completos não integrados |
| 21 | Movimento, animação, sneak, mira e queda | 2,5 | Controller Human/root motion e testes de asset; muitas interações, armas e estados continuam faltando |
| 22 | Contexto, portas, janelas e travessias | 2 | Contextual door/lock staged, `player_window.rs`, cercas/cordas; abordagem residente real, não toda a navegação/ações |
| 23 | Equipamento, mãos, vestuário e aparência | 1 | `player_equipment.rs`, óculos, ferramentas e refs nativas; roupas, proteção, mochilas amplas e hotbar faltam |
| 24 | Fome, sede, fadiga, endurance e moodles | 1,5 | `player_endurance.rs`, necessidades e mudanças originais; faltam todos os modificadores, HUD e lifecycle |
| 25 | Lesões, doenças, tratamento e morte | 0,5 | `body_damage/`, vidro, queda e feridas isoladas; nenhum loop completo de doença/medicina/morte |
| 26 | Nutrição, temperatura, umidade e metabolismo | 0,5 | fórmulas e dados de `body_damage/`; integração metabólica/termal abrangente não demonstrada |
| 27 | Descanso, dormir e acelerar o tempo | 0 | matemática de fatigue isolada; nenhum sono/descanso real com móveis, estados e despertar |
| 28 | Skills, traits, XP, exercício e progressão | 0,5 | `skills/` e XP de soldagem restrito; evolução e exercícios completos não integrados |
| 29 | Scripts de itens, classes e registries | 2 | `scripting/item.rs`, `inventory/runtime/item.rs`; scripts e subclasses selecionadas; muitas classes originais não instanciáveis |
| 30 | Inventário, containers e transferências | 1,5 | `desktop_inventory.rs`, `runtime/container.rs`, `inventory_timed.rs`; ações cronometradas e duas bolsas nativas; geral incompleto |
| 31 | Comer, beber, preparar e cozinhar | 1 | `player_consumption.rs`, `player_drink.rs`; comidas/bebidas admitidas; cozinha, deterioração, preparos e recipientes faltam |
| 32 | Loot original, geração e distribuição de itens | 0 | scripts e tabelas são carregados; geração/rolagem original completa de loot no mundo não integrada |
| 33 | Receitas, crafting e fabricação | 0 | parsers originais de CraftRecipe/TimedAction; execução genérica, consumo e produção em entidades não integrados |
| 34 | Construção e desmonte de estruturas | 1,5 | janelas/portas/barricadas de madeira/metal verificadas, consumo/XP/save; sistema geral de construção ausente |
| 35 | Eletricidade, água, aparelhos, fogo e sistemas de entidades | 0 | `entity/components/` e parsers parciais, sem loop geral demonstrado de aparelhos/infraestrutura |
| 36 | Zumbis: AI, ataque, locomoção e morte em jogo | 0 | `iso_zombie_sp.rs`, `iso_zombie_hit.rs` possuem oráculos headless; cliente ainda usa marcadores e não o ciclo original de zumbis |
| 37 | População zumbi, spawn, migração e hordas | 0 | save e dados de densidade parcialmente portados; `popman` e população jogável original não integrados |
| 38 | Combate com armas, disparos, corpo a corpo | 0,5 | shove desarmado e primitivas originais; combate completo, armas, disparos, grapple e alvos reais faltam |
| 39 | Animais, criação, caça e reprodução | 0 | zonas e saves de animais são lidos; simulação/comportamento animal do jogo não integrado |
| 40 | Veículos, dirigir, física e mecânica | 0 | save de veículos e obstrução estática; direção, física, peças dinâmicas e manutenção não integradas |
| 41 | Agricultura, coleta e armadilhas | 0 | scripts/dados relacionados existem; gameplay completo dessas atividades não integrado |
| 42 | Pesca e ecossistema aquático | 0 | API isolada de abundance/chum, sem ciclo completo de pesca jogável |
| 43 | Rádio, TV, mídia e comunicação em gameplay | 0 | `radio/` lê scripts/saves e possui oráculos; aparelhos e transmissão ativa em cliente não integrados |
| 44 | Compilador e VM Kahlua/Lua | 2,5 | `org/luaj/`, `se/krka/` e loader original, comparações byte-idênticas em escopos; API geral do jogo ainda parcial |
| 45 | Lua do jogo, APIs expostas, eventos e mods ativos | 1,5 | `zombie/lua/` executa bootstrap shared/client/server e eventos limitados; amplo Java API e gameplay callbacks faltam |
| 46 | Persistência de mundo e chunks | 1,5 | `scene/native_transaction.rs`, `native_export.rs`; v249 e reinícios reais, formato/objetos não gerais |
| 47 | Persistência de player, equipamentos e inventário | 1 | `client/saved_player_keys.rs`; BLOBs aceitos pelo Java para classes controladas, não save completo original |
| 48 | Multiplayer, rede, chat, servidor e administração | 0 | `zombie/network/` é essencialmente suporte/serialização isolado; nenhum multiplayer operacional equivalente |
| 49 | Configuração, sandbox, traduções e modding | 0,5 | partes de Translator, Config e Lua; extensibilidade/mods live não compatíveis em geral |
| 50 | Ciclo da aplicação, menus gerais e mapa UI | 0,5 | launcher/client/web experimentais; não é o fluxo completo de telas/sessão/mapa do original |

## Agregação, sem extrapolar os números

| Família | Áreas | Pontos | Índice interno |
|---|---:|---:|---:|
| Mundo, mapas e ambiente | 1–10 | 14,5 / 40 | 36,25% |
| Renderização, UI e áudio | 11–18 | 11 / 32 | 34,38% |
| Personagem e sobrevivência | 19–28 | 11 / 40 | 27,50% |
| Itens, crafting e construção | 29–35 | 6 / 28 | 21,43% |
| Agentes e atividades do mundo | 36–43 | 0,5 / 32 | 1,56% |
| Lua, persistência, rede e plataforma | 44–50 | 7,5 / 28 | 26,79% |
| **Total de 50 domínios** | **1–50** | **50,5 / 200** | **25,25%** |

São pesos iguais **por domínio funcional**; é impossível inferir a proporção de linhas de código, horas faltantes ou valor percebido pelo jogador desse índice. Um resultado 25% **não** autoriza dizer que um quarto das interações do jogo são idênticas ao original. Se o requisito for contar **somente** funções inteiras que não tenham lacuna significativa de paridade, nenhum dos 50 domínios atualmente atinge a nota 4, portanto a porcentagem de sistemas *certificados integralmente completos* é zero. O projeto possui muitas partes reais funcionando, mas ainda é um port incompleto.

## Métricas estruturais independentes (não somar ao índice)

- O inventário local contém **3.432 arquivos `.java` decompilados**, **1.395 scripts `.lua`** e **1.004 arquivos de scripts `.txt`** na instalação original, e **734 arquivos Rust** no workspace `crates/`. Essas quantidades **não são denominadores comparáveis**.
- `docs/CLASS_LEDGER.md` registra na sua **última geração** **568/3.432 classes tocadas (16,55%)** e **2.180/46.318 nomes de métodos citados em comentários Rust (4,71%)**. É um **snapshot de rastreabilidade**, não uma medição corrente de métodos implementados ou de equivalência. Portes novos ainda não retratados no ledger não devem ser implicitamente classificados como ausentes.
- Os **48/104 (46,2%)** de `docs/PLAYER_COVERAGE.md` referem-se apenas a **26 áreas do personagem local**, com escala e escopo diferentes; não são porcentagem global. Os **25,6%** de uma referência externa só podem ser comparados após comprovar que ela usa os mesmos domínios, pesos, data e significado de conclusão.
- Oráculos Java/Rust que reproduzem bytes (por exemplo tiles, Lua, modelos, propriedades, saves) demonstram **equivalência nos cenários medidos**, não cobertura de todos os branches nem integração jogável. Os 22 goldens históricos amplos que diferem do hash armazenado ficaram idênticos entre o executável base e o atual; dois deles foram confrontados diretamente ao Java instalado. Os 22 goldens de interações selecionados passaram; não substituir essas afirmações por “toda a suite está verde”.

## Limites da auditoria

Esta é uma **estimativa de engenharia rastreável baseada em inspeção estática, histórico de provas e traces existentes**, não uma instrumentação exaustiva das chamadas do Java em todos os cenários. Algumas evidências são limitadas a fixtures headless; a sessão completa do jogo original não foi iniciada interativamente. Não regravar goldens, não contar TODOs como concluídos, não confundir um arquivo com um subsistema completo. Faixas de interpretação como **aproximadamente 20–30%** são qualitativas, não intervalos de confiança calculados. A ausência de cenários completos de zumbis, animais, veículos, crafting, combate e multiplayer é a principal razão de o índice global ficar muito abaixo do indicador local de personagem.

O script `tools/measure_global_coverage.py` recalcula as somas de cada família a partir desta tabela e verifica as contagens estruturais na árvore, sem editar os arquivos do projeto.
