# Integração local após sincronização com upstream

**Alvo:** Project Zomboid 42.21.0, instalação original como referência. Esta integração permanece no fork local; não é uma publicação nem uma certificação de paridade integral.

## Fluxos conectados

- **Dano e aparência dos zumbis.** O cliente lê `IsoZombie.character.human_visual` diretamente, junto aos `ItemVisual` das roupas originais. O cache do `ZombieRenderers` é invalidado por alterações desses dados; o mesmo ator, suas animações e seu estado de combate continuam autoritativos. O compositor utiliza as máscaras de 18 regiões, `BloodOverlay`, `GrimeOverlay`, máscaras de furos, arquivos `BodyDmg` e a ordem de camadas indicada pelo Java/shaders instalados. As marcas de dano no corpo são renderizadas sob as roupas, não sobre elas.
- **Definições de dano por corte.** Os cinco `ClothingItem` distintos usados pelas seis entradas comuns de `DamageModelDefinitions.lua` são carregados do XML original durante a inicialização. A simulação mantém seus sorteios originais; não há gerador paralelo de dano no renderer.
- **Danos de zumbis ao mundo.** Alterações admitidas de saúde de portas, quebra de janelas/vidros e tábuas de barricadas são acumuladas como `LiveThumpBatch`. O lote verifica identidade e estado dos objetos antes de editar os chunks. No modo assíncrono, a aplicação ocorre no `WorldStreamer`, com snapshot FIFO seguido da confirmação `ThumpResult`; o cliente só libera o próximo tick da AI após aceitar a publicação da cena, colisão e renderização/FBO. Remoções reindexam alvos existentes. O modo síncrono aplica e reconstrói a mesma cena.
- **Compatibilidade com a implementação do fork.** O renderizador animado de personagens, equipamento/roupas, UI Lua, persistência de itens e controlador de combate existentes permanecem no lugar. Nenhuma segunda AI é introduzida.

## Delimitação técnica

O objetivo deste recorte é conectar efeitos **já admitidos e verificáveis**, não substituir as partes ainda ausentes do port. A destruição final de portas e os respectivos itens caídos ainda exigem os registros nativos completos de drops e sua apresentação/persistência; o caminho admite falha explícita. Metais, certos alarmes, vidro anexo e outros objetos de `thump` fora do subconjunto verificado continuam limitados. Sangue no chão/parede e cadáveres no mundo não estão renderizados por esse fluxo. Cabelo/barba animados, tonalização por ferimento, remendos de roupas e shaders especiais não têm paridade visual completa. A composição CPU segue shaders e assets originais, mas **não foi comparada byte a byte a um FBO OpenGL do Java**.

A integração da população nativa está em desenvolvimento; simulação de interiores, iluminação, áudio, modding e rede permanecem parciais. Os números de progresso em `site/progress.json` são estimativas ponderadas de cobertura funcional, não certificação de compatibilidade.

### População de zumbis no cliente

O cliente antes iniciava `World::new(1, player, ..., 40, 20)` em todas as execuções: quarenta posições aleatórias num raio de vinte tiles, inteiramente independentes da distribuição do PZ. Os zumbis recebiam `IsoZombie` e IA nativos **depois** dessa escolha, mas isso não validava sua posição ou quantidade. Para não representar uma distribuição inventada como gameplay fiel, a execução padrão não gera mais esses quarenta zumbis. `--diagnostic-zombies` reativa explicitamente o cenário sintético para ensaios de combate; `--no-zombies` continua disponível e é incompatível com essa opção.

Em mundos novos, o cliente usa a biblioteca instalada `libPZPopMan64.so`, não uma reimplementação de sua distribuição. `native/population_bridge.rs` hospeda as chamadas JNI originais em uma JVM fornecida pelo jogo; somente três classes pequenas da ponte são carregadas, sem executar o cliente Java ou o servidor original. A ponte é compilada com `javac` (ou `PZ_JAVAC`) e usa um cache temporário privado com `Core.noSave=true`. O recorte foi verificado em Linux x86_64.

O processamento nativo respeita a cadência de 100 ms e os predicados `n_shouldWait` originais, amostrados nos ticks do cliente. A comunicação ainda é síncrona. Um watchdog encerra e invalida a JVM auxiliar em falhas de protocolo ou timeout (10 s por chamada, 120 s na inicialização); no encerramento normal a ponte solicita a parada nativa e aguarda até 2 s antes de recorrer ao encerramento forçado. Esses limites evitam repetir chamadas sobre um estado de população incerto, mas não garantem latência de frame.

`desktop_population.rs` transmite os limites do metagrid, arquivos `chunkdata`, intensidades ajustadas de `LotHeader`, opções de sandbox e nomes persistentes de outfits. `scene/population_geometry.rs` projeta os cinco bits de `MapCollisionData` das squares reais. O cliente envia eventos de carregamento, remoção e alterações de colisão, recebe os registros nativos de 33 bytes, admite atores `IsoZombie` Rust e registra seus IDs na biblioteca. Ao descarregar um ator, devolve sua posição/estado/path ao sistema nativo e desregistra a instância real; ao retornar à área, os mesmos IDs podem ser readmitidos. Ruídos de jogador com raio original >= 50 são repassados ao sistema virtual. A lista diagnóstica artificial continua exclusiva de `--diagnostic-zombies`.

O ciclo de interiores usa os eventos de chunks e `FBORenderCell.checkSeenRooms` realmente disponíveis, com `VirtualZombieManager` portado. Quando o algoritmo exige `IsoGridSquare.isSeen` fornecido por `LightingJNI`, o spawn fica explicitamente adiado; não se substitui esse bit por distância/LOS. A integração ainda não lê/escreve `zpop` de saves do usuário, não oferece paridade da ordem global de RNG, não implementa todas as variantes de roupa/estados especiais e não certifica a distribuição completa do Java. Saves existentes não recebem uma população nova artificial. A migração/ressurgimento em longo prazo, desempenho de gameplay e outras plataformas ainda necessitam validação.

Provas reproduzíveis: `python3 tools/population_bridge/probe.py "$PZ_ROOT"` verifica geração e virtualização da biblioteca original em uma célula; `PZ_ROOT=... cargo test -p zomboid-client original_native_population_streaming -- --ignored --nocapture` verifica a integração do metagrid e atores Rust em uma janela real de streaming. A contagem nativa pode variar entre execuções; o teste preserva identidade, não um número inventado ou fixo de spawns.

## Evidências para revisão

- Compilação: `cargo check -p zomboid-engine -p zomboid-scene -p zomboid-client --all-targets`.
- Regressões: `cargo test -p zomboid-engine --lib`, `cargo test -p zomboid-scene --lib`, `cargo test -p zomboid-client` e `cargo test -p zomboid-engine --test oracle_hashes`.
- Fixtures com a instalação 42.21.0 (`PZ_ROOT`): `original_zombie_window_thump_publishes_scene_collision_and_fbo`, `original_zombie_window_thump_async_fifo_publication`, `original_blood_and_hole_masks_are_present`, `original_zombie_outfit_uv_and_trousers` e `original_body_damage_texture_respects_clothing_visibility`.

Os testes de cena que leem `TileDefs` do jogo requerem `PZ_ROOT` ou `DEADOXIDE_GAME_ROOT`; falhas por ausência da instalação não são divergência de simulação. Não atualizar oráculos/goldens sem comparação independente com o Java original.
