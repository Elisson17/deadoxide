# Integração local após sincronização com upstream

**Alvo:** Project Zomboid 42.21.0, instalação original como referência. Esta integração permanece no fork local; não é uma publicação nem uma certificação de paridade integral.

## Fluxos conectados

- **Dano e aparência dos zumbis.** O cliente lê `IsoZombie.character.human_visual` diretamente, junto aos `ItemVisual` das roupas originais. O cache do `ZombieRenderers` é invalidado por alterações desses dados; o mesmo ator, suas animações e seu estado de combate continuam autoritativos. O compositor utiliza as máscaras de 18 regiões, `BloodOverlay`, `GrimeOverlay`, máscaras de furos, arquivos `BodyDmg` e a ordem de camadas indicada pelo Java/shaders instalados. As marcas de dano no corpo são renderizadas sob as roupas, não sobre elas.
- **Definições de dano por corte.** Os cinco `ClothingItem` distintos usados pelas seis entradas comuns de `DamageModelDefinitions.lua` são carregados do XML original durante a inicialização. A simulação mantém seus sorteios originais; não há gerador paralelo de dano no renderer.
- **Danos de zumbis ao mundo.** Alterações admitidas de saúde de portas, quebra de janelas/vidros e tábuas de barricadas são acumuladas como `LiveThumpBatch`. O lote verifica identidade e estado dos objetos antes de editar os chunks. No modo assíncrono, a aplicação ocorre no `WorldStreamer`, com snapshot FIFO seguido da confirmação `ThumpResult`; o cliente só libera o próximo tick da AI após aceitar a publicação da cena, colisão e renderização/FBO. Remoções reindexam alvos existentes. O modo síncrono aplica e reconstrói a mesma cena.
- **Compatibilidade com a implementação do fork.** O renderizador animado de personagens, equipamento/roupas, UI Lua, persistência de itens e controlador de combate existentes permanecem no lugar. Nenhuma segunda AI é introduzida.

## Delimitação técnica

O objetivo deste recorte é conectar efeitos **já admitidos e verificáveis**, não substituir as partes ainda ausentes do port. A destruição final de portas e os respectivos itens caídos ainda exigem os registros nativos completos de drops e sua apresentação/persistência; o caminho admite falha explícita. Metais, certos alarmes, vidro anexo e outros objetos de `thump` fora do subconjunto verificado continuam limitados. Sangue no chão/parede e cadáveres no mundo não estão renderizados por esse fluxo. Cabelo/barba animados, tonalização por ferimento, remendos de roupas e shaders especiais não têm paridade visual completa. A composição CPU segue shaders e assets originais, mas **não foi comparada byte a byte a um FBO OpenGL do Java**.

A seleção da população de zumbis continua provisória e a simulação de interiores, iluminação, áudio, modding e rede permanece parcial. Os números de progresso em `site/progress.json` são estimativas ponderadas de cobertura funcional, não certificação de compatibilidade.

## Evidências para revisão

- Compilação: `cargo check -p zomboid-engine -p zomboid-scene -p zomboid-client --all-targets`.
- Regressões: `cargo test -p zomboid-engine --lib`, `cargo test -p zomboid-scene --lib`, `cargo test -p zomboid-client` e `cargo test -p zomboid-engine --test oracle_hashes`.
- Fixtures com a instalação 42.21.0 (`PZ_ROOT`): `original_zombie_window_thump_publishes_scene_collision_and_fbo`, `original_zombie_window_thump_async_fifo_publication`, `original_blood_and_hole_masks_are_present`, `original_zombie_outfit_uv_and_trousers` e `original_body_damage_texture_respects_clothing_visibility`.

Os testes de cena que leem `TileDefs` do jogo requerem `PZ_ROOT` ou `DEADOXIDE_GAME_ROOT`; falhas por ausência da instalação não são divergência de simulação. Não atualizar oráculos/goldens sem comparação independente com o Java original.
