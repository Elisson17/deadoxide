# Local player dependency audit (2026-11-29)

Reference: the pinned 42.21.0 decompiled Java and the Rust tree at `5d9b0f1`. This is a source audit of the principal functional dependencies, not an exhaustive transitive call graph or a new oracle run. The WorldGen audit is committed separately. The dependency audit below describes the baseline; implementation progress is recorded at the end. For the current functional coverage estimate and pending-system map, see [PLAYER_COVERAGE.md](PLAYER_COVERAGE.md).

## Decision

Start the local, single-player human character now. The importers, animation data and much of the nonvisual animation runtime, collision, world streaming, body simulation and save readers already exist. Do not wait for the entire game. The critical missing pieces are (a) a live character lifecycle with player input, variables, state callbacks and deferred/root movement, and (b) skeletal pose evaluation and a character rendering pipeline. Develop them as two parallel workstreams with a shared character/skeleton interface. A static mesh or a mesh moved at 4 tiles/s is not completion of the player port.

## Original execution chain

- `IsoWorld.java:2355-2398`: loaded spawn square, WorldSimulation creation, `IsoPlayer`, local-player registration, camera, traits/profession recipes, exploration and `OnNewGame`.
- `IsoObject -> IsoMovingObject -> IsoGameCharacter -> IsoLivingCharacter -> IsoPlayer`. `IsoGameCharacter.java:768-838` constructs/attaches moving state, body, moodles, XP, inventory and state machine. `IsoLivingCharacter.java:17-29` creates `Base.BareHands` and attack variables. `IsoPlayer.java:612-690` initializes descriptor, visual, worn/attached items, nutrition, fitness, clothing wetness, RNG, callbacks and action group. `initializeStates` at 1106 registers the gameplay states; `GetAnimSetName` at 1217 selects the animation set.
- `preupdate` (`IsoPlayer.java:8389`, `IsoGameCharacter.java:8665`), `update` (`IsoPlayer.java:2053`, 2096, deferred movement at 2134, input at 2369, movement at 2433, base update around 8846-9183), `postupdate` (`IsoPlayer.java:3507`, `IsoGameCharacter.java:10751-10832`, `IsoMovingObject.java:816`). `StateMachineComponent.java:54-95` links ActionContext root/child states to the animator and AI state machine. The postupdate animation output feeds the next update's deferred movement. `updateMovementFromInput` (2785-2857) transforms input into world direction; `calculateWalkSpeed` (`IsoGameCharacter.java:9797`) reads injuries, perks, clothing modifiers, temperature and terrain. Do not replace these with constant speed.
- Visual path: `ModelManager.java:139-180` loads Human animation mesh, male/female bodies and idle/walk/run dependencies; 477-521 assigns model slots; 875-889 populates clothing/equipment. `AnimationPlayer.java:512-619` updates tracks and standard pose, twist, reparenting, model and skin transforms; 1197+ blends each bone, 1450+ model transforms, 1551+ skin transforms. `IsoGameCharacter.java:6545-6608` draws the active model, `IsoSprite.java:1693` draws the model with the model camera. `ModelSlotRenderData.java:290,440,475` handles light/shader/render. `PopTemplateManager.java:68,116,160,202` handles clothing, hair and masks; `ModelInstanceTextureCreator.java:109,381` composes textures.

## Functional dependency matrix

Status describes implementation coverage, not percentage of Java lines. P0 is required for the first authentic walking/rendering slice; P1 follows for an ordinary dressed survivor; P2 is feature-dependent and can be deferred until its corresponding action is implemented. P0 does not imply every method of a subsystem is required.

| Subsystem | Current Rust coverage / evidence | Priority and missing integration |
|---|---|---|
| World, chunks, square identity, streaming | `iso_world`, `iso_meta_grid`, `worldgen`, scene streaming; 20 WorldGen oracles | P0 reuse existing. Register live moving object in current square/cell; maintain membership on crossing/unload. |
| Moving object, stairs, collision, floor/height | `iso_moving_object.rs` save/basic state; scene `Mover`, `MovingObject`, `postupdate_for`, `move_character`; `mover`, `movercollide`, `collide`, `specialcollide` | P0 connect real player; test fractional Z, doors/walls, no unloaded-square entry; advanced separation/pushing/falling later. |
| Character identity and creation | `iso_player.rs:26,57` saved fields and load; `iso_game_character.rs:171,245` save model and zombie base constructor; `survivor_desc.rs` | P0 live `IsoPlayer`/living character, descriptor, initialized health, inventory ownership and RNG; use one authority for position. |
| Input and time | client `main.rs:714-766`, binding configuration, GameTime | P0 port `UpdateInputState`, movement/aim mapping, game delta and speed gates, actual character variables. Keyboard first; joypad, menus and remapping later. |
| ActionContext / AI state machine | `characters/action`, `advancedanimation`, zombie-specific callbacks; `actioncontext` 143826 lines, includes proxy player fuzz; `animsets` 91705 | P0 player owner callbacks and real `player` ActionGroup; default, idle, movement/run/sprint, aim/strafe and collision states. `StateMachineComponent` only partially represented. Unimplemented branches explicit. |
| Root motion / direction | `animation_player.rs`, `animation_track.rs`, `advanced_animator.rs:1072`; existing zombie deferred motion cases | P0 integrate player root/turn deltas and speed modifiers with collision, then compare actual player traces. No fixed-speed stand-in. |
| Model assets / animation clips | Assimp ports X/FBX/GLB, `model/jassimp`, `SkinningData`, `animation_clips` and keyframes; model/clip oracles | P0 reuse Human skeleton, original body models and clip names. Import parity is not animated pose parity. |
| Skeletal pose runtime | angle/deferred helpers, track timing, keyframe spans; no full bone blending/masks/pose/skin palette | P0 port arbitrary per-bone sampling, layered blending, quaternion math, hierarchy, root removal, model and skin matrices. Twist/aim/reparenting as reached. Shared skeleton cache is an optimization to defer if standard path matches. |
| Character rendering / model lifecycle | desktop scene is tile/quad renderer (`main.rs:354-381,410-461,857-874`), no depth attachment in current pass; web also marker | P0 model instance and slot ownership, textured skinned mesh WGPU pass, original projection/feet anchor, depth and tile painter occlusion. P1 lighting/shadows/masks/equipment updates. |
| HumanVisual / ItemVisual / outfit | saved visuals, clothing definitions, body/attached location registries, outfits/randomization oracles | P0 body selection and skin texture; P1 live worn/attached item identity, hair/beard, clothing mesh order, masks, texture composition, dirty/blood/hole overlays. |
| Inventory and equipment | item runtime for supported classes, save readers, containers; `inventory` 12918 lines | P0 inventory ownership and minimal `Base.BareHands`/HandWeapon construction (Java creates it unconditionally). P1 clothing/equipment, carried weight and speed modifiers, bags and live inventory. Full items/components/actions later. |
| Body, moodles, traits, skills, XP | `PlayerBody`, `Stats`, nutrition, thermal and BodyDamage, traits/professions/perks, XP save data; `body` 738 lines (controlled unclothed player) | P0 connect live body data for locomotion and initialize trait/perk reads. P1 worn clothing thermal/wetness, fitness, wounds and actual item interactions; advanced XP/recipe grants. |
| Camera, visibility, light | camera follows marker, square LOS and partial lighting; existing `los`, `losdoors` and scene probes | P0 camera and model placement; P1 original character LOS cone, rooms/roofs, lighting, shadow and visibility behavior. |
| Save / restore | `IsoPlayer::load`, `PlayerDB` read-only; `chunksave` includes one 4363-byte player blob; desktop currently reads position only | P0 new deterministic test player, optionally load supported descriptor/stats/position. P1 restore worn items, equipment and remaining state; P2 safe complete player writing, DB transactions. Never rewrite user save with partial state. |
| Lua and timed actions / UI | Lua runtime, script loaders/boot, many exposed APIs but no live player bridge | P0 lifecycle callback boundary and explicit unsupported handlers; P1 live player API, `OnCreateLivingCharacter`, `OnNewGame`, `OnPlayerUpdate`, `OnPlayerMove`, action queue and action dispatch; P2 full UI, crafting/building/medical actions. |
| Pathfinding | path graph/search/behavior ports; zombie paths verified | P1 click-to-walk, player path callbacks and movement gating. Manual walking does not need complete pathfinding. |
| World interactions / traversal | door toggle, square collision/LOS, stairs available; player-specific states not ported | P1 doors, windows, climbing fences/walls/ropes, falling, sitting/sleeping; each needs its actual state and anim events. |
| Audio / world sounds | FMOD banks, sound scripts and some audio data | P1 sound event boundaries and gameplay noise, footsteps; full emitter/listener/voice/music later. Java uses DummyCharacterSoundEmitter under disabled audio. |
| Combat / zombies / death | zombie state/hit/root movement ports and placeholder client zombies; no live player combat system | P2 `CombatManager`, `SwipeStatePlayer`, attack targeting, weapons/ammo, injuries, grappling, corpse/death/get-up, ragdoll, separation. Needed before claiming survival combat, not idle/walk. |
| Vehicles / animals / specialized gameplay | partial data/loaders and pathfinding support | P2 vehicle controllers/seats/physics, animal interactions, farming, fishing, foraging, mechanics, construction, fire, sleep events and specific timed actions. Exclude unsupported branches from first slice. |
| Networking / multiplayer / ECS | some saved/network data, no complete live player replication | P2 network AI, hit prediction, remote player, safehouse/PVP, split screen. Single player does not need the whole ECS or network stack, but must reproduce component behavior reached in its own scope. |

## Suggested work order and evidence gates

Rendering-specific reference: `CharacterModelCamera.java:13-16` calls `Core.DoPushIsoStuff`, not the thumbnail camera. `Core.java:2547-2593` gives the orthographic projection, rotations X pi/6 and Y 3pi/4, world translation, scale and rendered-angle/foot offsets. `ModelSlotRenderData.java:223-233,810-835` uses `IsoDepthHelper` and a projected-origin depth correction; `IsoGridSquare.java:7723-7804` has deferred stair rendering. A transparent model render inserted into the current painter order is a possible scoped first pass, not exact occlusion parity. For pose math, `AnimationPlayer.java:1456-1463,1555-1578` defines the original hierarchy multiplication and boneOffset/modelTransform palette order; verify its matrix conventions rather than assuming a generic skinning formula.

1. Parallel A: port `AnimationPlayer` standard pose path on the original Human mesh. Probe Java at fixed clip times (idle/walk/run, including interpolation, loop wrap, nontrivial bones and two-track blend); dump local/model/skin matrices and selected skinned vertices, compare floats at raw bits or justified explicit tolerances. No arbitrary skeleton transforms. Then build a WGPU textured model test at fixed positions/angles; compare camera scale, feet and occlusion with original captures. Use asset paths from the installation, not committed game assets.
2. Parallel B: live character constructor and ownership, single-player lifecycle with clock, controlled input, player state callbacks, body/perk reads, root movement and collision. Create a `playerinit` oracle (constructor values, RNG draws, descriptor, bare hands, position/square); `playermove` oracle (pre/update/post traces with key inputs, speed/variables, action states, track time, direction, deferred movement, position, collision and height). These are proposed case names, not existing tests. Boot the pinned original in a controlled single-player-compatible harness, distinguish client-only paths from dedicated-server behavior. Never infer player trace from a zombie trace.
3. Join A+B in the client; replace the marker with actual player position, render pose and camera, test idle/walk/run/sprint/turn/strafe, walls, stairs and streaming boundaries. Ensure paused updates and save-read startup work. Existing model/import, actioncontext, body, mover, chunksave and WorldGen cases remain regression gates.
4. Implement ordinary dressed-player composition, live inventory/equipment/weight, body update integration, visible interactions, then combat and specialized systems incrementally. Each feature gets an oracle or documented visual/behavioral acceptance test. Shared pose/render infrastructure can then render zombies and later other compatible characters.

The existing historical oracle results cited here were inspected, not re-executed during this planning task. No FPS or full-player parity claim. A full source call graph for all branches is not established; map must be extended as new features are reached.

## Initial implementation milestone (2026-11-29)

- Standard skeletal pose and CPU skinning implemented. Measured against the original: `bonepose` (156 lines), `humanpose` (955), `skinning` (20), all byte-identical. The Human case uses 35 bones and actual idle/walk/run clips. Scope: standard root-layer pose, not the full animation graph.
- Human asset loader now retains the imported skinned mesh and shared skeleton; AnimationPlayer has an opt-in persistent standard visual-pose stage. No GPU drawing yet.
- Live `LocalPlayer` constructor and staged free-movement runtime implemented while preserving saved `IsoPlayer`. `playerinit`: ten identical constructor records from the headless original, five seeds and both sexes. This excludes visual/Lua side effects and full client startup.
- Movement method oracle `playermove` (138 identical lines): keyboard vectors, sampled input state, no-path direction, movement timers and walk/run/idle/strafe speed math. No full player tick or collision parity.
- Next integration: bind ActionContext transitions to the real player states, drive the existing AdvancedAnimator using player variables, consume deferred movement into the world mover, and register square membership. Then feed the animated body mesh into a character render pass using the original projection and occlusion. Do not substitute a fixed-speed mesh.
- Marker still present. Full clothing, combat, movement interactions, body/clock update and save writing remain outside this slice. See COMPATIBILITY for measured scope.

## Desktop player integration milestone (2026-11-29)

- Actual player actiongroup and AnimSets drive standing unarmed male keyboard locomotion, including turning substates. The real-asset engine test exercised 630 ticks of idle/walk/run/sprint/turns and stopping, checked forward root movement, 35-bone palettes, turn substates and footstep events (passed before the new opt-in twist/reparent stage).
- `maskedpose`: 168 lines byte-identical to the original (raw float bits). Layer masks, descendant maxima, multiple layers, counter-rotation, first-frame normalization and previous-pose blend tested. The twist/reparent implementation is a separate visual stage: `adjustedpose` passed with 153 byte-identical lines (9 synthetic non-aiming poses, 108 matrices, 36 weights). The seven player/pose golden hashes were all rechecked after the refactor; full visual parity on real assets is still UNKNOWN.
- Desktop bridge uses pre-collision terrain and post-collision room facts from the resident square, persistent collision/height state, and a single authoritative root displacement. WGPU renders the original MaleBody mesh and MaleBody01 texture. Square painter insertion approximates tile occlusion; private depth handles body self-occlusion. No world-depth, clothing, hair, true per-square lighting or render-image oracle yet.
- Desktop defaults to the experimental player (WASD or arrows, Shift run, Alt sprint). `--legacy-player` selects the former fixed-speed marker. `--player-trace` exercises the new controller without opening a window; `--shot ... --real-player` opts into the human render path, with `--stream-shot` enabling bounded loading for a shot. Default legacy screenshot oracles are unchanged. Saved coordinates may be used for a controlled male player, not full save restoration.
- The live runtime still lacks combat, aiming/sneaking, gamepad, trees/bump events, foot injury, equipped items, body/endurance updates, audio/world-sound dispatch, actual player Lua lifecycle and complete save restoration. Errors stop the new player instead of falling back to invented motion.

- Desktop headless trace at (8303.5,11689.5,0) completed 180 ticks: idle → movement → run → sprint → turn → idle, 35-bone palettes and actual collision with the house. Offscreen render at the same spawn, 1280x720, succeeded and was visually inspected. User interactive test requested; no full Java client comparison.

## Shared world/model depth integration (2026-11-29)

The floor-first painter fix resolved opaque ground cutting the lower body, but rugs and furniture intentionally use non-floor rendering in the original. The desktop now reads the original depth atlas sheets/assignments and presets, uses IsoDepthHelper square/chunk depth and per-pixel sprite depth interpolation in WGPU, then loads the same depth attachment for the player. The common PlayerCamera model/sprite alignment offset is compensated on the model because the client keeps the tile camera fixed. Streaming carries fallback depth kinds; GPU maps and unchanged instance bands are reused. Offscreen captures on the living-room rug (8303.5,11689.5) and the previous outdoor fractional tile (8306.85,11686.85) showed the full body; near-wall and couch captures exercised occlusion. 20 client tests, the fallback classification test and incremental streaming/full-rebuild equivalence passed. Legacy screenshots retain the previous color-only path. Full original FBO caching, transparency, cutaway, seams, special attachments and render-image parity remain unverified or unimplemented.

## Standing endurance milestone (2026-11-29)

- Ported IsoPlayer.updateEndurance and pacing, recovery, hyperthermia and sandbox regen modifiers, using explicit original tick facts and loaded Lua tuning. The 92 headless Java cases plus globals line match raw Rust bits (`playerendurance`, 93 lines). Existing player oracles still match.
- Integrated at the original movement-update call site before new currentSpeed/isPlayerMoving, then refreshed the endurance moodle in the base-update slice. Run/sprint restrictions and movement variables use the existing moodle-aware accessors; no replacement world speed. The real Human locomotion test now exercises 780 ticks, including exhaustion gait transitions and standing recovery.
- Current scope is standing unarmed keyboard movement in the controlled desktop player. Nutrition/fatigue/fitness/temperature/encumbrance lifecycle, save sandbox settings, moodle UI, sitting/resting, actual corpse dragging, vehicles, and multiplayer remain outside this slice. Next dependency is the remaining body/stats lifecycle or another bounded player movement state.

## Initial live inventory milestone (2026-11-29)

- `LocalPlayer` now owns persistent live item/container handles. Ordinary unequipped Normal/Literature items and completed transfers use the original runtime factory, capacity, weight and ownership rules. `playerinventory` matches 66 lines from the pinned Java headless fixture; eight earlier player/pose hashes and the existing inventory oracle remain unchanged.
- HeavyLoad and `BodyDamage.UpdateStrength` now run in the live player tick. This connects carrying to the existing gait and endurance modifiers, without treating the hard 50-unit capacity as the comfortable carry limit.
- Desktop diagnostic inventory panel (I, arrows, Tab, Enter) and explicit `--inventory-demo` fixture. Same-square explored ordinary saved furniture is imported with its own registry and exact raw fingerprint, rejecting unsupported item states. Transfers are session-only; no save write or full restoration. The fresh world still needs original loot generation and actual world container attachment. The demo is only a test fixture, not gameplay loot.
- Next: port live inventory containers for normal map objects and exploration/loot generation; adjacent reachability, timed transfers and original UI; then expand supported item classes, nested bags, worn/attached equipment and visible clothing. Body simulation still needs those dependencies. No full player percentage or inventory parity inferred from the oracle.
- Validation: 126 engine unit tests and 21 client unit tests passed, as did the scoped world-container discovery test. The actual asset demo trace moved nine items (13.200001 weight, limit 6, HeavyLoad 4) into the player, then returned all items (weight 0, HeavyLoad 0) over two 30-tick stages. WGPU offscreen diagnostic panel rendered and was visually inspected at 1280x720; no original UI image parity or interactive mouse test. Saved-container transactional import tested using a synthetic serialized normal item; real user save import has not been exercised.

## Original inventory Lua UI milestone (2026-11-29)

- Original installed inventory/loot Lua pages now run in Kahlua and render through a generic UIElement draw-command bridge and WGPU using original UI packs, icons and fonts. Original mouse selection, ordinary item tooltip and checked completed transfer by temporary host keys are connected to the live arena; `--diagnostic-inventory` retains the old diagnostic panel.
- Real-asset trace: 183 draw commands, two panes, nine items with original grouping, Bandage hover and exact selected-handle transfer; refreshed row appears in the player pane. Offscreen 1280x720 screenshot inspected. No original pixel oracle or interactive desktop validation yet.
- Next: original timed-action queue and transfer lifecycle (including reachability), real furniture attachment/loot/floor support, context menu and equipment/item classes. Automatic collapse, close sound, full HUD, world highlights and complex tooltips are incomplete. See COMPATIBILITY for the bounded scope.
- Regression verification: 129 engine tests passed (one ignored), 22 client tests passed, prior inventory trace passed, and both inventory golden hashes match. Four Lua startup probes are unchanged byte-for-byte against the retained pre-UI executable, but already differed from stored Java hashes; root cause remains uninvestigated. No goldens changed.

### Inventory interaction fixes
- Preserve resident container identity outside reach; prewarm original Lua UI and initial GPU assets before first interaction; movement keys remain active and accessible loot refreshes as the resolved square changes.
- Original Lua Take All runs a bounded timed action driver for ordinary same-square loot, with cancellation on movement, live timing inputs, checked transfer completion and no instant mutation. Actual click trace passes cancellation and restart, then completes eight remaining fixture items in 414 ticks. Sound uses the original no-audio manager. Full action animation, audio, reverse/ground timed actions and Java timing/interactive performance verification remain outstanding.

### Scoped context menus
- Audited original menu dependencies together. Real ordinary item/script/player/body-part projections, original menu mouse/render path with corrected root dispatch, and explicit session capability gates. Original Grab uses the existing timed transfer host; unavailable features are omitted or visibly disabled, not represented as fabricated game state.
- Real asset right-click trace passes all four demo types in both panes and exact Bandage Grab; Take All/cancel/resize regressions pass. Installed scripts unchanged; two original functions are adapted in memory for this controlled scope. Full crafting/equip/reading/medical/drop/favorite and Java UI parity remain out of scope.

## Awake player needs milestone (2026-11-29)

- The standing desktop player shares the existing BodySim thirst, fatigue and hunger formula helpers, using its own Stats, CharacterTraits, Moodles and BodyDamage. The separate headless body simulation retains its original thirst/sleep, stress and awake update order. No second persistent body state.
- The controller updates Hungry, Thirst and Tired at the existing base moodle stage (IsoGameCharacter.update:8952), before the awake calculation (9059, 9953-10077, 10212-10257). Carry strength reads the refreshed levels; endurance's previous-movement stage remains in place. IsRunning is the original endurance-gated predicate, separate from isPlayerMoving. Loaded defines.lua tuning and the Apocalypse sandbox are used. The fixed 30 Hz desktop tick reads the supported save clock's day length, or the loaded Apocalypse DayLength mapping for a fresh controlled player.
- Awake, standing, local single-player only. No sleep, eating/drinking/autoDrink, nutrition/thermal tick, injuries/disease, full body damage lifecycle, player HUD/moodle rendering, stats persistence, arbitrary save sandbox restoration, or CalculateStats Lua hook. Thermal modifiers and food moodle are read from existing player state, not independently simulated.
- Differential oracle `playerneeds`: 95 identical lines (94 cases plus tuning globals), with previous playerinit/playermove/playerendurance/playerinventory hashes unchanged. The old BodySim output is byte-identical to its pre-needs baseline, retaining the documented pre-existing golden discrepancy. Desktop release and player trace passed including three level-3 thresholds and capacity reduction; original inventory context and timed transfer trace still passed.
- Validation: 134 engine unit tests and 22 client unit tests passed; the ignored real-asset locomotion test was run explicitly and passed. The client was rebuilt successfully and both desktop traces exited zero. No commit.

## Ordinary food consumption milestone (2026-11-29)

- Ported scoped `IsoGameCharacter.Eat(..., false)`, `BodyDamage.JustAteFood` and the associated Food remainder/removal semantics. Live Stats, Nutrition, BodyDamage and the existing inventory arena are authoritative; no synthetic item definitions or second nutrition state. Full, half, quarter and cancellation fractions are supported. FoodEaten is sampled in the moodle stage and the food timer is advanced before awake needs.
- Core admission: simple ambient shelf-stable Food, no cooking/spoilage, replacements, components, special Lua callbacks, medical effects or utensils. UI admission additionally excludes utensil-dependent action types. Original Lua inventory builds its Eat submenu and ISEatFoodAction duration; the native timed driver commits the admitted consumption and uses the original run cancellation fraction. Explicit `--food-demo` adds three original script foods (Chocolate, Crisps, GranolaBar) to a fresh character. `--food-trace` exercises original mouse events, timed portions and satiation.
- Differential `playerconsumption`: 294 identical lines from 42 scenarios, 50 Eat calls and 17 FoodEaten boundary samples. Finite floats are compared by raw bits; NaN class for detached used-up Food. Thirst-reduction cases use explicitly injected values in an otherwise real Chocolate instance, not an invented drink or evidence of fluid-container support. Five previous player/inventory goldens and the pre-existing BodySim Rust baseline match.
- Next priorities: fluid containers and drinking (water bottles/pop in 42.21 are component items), remaining sleep/rest/thermal/nutrition/health lifecycle, visible moodle HUD and equipment, authentic loot and save persistence. Do not claim completed survival gameplay. Original eating animation/audio/network actions are not ported; no changes to installed Lua or user saves.
- Final release trace passed: original half and quarter menu selection, walking continuation, partial run cancellation, full removal with refreshed Lua inventory rows and FoodEaten level 1/timer 1300. Original Lua inventory trace and player movement trace also exited zero; Take All still completes in 414 ticks.

## Clean drinking water milestone (2026-11-29)

- Bounded live FluidContainer for actual Base.WaterBottle, Sportsbottle, Canteen and CanteenMilitaryFull. Water and CarbonatedWater are distinct clean script-defined fluid types, each with the original -0.5 thirst per litre. Factory initial amount/choice RNG, cached amount/epsilon, contents weight, stable item identity and empty-container retention are ported. Unknown components, filters, mixtures, hazardous liquids and fluid save/load remain explicitly outside scope.
- Player DrinkFluid uses current amount fractions, real Stats/Nutrition/BodyDamage, original health timer truncation and the shared inventory arena. Default-on autoDrink runs after awake thirst, before awake hunger/fatigue; chooses first nonempty clean water source in root order, including small quantities, with strict thirst >0.1. Negative snap residue remains first in original selection and yields no extra drink. Original Lua hook and saved option restoration are not yet available. Desktop `--no-auto-drink` disables this option for manual testing.
- Original inventory drink submenu and ISDrinkFluidAction constructor/duration are used; native timed update consumes incrementally using the original start/target/current ratio equation. Walking continues drinking; running stops without consuming another fraction. The original fluid name and amount/progress tooltip are projected. Fill/empty/transfer-liquid menus, hand animation, audio, full mask rendering, full timed action ordering and Java UI/timing parity remain incomplete. `--water-demo` creates a real scripted full military canteen; no synthetic general loot. `--drink-trace` is a fresh-world diagnostic.
- Next priorities: original moodle HUD for needs feedback, rest/sleep and nutrition/thermal/body lifecycle; fluid refilling from actual world sources and save support; clothing/equipment/combat and authentic loot. This is a bounded clean-water milestone, not general FluidContainer parity.
- Measured before returning to the player core: `playerdrink` 331 identical Java/Rust lines (SHA256 `ecd2369eb557d2c1c10a1ce6745b09f502a087b4909ad55fdad1e3b88a04c5a6`). The release `--drink-trace` passed original half-menu consumption (0.9 L -> 0.45 L), gradual consumption, running interruption, empty-container identity/name and default autoDrink. Full regression suite still needs rerunning after the combined uncommitted changes.

## Local player core: keyboard sneaking (2026-11-29)

This milestone returned to direct IsoPlayer/IsoGameCharacter locomotion. Food and water remain active player-survival workstreams. The original keyboard binding is C; CharacterInputComponent's non-muted rising edge toggles IsoPlayer.sneaking once, not once per held frame. The controlled player samples resident square properties using IsoGridSquare.getGridSneakModifier and the grid-only portion of IsoGameCharacter.checkIsNearWall, including original N/S/E/W query order and CloseSneakBonus precedence. The existing ActionContext idle/movement/run/sprint states select the original sneak and low-sneak AnimSets; no new constant movement speed. Sneaking disables non-aiming twist and uses the original shoulder weight, injury-dependent sneak-limp scale and footstep modifiers. The scene receives the same animation-derived deferred movement as upright locomotion.

Scope remains unarmed keyboard locomotion, without nearby vehicles, muted-input lifecycle, gamepad, actual zombie detection or Sneak/Lightfoot XP gains, aiming/combat, vaulting/climbing, clothing or complete body lifecycle. `--sneak-trace` samples the real desktop controller without opening a window.

Measured: `playersneak` matches 68 Java/Rust lines (13 keyboard samples, 24 movement-rate cases, 13 grid modifier and 18 near-wall cases), SHA256 `15bfdf331b5beb9491261aaf7cd0da84771277bbb554545f61fcc7b471f94215`. Release build and desktop trace at (8303.5,11689.5,0) passed. The actual root nodes selected `Bob_IdleLowSneak`, `Bob_WalkLowSneak`, `Bob_RunLowSneak` and returned to `Bob_Idle`/`Bob_Walk` after the next press. The walking phase displaced the player 1.034180 tiles before collision; the running and standing-walk phases were blocked by the house, so this trace establishes animation selection and cover state, not unobstructed running speed. No full Java player-tick or graphical parity claim.

The exterior trace at (8306.85,11686.85,0) also passed: `Bob_IdleSneak`/`Bob_WalkSneak` in open space, 5.065430 tiles of walking, 8.340820 tiles of running with transition to `Bob_RunLowSneak` near cover. Both are 90-tick phases in the Rust desktop; these distances are observed integration outcomes, not a Java movement-distance oracle. Original `--player-trace` and all seven `playerinit`, `playermove`, `playerendurance`, `playerneeds`, `playerinventory`, `playerconsumption`, `playerdrink` golden hashes remain unchanged.

Engine library: 147 passed, two original-asset tests ignored by default. Both ignored tests (`real_player_asset_locomotion` and `real_player_asset_sneak_locomotion`) were explicitly run with the installed game and passed, including nonzero unobstructed root motion, six exact original sneak/low-sneak clip names, normal stance restoration, skin palette and sneak footstep events. Client unit tests: 22 passed. `cargo check` of engine, scene, client (all targets) passed. No commit.

Existing `--drink-trace`, `--food-trace` and `--lua-inventory-trace` also exited zero; the latter still completes Take All in 414 ticks. These are regression checks, not additional item-system implementation.

## Player controls: mouse aim and strafing (2026-11-29)

- Original chest-height reticle projection (IsoUtils and IsoGameCharacter), normalized mouse direction, left Ctrl/right mouse aim, original forward and lateral movement variables, original PlayerAimState and PlayerStrafeState callbacks and aim-strafe animation child. Inventory hover and consumed mouse input gate world aiming; Lua nullifyAiming clears the actual player state. The desktop uses its existing camera and zoom convention, not a port of all original camera pans/options.
- The installed action group does not transition into the separate aim-sneak root from the controlled stance. Keep the sneak flag while aiming, select the original reachable aim/strafe clips, apply the original strafe footstep parameters, and restore the sneak animation on aim release. No synthesized crouched-aim clip or fixed strafe velocity.
- `playeraim`: 48 identical Java/Rust lines, SHA256 `2ec9d119a6ff8f575772f602b0f7ad22b6877801894e3cd0173ceff1d7bd9f47`. Tests cover projection, real direction/rotation methods and speed modifiers. Release `--aim-trace` passed at (8306.85,11686.85): north aim, west strafe, east turn, sneak aim/strafe and release. The real-asset aim/strafe test verifies active Bob_Strafe tracks, motion and aim-strafe child; both older asset tests still pass. Engine 148 and desktop 22 unit tests passed before the subsequent fence additions. No live armed aim, ballistic targeting, combat, gamepad or full Java tick/pixel parity.

## Player controls: contextual interaction and ordinary low fences (2026-11-29)

- `playercontext`: 119 Java/Rust lines identical, SHA256 `43c45667b726766ab46fa15f3d1fad742e967ce9956b3acdb66d1c541a047112`. Covers actual original use-key timing, direction and candidate priority selection (48 direction, 15 priority, 16 choice, 40 timer samples); object-dispatch parity is not implied.
- The desktop samples E, uses the original press/release timing for supported fence requests, and admits actual single-edge low fence objects with clear resident floor on both sides and conservative geometry checks. Ambiguous/unsupported candidates are rejected. The earlier nearest-door fallback remains separate and is not original context parity.
- Scoped standing local unarmed ClimbOverFenceState uses actual facing wait, EventClimbFence, original start/end clips and animation variables, alignment/slide correction and the exact two-square collision span. No fixed displacement or global noclip. Focused original-asset test passed in all four cardinal directions after priming idle. Release `--fence-trace` passed at real map span (8272,11685,0) -> (8272,11684,0); start at tick 0, end clip at tick 14, final resolved position (8272.488,11684.854,0). Collision span cleared on exit. Nine prior player oracle hashes still match.
- Restricted to stationary non-sneaking ordinary low fence, no full timed-action queue, tall fences, run/sprint vault, windows, ropes, falls, crowd/vehicle collisions, injuries or audio parity. Next focus remains control and movement: original context dispatch, window states and traversal, then the remaining obstacle/knockdown states. No commit.
- Final release build passed, as did all four focused scene tests (cardinal edge ownership/direction ordering, unsafe geometry rejection, tall/duplicate/flag-only rejection and actual collision-span restriction). The engine library passed 149 tests with four asset tests ignored by default; all four real-asset tests passed when explicitly exercised, including the corrected initial-idle fence fixture. Final release aim, sneak and player traces passed. Inventory/eat/drink traces passed after aim integration; the nine player oracle hashes were rechecked after fence integration.

## Player controls: ordinary window actions and directional doors (2026-11-29)

- `IsoPlayer.doContextWindow`: short E toggles an intact ordinary window; long E (>=0.5 real seconds) toggles a closed window, climbs an open standable window, or does nothing when the open window is not climbable. `playerwindow` matches 96 lines from actual Java classification, SHA256 `0e08cb02845a978ca34584e10e2cca39b583390e52bb019841ba4d0b7718f8fb`. The original probe isolates geometric standability, not the actual streamed polygon map.
- Original OpenWindowState, CloseWindowState and ClimbThroughWindowState controlled branches: face wait, original animation graphs and success events, movement cancellation, Escape cancellation for toggle, pre-start centering and along-axis slide for traversal. World mutation occurs only on success event, with stable square/object/sprite identity. The traversal uses original deferred movement and a state-owned collision exception confined to the two squares. No fixed world speed or synthetic success timer.
- Directional ordinary-door and window selection uses the actual contextual edge/owner ordering and open-door precedence, conservatively rejecting unsupported competing actions. Nearest-door selection remains only for legacy marker mode. Scene/worker mutation updates actual sprites, invalidates presentation and preserves acknowledged dirty chunks through in-memory streaming; the host waits for observed window state before admitting another context action. This is not save persistence.
- Verified: 150 engine unit tests, all five real-asset tests (including window opening, closing, movement cancellation and climbing), eight focused scene tests (including actual snapshot mutation, eviction/reload, stale state and directional door selection), cargo check, release build and all eleven player oracle hashes. The initial real-map traces with radius 4 and 8 found no admitted fixture. Admission now accepts the actual same-direction IsoWindowFrame only when the original window constructor has marked it reroute_collide; the search checks both sides. The ignored real scene fixture test passed at (8284,11658,0) facing W, with original closed/open tile IDs 16384/16386. Eight focused scene tests passed again after the correction. Final release `--window-trace` passed on the actual map: three short presses opened (tick 32), closed (tick 35), and opened (tick 32) the same window; ordinary movement remained blocked in both states. Holding E initiated the original climb, traversed (8284,11658,0) -> (8283,11658,0), finished at (8283.796,11658.5,0) and cleared the collision span. This is a headless Rust client integration test, not rendered or full Java tick parity. All seven prior client traces (fence, aim, sneak, player, drink, food, Lua inventory) passed on the first window-integrated release. Full scene suite: 37 passed, 9 ignored, one existing water-tile test failed because its fixed asset root does not exist in this installation.
- Restricted to ordinary stationary unarmed intact unlocked windows, clear same-level floors, no alarm, barricade, smash/glass injury, drunken fall, crowd/vehicle, ropes, audio, full original timed action queue, Lua event dispatch or saved-world mutation. Coverage index remains 46/104 (44.2%), while the bounded AI-state dispatcher now represents 12 names and 8 original classes. No commit.

## Player controls: locked windows and damaged-window foundations (2026-11-29)

- Original OpenWindowState uses the approach square's exterior flag and the selected window's lock/permanent-lock state. A normal interior lock opens without struggle; an exterior lock selects the actual struggle loop. WindowOpenAttempt applies the original fitness table, Jogger multiplier, clamped Stats.remove, ordered Strength rolls and Burglar lock-break chance. Existing permanent locks enter the fail animation; a newly broken lock clears the original target parameter and stops on the next execute/event. The actual success animation emits an explicit Toggle{open:true}; BreakLock preserves the closed sprite and ordinary locked flag while setting permaLocked. Short E still attempts a permanent lock; a held E cannot request opening a closed permanent lock.
- `playerwindowlock`: actual Java OpenWindowState.onAttemptFinished compared to Rust shared attempt/exertion helpers, 1430 lines identical, SHA256 `cf3369cba9e65aff4e4e0e86857b9b95c1f4b541192d9bca7cf1c5450b594b30`. Five lock/approach modes, Strength levels 0–10, Burglar toggles and 13 seeds with Fitness/Jogger/endurance fixtures. Includes actual RNG draw count and next value, original dummy-emitter draw on break and clamped endurance. This probe substitutes the same seeded java.util.Random on both sides, not the production CellularAutomatonRNG or full animation tick.
- Stable window target snapshots now include lock, permanent lock, exterior, smashed and glassRemoved flags plus all available original sprite IDs. Typed animation mutations are checked against the selected object and acknowledged by the async streamer. A jam changes no sprite/open state. Existing safe two-square geometry and collision restrictions remain. Scene admits already-clean destroyed windows and has an explicit glass-removal mutation for already-smashed non-save objects; the player can request the clean traversal using the original safe-floor context classification. There is not yet a live remove-glass timed action/menu or live smash action, and unremoved glass injury traversal is rejected.
- Release build and all 12 player oracle hashes passed. Release `--window-lock-trace` passed on actual resident map: exterior lock at (8291,11661,0) used the struggle branch and opened at tick 233; interior lock at (8294,11667,0) opened at tick 32 without struggle. The exterior attempt in this trace succeeded rather than jamming, so it is not a live-map break-lock test. Previous `--window-trace` passed opening, closing, opening and climbing the same real window with ordinary collision preserved.
- Validation: 152 engine unit tests, all six real-asset tests (including permanent-lock failure), and all eleven focused scene tests (including distinct jam/unlock events, snapshot jam propagation and removal of glass from a synthetic already-smashed window). All seven prior client traces (fence, aim, sneak, player, drink, food, Lua inventory) passed; Take All remains 414 ticks. No graphical verification of this new milestone.
- Scope remains unarmed stationary ordinary local player. Full smash/WeaponHit, floor broken-glass creation, injury side effects, actual remove-glass timed action, barricades, curtains, permanent-open close, alarm, context-panic forced smash, world noise/audio dispatch and save writing remain outside the slice. No new AI state names or functional coverage score change; no commit.

## Player controls: glass, curtains and wooden barricades (2026-11-29)

- Ordinary unarmed SmashWindowState uses the original EventSmashWindow and AttackCollisionCheck, original animation clips, and a checked typed mutation. Smash selects the original destroyed-window sprite, condition, optional original broken-glass floor sprite (same controlled RNG before the wound roll) and removes appropriate attachments. Removing glass from the frame is a separate timed action; it does not remove the debris from the floor.
- Original setScratchedWindow, dirty-window climbing injury roll, initial scratch/shard wounds, bleeding parameters, pain/health/moodle projection. The installed original Java injury probe and Rust output matched 576 lines, SHA256 `32bde9040adb5c62e0f9bdd0972d40874cb6009526c67e407979d5a7963c284d`. Initial barefoot floor-glass injuries are connected before movement resolution, including idle and repeated-shard guards. Rough-terrain injury helpers exist but are not yet wired to live zone and floor facts.
- Local curtain add/remove/toggle, wooden barricade add/remove (up to four planks, exact stored plank health, return condition, vision/collision), and checked inventory ownership/material consumption. Uses original actions animation child and legacy ISBarricadeAction/ISUnbarricadeAction timing and materials, not a complete Build 42 entity construction port. Original script factory supports the narrow Hammer/Crowbar/Plank Weapon subset; Hammer's actual implicit Attributes component is represented separately from item condition. Unsupported components still fail. Floor debris pickup uses the original Loot Low animation action, a staged actual Base.BrokenGlass Moveable with original sprite and script weight, separate standard/Lua RNG for hand injuries, and stable scene mutation/acknowledgement.
- Short right click on a reachable adjacent object's sprite opens the original ISContextMenu widget, with native scoped action dispatch; held right button still aims. Shift+E toggles a local curtain. Admission is same-level, ordinary geometry, with cardinal reach or same-square floor pickup (original canReachTo self branch); no diagonal floor pickup, no remote walk-to, no full IsoObjectPicker or original world-context Lua dispatch. Sync/async scene snapshots preserve acknowledged dirty chunks in memory. Material factory preflight and stable handles are not a fully atomic world/inventory/save transaction.
- Remaining: metal barricades/bars, new entity build actions, other weapon attacks, alarms, equipped tools/clothing/shoes/gloves and their live effects, XP awards, sound and world noise, complete ongoing bleeding/healing/infection/death, original health HUD, save persistence, full contextual/pathfinding and original graphical/tick parity. Deterministic local RNG streams are not a restored global game RNG; native pickup does not reproduce the full original moveable-props prototype cache lifecycle.
- The functional coverage score remains a conservative 46/104 (44.2%); traversal still 2/4 and the initial wound subset does not complete the main health lifecycle. The root-state mapping includes SmashWindowState: 13 names / 9 classes.
- The initial release work trace verified original menu selection, all ten curtain/barricade/smash/frame-cleaning operations, cleared-window traversal and both barefoot shard wounds on the actual map at (8234,11609,0). Floor pickup then exposed an overly narrow admission rule: no cardinal approach was available. Original walkAdj/canReachTo explicitly accepts the occupied square; the scoped pickup controller and scene now admit that branch, with no traversal bypass or wall reach relaxation. All 14 player oracle hashes passed after the first release build, including playerfootinjury (2700 Java/Rust lines, SHA256 `4fa704bdbf194fa280c7d918c6fd4d72ce7e77369514797eda3562971d2bd579`). Engine 159 unit tests and seven original-asset tests passed before final same-square changes.
- Final release build and `--window-work-trace` passed on the actual map: original Lua menu callback, sheet installation/removal, both curtain states, two plank installations and removals (four nails consumed, two planks returned), smash with floor sprite variant 2, frame cleaning, cleared traversal, both barefoot shard wounds, original floor pickup menu callback and Bob_IdleLooting_Low, actual Base.BrokenGlass reward and no remaining debris. The final work trace prints WINDOW WORK TRACE OK. All 14 oracle hashes match on the final executable. The final engine binary passed 160 unit tests, the same-square pickup original-asset test and real material factory test. The other seven original-asset tests passed before the final same-square-only extension. Nine prior client traces (window-lock/window/fence/aim/sneak/player/drink/food/Lua inventory) passed before that last extension, including an actual exterior break-lock mutation at tick 189.
- Final focused scene tests: 16 passed, one original-map fixture ignored (actual map covered separately by the successful work trace); final client unit tests: 22 passed. The known earlier full-scene fixed-root water test and existing BodySim/Lua-startup golden discrepancies are not claimed resolved. No interactive graphical parity test or commit.

## Player controls: ordinary character and vegetation collisions (2026-11-29)

- Ported the controlled local unarmed player's original `IsoMovingObject.separate` stage with reciprocal ordinary standing player/harness-zombie separation. Uses predicted positions, actual .24/.3 widths, one eighth penetration correction, resident same/adjacent squares, blocked edges and height checks. No arbitrary zero-distance displacement. The existing placeholder zombie movement now has its own floor and prepared root displacement. The player contact callback is at the original movement stage before terrain sprint downgrade and subsequent stats; collision reaction RNG uses the shared player stream.
- Actual original `BumpedState`, `CollideWithWallState` and `PlayerGetUpState` animation graphs, state transitions and recovery; front/side selection, repeated-contact fall bounds, fitness/strength/traits, sprint fall, same-target suppression and movement block/ignore. The desktop uses deterministic elapsed simulation ticks for the original recent-bump time window. Static wall impacts use actual cardinal wall flags and blocking IsoDoor identity, not generic solid collisions. Supported safe vault candidates are excluded from impact; automatic vault itself is deferred.
- Actual IsoTree/hedge/bush distinction and ordinary naked-player speed factors, original `WalkSpeedTrees`, run/walk vegetation clips and sprint tree trip. Local tree injuries originate at original `DamageWhileInTrees` animation events, not the dedicated-server timer. Initial `damageWhileInTrees` and `fallenOnKnees(false)` wounds include original gameplay RNG, scratch/deep wound/bleeding values and body visual dirt/blood/hole data. The naked-body oracle `playercollisioninjury` matches 7680 Java/Rust lines, SHA256 `357c320a4f459a32faf912f8a8094330b5f80512729c7ecbd0ac3ab456aaa251`.
- Release build, 162 engine unit tests and all ten original-asset controller tests passed. The actual resident-map release `--collision-trace` passed reciprocal character contact, sprint character stumble and recovery, Bob_SprintIntoWall impact and recovery, and tree sprint trip and recovery. Run `zomboid-client "$PZ_ROOT" 32_45 --player 8284.5 11658.5 --stream-radius 6 --collision-trace`. Original asset tests exercise ordinary run bump, sprint contact, tree downgrade ordering and original walk/run tree injury events. Four Java separation fixtures invoke actual original player/zombie separate methods.
- Scope: standing local unarmed/naked character and placeholder standing zombies only; no fully animated zombie target-side reactions, zombie-zombie crowd scheduling, NPC/vehicle/grapple/combat shoves, complete polygon collision or automatic vault. No full health progression, worn-item defense/damage/drop, visual dirt/blood compositing, vegetation rustle/audio or save restoration. Bounded collision get-up does not implement all falls/knockdowns. Functional index stays 46/104 (44.2%), state dispatcher now 17 names/12 original classes. No rendered interactive verification or commit.
- Final verification also passed 20 focused scene tests (one installed-map fixture ignored), ten simulation tests and all fifteen player oracle hashes on the release executable. The four actual Java separation fixtures matched Rust proposed-position float bits exactly, including coincident centers, no overlap and diagonal displacement. A separate synthetic scene test verifies opaque wall orientation, actual blocked door identity and rejection of unrelated generic solids. `git diff --check` passed.


## Player controls: falling and landing (2026-11-29)

- Original updateFalling vertical acceleration, displacement, interpolated impact speed, fall-time and floor/min-level predicates. Resident floor sampling follows original solid floor, stair apparent height, slope and basement branches; absent columns are rejected rather than replaced with a synthetic ground plane. Ordinary horizontal collision and root motion remain active; fence/window climbing excludes gravity. Roof fixing and other special movement branches are not implemented.
- Original falling/knockeddown/onground animation states, light/hard/severe/lethal impact classifications, landing events and recovery. The bounded local unarmed/naked landing path applies carried-weight, natural surface, Fitness/Nimble, trait and existing injury modifiers; knee wounds, initial fracture/deep wound/stiffness rolls and lethal health outcomes. An empty inventory produces zero nonfatal health reduction under the original weight formula. Fracture dummy sound allocation preserves its original RNG draw. Blood-splat variants and damage/voice results are recorded, not emitted to the full world/audio/Lua systems. Death animation does not implement corpse creation or resurrection.
- `playerlanding` matched 1548 lines of Java/Rust output, SHA256 `a13c3745827c19650a9a7b7e3c6f3b1aebd66b2d45eecc04cc71e913e1e82dba`: twelve height thresholds and 128 seeded configurations each, covering weight, traits, injury severity, existing fracture, floor type and fracture option. The scoped Java probe isolates the body-update dependency to original calculateOverallHealth; this is not full BodyDamage.Update, global RNG or tick parity. The specialized probe is not registered in the generic oracle.sh server runner; its Java fixture and golden hash regression are retained. All sixteen player golden cases match the new debug executable.
- Engine 164 library tests, 22 client tests, two focused resident floor tests, and the original-asset height-fall test passed. The height test covers 0.2, 0.4, 1, 2, 3 and 4 levels with original clips, including knockdown/get-up and lethal on-ground outcome. The actual-map debug client `--fall-trace` passed: at (8233.5,11608.5,1), walked west off an unblocked real floor edge at tick 11, Bob_FallIdle at tick 23, landing at tick 30 at z=0 and speed 3.162483, final idle at (8232.505,11608.5,0). No synthetic floor, teleport or animation fallback. Command: `target/debug/zomboid-client "$PZ_ROOT" 32_45 --player 8284.5 11658.5 --stream-radius 6 --fall-trace`.
- The functional coverage score stays 46/104 (44.2%), root dispatcher now 20 names / 15 original classes. This stage extends traversal and health without completing either. Remaining: other movement/collision branches (tall fence, wall, rope and running vault), full wound progression and health UI, worn items/hand drops, roof fixing, audio/Lua events, corpses, complete save persistence and graphical parity. No new commit for this stage.

## Player controls: tall walls, vaults and sheet ropes (2026-11-29)

- Original ClimbOverWallState: cardinal resident outside-wall admission, original skill/moodle/trait/glove/current-square-zombie chance, success and struggle rolls, endurance expenditure, arm muscle strain and pre-start alignment. Actual original Start/Loop/Success/Fail tracks; failure does not grant a wall collision exception. Equipment and attacking-zombie effects are represented as isolated inputs, not complete live equipment/combat integration.
- Original IsoMovingObject.checkVaultOver and ClimbOverFenceState running/sprint branches: requires an actual collision direction and admitted ordinary low fence. Preserves original gait, endurance, fall chance and RNG, animation outcome, initial knee injury and get-up. Collision exception remains the exact state-owned edge span; root motion may continue beyond its destination through normal collision.
- Original ClimbSheetRopeState and ClimbDownSheetRopeState: skill/moodle/trait-dependent climb speed, directional quarter-step alignment, vertical movement, chance timer and RNG, arm strain and gravity handoff. Resident column/segment and actual clean open-window or low-fence exit/entry validation; ordinary short/long E handling. Climbing does not globally disable collisions. Original window-grab TurnAround_FlipSkeleton event reverses the body direction, adjusts the actual live track's named/ordinal bone and transforms the cached pose. The track adjustment is scoped to that track and resets on clip restart.
- `playerclimb` matched 1280 Java/Rust lines, SHA256 `f763b810ca5d29cc8f281295a0b95bdad5bdb74f7c3108d04c19d822ef1d17c3`. The original server probe uses 256 profiles with 4 modes, actual climbing chance methods, both rope speeds, ClimbOverWallState.setParams and RNG draw/next-value comparisons. Controlled leaf glove and nearby-zombie inputs; not a full animation/tick/map differential. All seventeen player golden cases matched on the final debug executable.
- Final engine library: 178 passed, 14 ignored; 13 original-asset controller tests explicitly passed, including six tall-wall/vault outcomes, all four rope entry/exit paths and existing height-fall, collision, window, sneak and aim tests. Synthetic scene geometry: three rope tests, two tall-wall tests, one auto-vault test passed. Client unit tests: 22 passed before the final skeleton-flip extension. The rope asset test uses controlled floor/column facts, not an installed-map rope fixture. Final debug build passed. The actual-map `--climb-trace` passed: wall failure at (8305,11608,0) retained the start square; run and sprint vaults crossed (8243,11608,0) -> (8242,11608,0) using original clips and released the collision span. No admitted resident sheet-rope column was found, so the live rope trace was skipped. Existing fall, low-fence, window and collision traces all passed on the same executable. These are headless integration checks, not rendered parity.
- Remaining: building/placing/removing ropes, closed-window opening at rope top, broader wall/fence/thumpable or frame geometry, special vault/drop and counter branches, complete audio/world events, clothing/equipment, full body-health and graphical parity. No commit. Functional coverage remains 46/104 (44.2%); state dispatcher now 23 names / 18 original classes.

### Bounded equipment and held/worn models

- Added persistent primary/secondary/worn arena handles, original hand-set order and same-location/exclusion rules, shared two-handed item identity, equipped weight and capacity calculation; equipment-aware transfer reconciliation. Original character WeaponType mapping and shoe/glove movement facts.
- Original inventory Lua menu, constructor, validation and timed queue with scoped native completion. Original EquipItem/UnequipItem/WearClothing variables; normal held weapon and clean eyewear render resources follow the actual model/attachment and original texture assets. No generated meshes or clothes.
- Live Clothing factory is deliberately restricted to Base.Glasses_Aviators, Base.Glasses and Base.Glasses_Sun with real XML, fixed hue/tint and original constructor draw sequence. No general clothing, smart textures, hotbar, weapon parts, activation or clothing serialization. Original tooltip coverage is incomplete.
- Validation before final UI compatibility adjustments: 182 engine library tests passed, 23 client unit tests passed, 2 ignored engine tests and 2 ignored client model tests explicitly passed using installed assets. All 17 existing player oracle hashes match; no new direct Java/Rust differential oracle for equipment.
- Coverage estimate: 47/104 (45.2%). Equipment and hands increases from 1/4 to 2/4. Appearance remains 1/4 pending broader live garment and rendered verification; root state coverage unchanged.

- Final debug build and real-map `--equipment-trace` passed: original Lua primary equip, two-hand equip, unequip, wear and remove eyewear; carry weight 6.6 -> 5.55 for Hammer. Known unsupported Hammer head-condition and Crowbar research tooltip lines remain. No rendered visual inspection or general clothing parity claimed.
- Fresh-world interactive testing: `target/debug/zomboid-client "$PZ_ROOT" 32_45 --player 8284.5 11658.5 --stream-radius 6 --equipment-demo`. Open the inventory with I.

## Player combat: standing unarmed shove foundations (2026-11-30)

- Scope: stationary, standing, non-aiming, both hands empty; Space uses the installed MELEE key binding. The original idle -> shove action graph selects Bob_Shove; SwipeStatePlayer enter/exit, AttackCollisionCheck (15% of the original clip), ShoveAnim, sandbox BlockMovement flag and SetMeleeDelay(8) events are connected. Held input is gated by the active attack and original delay decrement. Movement during the admitted root attack is suppressed in this first slice; aimed shove (a distinct AI child state), weapon attacks and stomp are not admitted.
- `player_combat.rs` reads the actual Base.BareHands definition, ports standing candidate range/cone and independent nearest-point/dot reductions, strength/critical calculations and ignore-damage shove force/direction; live target selection is re-evaluated on the contact event, not fixed at input time. Resident geometry admission is conservative: same or adjacent clear squares, no stairs, transparent walls, windows, barricades or ambiguous diagonal paths. No synthetic collision impulses.
- Existing marker zombies provide center positions rather than animated head/pelvis samples. Ordinary noncritical contacts pause marker chase using original StaggerBackState's bounded timer; critical contacts record the source-derived knockdown decision, not a simulated fall/get-up. No target health change for standing shove. Base weapon-endurance loss (including a miss) uses actual script fields and the original formula. No complete hit-specific endurance, muscle strain, XP, audio, Lua hooks, target animations/root motion, world-object attacks or full RNG ordering. Default combat tuning and marker aggro/standing facts are scoped.
- New `playercombat` oracle: 129 byte-identical lines (SHA256 `0189636b2e98de4421a66ae1fbb0cd816018b0169a2241dcc7a0928011604e1c`). Real Java BareHands fields, 128 strength/critical/force/direction/stagger cases; not end-to-end ConnectSwing or animated target selection. Five pure Rust math/target tests and a real-asset controller test validate the root clip, exactly one contact, SetMeleeDelay and return to idle.
- Validation: 188 engine unit tests, 68 scene unit tests (including blocked geometry and noncritical marker timer), 47 client unit tests and 18 player oracle hashes passed; the real-asset shove test passed separately. Debug client builds; real-map `--shove-trace` selected only the front marker and recovered to idle; held Space produced nine subsequent contacts over 240 ticks, including a noncritical stagger, and endurance changed from 1.0 to 0.97510004. No original graphical parity claim. Coverage conservative 48/104 (46.2%), combat 1/4, dispatcher 24 named mappings / 19 classes.
- Interactive: `target/debug/zomboid-client "$PZ_ROOT" 32_45 --player 8284.5 11658.5 --stream-radius 6 --real-player`. Use Space while stationary with empty hands. Do not pass --no-zombies to exercise marker contact. Diagnostic: append `--shove-trace` for the real-map fixture.

## Streamed obstacle collision regression (2026-11-30)

- Fixed incremental square property initialization in `scene.rs`, restoring original sprite-derived collision flags after WorldGen and before publication. No blanket synthetic collision or player-controller changes. Confirmed failure before the fix and success afterward with `streamed_authored_obstacles_retain_collision`; all three installed-asset streaming tests and 68 ordinary scene tests passed. The Java/Rust comparison covered 11,932 matching collision/path/vision matrix triples; four unrelated water-property differences remain. Existing player coverage estimate unchanged. Interactive confirmation is still needed; full polygon/vehicle collision is not claimed.
- Final release build and 47 client tests passed. The actual-map release `--collision-trace` also passed ordinary character separation, sprint character bump, wall impact and tree trip, ending `COLLISION TRACE OK` (`target/stream-collision-live-trace.log`). `git diff --check` passed; no commit.

## Reported furniture, doors and fixed glazing (2026-11-30)

- The four reported authored doors were rejected by the old unlocked-only admission gate. The ordinary single-door context now distinguishes toggle, locked, barricaded and obstructed outcomes. It follows `IsoDoor.canBeOpenFromInside` (actual exterior flag, matching room identity, no `forceLocked`) and the owner-square static obstruction branch of `isDoorObstructed`. A denied keyless attempt no longer produces an unsupported-object error or an unchanged async snapshot. An inside unlock precedes obstruction, while a barricade prevents the unlock. Real-map tests classify both approaches and verify mutation/no-op at (8287,11660)#3, (8251,11670)#3, (8136,11670)#2 and (8135,11670)#3. The first is accessible from both interior sides; the remaining three are locked from outside and openable from inside in the tested fresh scene.
- The reported window (8139,11664)#2 is `fixtures_windows_wood_24`, a permanently fixed west-facing pane with `WindowLocked` and no `OpenTileOffset`. Java's constructor legitimately aliases open and closed sprites. The scene admits this specific original configuration rather than rejecting it as an invalid pair; it still disallows opening or breaking the permanent lock. The actual-map regression passes identity lookup from either side, smash and removal of the glass using the original sprite offsets. The existing original-asset locked-window controller test passed.
- Seven authored seating fixtures were compared with the actual original `MoverCollideProbe`: 80 spawn-region and 60 west-region ticks, byte-identical float bits, current squares and collision directions. Three chairs have `bed`/`BlocksPlacement` but neither solid flag and permit entry; a solidtrans chair, bench and one sofa half block entry, while the other sofa half admits entry through the original adjacent-window exception. The new ignored `real_authored_furniture_movement` test also passes with the Rust character movement branch. No collision flags were invented or changed. See `target/oracle/furniture-{spawn,west}.{java,rust}.txt` for local scratch output (not checked in).
- Scope: keyless, fresh ordinary doors; building key generation and inventory-key matching, saved door mutation, multi-part doors, vehicles, original audio/halo/Lua callbacks and broader window opening geometry remain outside this slice. The furniture differential is a bare original moving-object oracle, not complete interactive-player or visual parity. If another solid object is crossed in the desktop, obtain its actual square/sprite before modifying collision. No increase in player coverage score is claimed.
- Original scratch Java probe: real `IsoDoor.canBeOpenFromInside` and `isDoorObstructed` agree on all eight approaches; seven actual `ToggleDoorActual` calls with controlled initially locked, keyless player and normal role reproduce the permitted/denied outcomes. Natural per-chunk Java lock draws differ from the Rust live load order; the comparison controls initial lock state rather than claiming RNG parity. Original `checkKeyId` promotes a locked exterior building door to `lockedByKey`; that promotion is not reproduced until actual building keys are available. The denied open/closed result is nevertheless the same. Output `target/oracle/reported-doors-locked.java.txt`. The installed-map `real_reported_door_stream_publication` also passed: denied outside attempt leaves the worker unchanged, successful inside unlock publishes the actual sprite, lock flags and cleared collision to the foreground.
- Final validation: 68 ordinary scene tests, 47 ordinary client tests, all three previous streamed asset tests, the new fixed-window, furniture, reported-door and door-publication regressions, and the real-asset locked-window animation test passed. Release build succeeded (11 warnings); release `--collision-trace`, `--window-trace`, `--window-lock-trace` and `--window-work-trace` all ended OK. `git diff --check` passed. No commit; interactive retest requires restarting the old client process.

## Interaction integration and moved furniture (2026-11-30)

- Preserved incremental `recalc_properties` and original authored furniture flags. The original actual `IsoPlayer.postupdate` probe for four pairs of `trashcontainers_01_16` (including the inferred screenshot pair at (8268,11658/59)) and Rust character mover agreed on 190 positions/current squares/directional collision flags. These authored bins have neither solid flag and no movedThumpable state; the original polygon resolver did not change any of the sampled steps. Do not turn `BlocksPlacement` or `IsMoveAble` into collision flags.
- The actual Java `MovedBinPlayerProbe` sets `setMovedThumpable(true)` on the same bin (8268,11659)#1. From (8267.5,11659.5), 20 +0.07 X ticks with the authored state enter the bin (final raw X `460133a0`); with the moved flag all 20 retain X `46012e00`, Y `46362e00`, current (8267,11659,0) and east collision. `getSpecialSolid` and `testCollideSpecialObjects` both return that exact object index despite unchanged static flags. Implemented the saved `ObjectSave.moved_thumpable` branch and original ordered cardinal/diagonal special-solid checks, respecting actual adjacent window/hoppable exceptions. Four engine tests, installed-map `real_moved_bin_collision_publication` (raw coordinate bits, square, east collision, initial and FIFO worker/foreground publication) and animated desktop `authored_roadside_bin_player_movement` passed. Placement/moving furniture actions and the separate original IsoThumpable class remain unimplemented. Controlled flag injection is confined to the regression, not authored map loading or normal gameplay.
- `authored_seating_player_initial_and_streamed` drives the real animation-derived desktop movement for a passable office chair (8306,11689), blocked sofa half (8303,11688), and passable solidtrans sofa half beside an original window (8302,11688). All three outcomes and static flags agree with the earlier original bare-mover measurements before and after real streaming. No global alternative collision mode, invented furniture flags or blanket removal of solidtrans exceptions.
- `WindowGeometryProbe` invokes actual Java `IsoPlayer.doContextWindow` and `IsoWindow.ToggleWindow` on six authored windows with furniture opposite the actor: (8277,11696)#3, (8278,11696)#2, (8303,11699)#2, (8302,11688)#2, (8130,11662)#2, (8116,11681)#2. All six select ToggleWindow and open the genuine offset sprite. Two also have a fence on another edge. The old Rust strict admission denied them. Separate stationary context from bounded landing admission: permit opposite furniture and unrelated fence edges for stationary open/close while retaining identity, selected-edge, alarm, actual floor, actor-side, rope and other unsupported geometry checks. The six installed-map regressions pass exact open/closed sprite, checked mutation and denied bounded traversal/auxiliary action. The original Java canClimbThrough returns true for these sampled windows; the Rust conservative traversal restriction is still a known difference, not an original denial. Desktop traces animate successful opening/closing on (8278,11696)#2 and (8302,11688)#2 under a controlled unlocked start.
- `DesktopPlayer` now returns the exact selected DoorTarget rather than a bool followed by a second lookup. Its pending door identity prevents repeated requests before acknowledgement. `AsyncWorldStreamer` publishes the changed authoritative snapshot first, then a typed DoorResult/WindowResult; denied and stale requests are recoverable results, not fatal streaming failures. `StreamPublication` acknowledges before accepting any later snapshot. Window materials complete only after the requested state is confirmed; rejected commands cancel the pending action without consuming materials. Diagnostic feedback is English log/window title (including permanent window lock), not the full original sound/halo/Lua effects. `--door-trace` exercises actual E context for all four reported doors, opens/closes each permitted one, denies the three locked exterior approaches, and runs a real worker queue for (8136,11670)#2 including stale rejection, sprite and collision publication. `--reported-window-trace` drives actual window animation/input on the two stationary examples and the reported fixed window (8139,11664)#2, including permanent-lock failure, denied worker toggle, subsequent actual smash and glass removal with explicit acknowledgements. Headless traces, not an interactive visual test.
- Reproducible original probe sources retained in `tests/original_probe/{MovedBinPlayerProbe,WindowGeometryProbe,ReportedDoorProbe}.java`, identical to the measured scratch probes. Compile against the installed jar and use ServerHarness with a dedicated `target/oracle/pz-oracle-*` scratch directory. Local measured outputs: `target/oracle/moved-bin-player.java.txt`, `window-geometry.java.txt`, `reported-doors-locked.java.txt`; none are checked in. No golden replacements.
- Validation so far: 192 engine, 68 scene, 47 client ordinary tests; 14 original-asset player controller tests; 18 player golden hashes, collide, specialcollide and doortoggle golden hashes; three streamed scene tests, both reported-door scene tests, fixed-window, all six stationary-window, seven authored furniture, moved-bin publication, and two authored desktop regressions passed. The debug door and reported-window traces passed. Broader special/save-backed doors, original key generation/use/promotion, unimplemented geometry/alarms and original audio effects remain outstanding; this is a progressive port, not full player/world parity.
- Final validation completed: release client rebuilt successfully (11 warnings, no errors). Release real-map `--collision-trace`, `--window-trace`, `--window-lock-trace`, `--window-work-trace`, `--door-trace` and `--reported-window-trace` all passed. Offscreen GPU `--fbo-trace` passed, including 2371 changed window pixels and zoom cache statistics (176 hits, 25 builds, 12 evictions, zero direct-fallback groups). Final `git diff --check` passed. Binary: `target/release/zomboid-client`, rebuilt 2026-11-30 10:43:25 -0300. No commit or golden replacement. Interactive retest remains outstanding.


## Consolidated native interactions and key identity (2026-11-30)

- Native `IsoThumpable` (class 18) now has its own bounded field/bit-header reader and writer, separate from `ObjectSave.moved_thumpable`. Original constructed wall, door and whole-square collision/vision rules are represented. Base object modData, including `CustomLock`, roundtrips. The authored trash bin remains traversable without its moved state; the original special-solid/window exceptions remain intact.
- Ordinary doors check the actual recursive inventory key IDs; saved building IDs are read by cell and building meta identity from `map_meta.bin`. Unassigned IDs never authorize a match. Native key and key-ring objects retain separate superclass/subclass key identity, original container IDs, compressed item IDs and nested ownership. Key1's actual implicit Attributes and EntityScriptInfo components are encoded in the native format. Scoped saved-player key extraction uses the selected local SQL row, saved dictionary, bounded native item frames and transactional import; unsupported selected contents fail closed. This is not a general save writer or a full player restore. Fresh-world building key RNG ordering and all key-generation sources are still incomplete.
- Real four-section double doors (`fixtures_doors_fences_01`, anchor 8335,11551) and garages (`walls_garage_02`, 8293,11713..11716) use the original sprite pairs and coordinated section relocation/lock state. Cross-chunk counterpart sprites are prefetched; mutations recalculate affected squares and mark actual chunks dirty. Saved ordinary and constructed double-door groups and saved garage groups roundtrip through native chunk serialization in isolated fixtures. Partial groups, unsupported constructions, padlock/code-lock actions and vehicle obstruction are excluded rather than guessed.
- Counter-window positioning follows the measured original geometry on the six reported fixtures. Separate stationary admission, strict traversal corridor, original obstacle and obstacleEnd callbacks and actual Bob_ClimbWindow* animation tracks. Existing original fixed-window, rope and glass behavior remains bounded; no teleport or global collision bypass.
- Seven installed-asset scene regressions passed after native group roundtrip tests were added: real_double_door_cross_chunk, real_four_part_garage, real_window_toggle_with_obstructed_landing, real_reported_door_interactions, real_reported_door_stream_publication, real_moved_bin_collision_publication and streamed_authored_obstacles_retain_collision. The original-asset counter-window controller regression also passed. Earlier integrated suite revision: 197 engine / 69 scene / 47 client tests passed. These measurements precede the final key component and stale-group identity changes. The original `KeyInventoryProbe.java` was run headlessly against the installed Java game and produced actual key bytes, origin attributes, restored key bytes and a native ring container. The original isolated local-player save is absent on this installation; do not treat a missing-profile skip as a successful save restoration.
- Existing coverage estimate stays 48/104; no full player, graphical, vehicle, audio, arbitrary Lua, or persistence parity claim. New tests and original probe sources are intended to extend the existing regression set, not replace prior goldens.

- Final validation of this revision: 198 engine, 69 scene and 47 client ordinary tests passed (314 total). Three installed-script key tests passed: recursive ring import/transfer and duplicate-ID rejection; compressed key/ring player-prefix restore with strict rejection and an actual P38 keychain accessory; and byte-for-byte original `KeyInventoryProbe` Key1 creation, nonzero origin and native reload. The seven scene asset regressions above and the counter-window original-asset controller test also passed again (11 additional asset tests total). The building key metadata transaction test passed. The isolated original save fixture remains unavailable, so the native local-player database test has not been executed. All 22 selected release oracle hashes passed (18 player cases, collide, specialcollide, doortoggle and inventory), with no replacements of existing goldens.
- `cargo build --release -p zomboid-client` passed (10 warnings, no errors); actual executable `target/release/zomboid-client`, 25,862,424 bytes, built 2026-11-30 20:23:57 -0300, SHA256 `df255e89a940683559340f09c668f371fa251f7f8b3e3ff6883e2bafa1d5c233`. On that binary `--door-trace` passed the four ordinary doors, worker denial/pending/open/stale/close, and both four-section groups including FIFO publication, full unload/reload and subsequent closure. `--reported-window-trace` passed stationary, permanent-lock, smash/clear and async rejection tests, plus both real counter traversals (8278,11696 -> 8278,11693; 8302,11688 -> 8302,11689) through held E and the contextual menu, with the actual start/loop/end clips, exact collision span and landing. Offscreen `--fbo-trace` passed on AMD Radeon RX 7600: 2371 changed window pixels, 176 zoom-cache hits, 25 builds, 12 evictions and no direct-fallback groups. Headless verification, not interactive visual acceptance.


## Saved physical/contextual interactions and isolated native export (2026-11-30)

- Source-backed native class 27 barricades, wooden/metal/bar health and vision, constructed-container key and code-lock checks, square extras, and repaired saved world-object membership indices. Partial double-door relocation and garage section traversal respect resident squares. The adjacent original-UI door menu shares the exact E target and worker acknowledgement path. Still no metal construction/removal, padlock installation/removal, code entry, distant walk-to actions, or new combat.
- Original fixture probes: SavedPlayerFixtureProbe produces a real 3228-byte IsoPlayer.save record (five top-level items plus one nested key), original 365-byte inventory and 545-byte original load/resave, independent SQL envelope, map_meta and map_basements. Rust strict canonical admission matches the actual Java normalization and roundtrips a changed key. Original metagrid fixture checks all 9978 building identities. VehicleDoorObstructionProbe supplies four native BaseVehicle records, eight exact polygon comparisons and 880 intersection booleans. Static saved geometry only; original physics and dynamic vehicle collision remain unported.
- Native isolated overlay: `target/release/zomboid-client "$PZ_ROOT" 32_45 --save /path/to/existing/save --export-native-interactions /path/to/new-output`. Close after pending interactions complete. Requires supported expanded player restore; the new output must not exist or be inside the source save. Output contains only exported modified chunks, original available metadata and standalone player_inventory.bin, with COMPLETE.txt last. Do not treat the overlay as a full playable original save or replace a personal players.db. Untouched opaque item groups are preserved; unsupported states, stale container identity or unproven IDs reject export. The installed-map native-door test exports a parked mutation, reloads the new chunk and verifies open/unlocked state and collision. General full player rewrite, full save transactions, mutable vehicle persistence, original save acceptance and broader container/transfer coverage remain future requirements.
- Validation: 204 engine / 71 scene / 47 client ordinary tests passed, 9 installed-map scene fixture tests and 1 original meta fixture test passed, 5 original item/player fixture tests and 2 GPU page tests passed. Two initial fixture failures were traced to original setCustomName behavior and resolved using an independently measured Java load/resave, not by replacing goldens. All fixtures remain under target/oracle; only probe sources are tracked. Coverage remains conservatively 48/104, not a full-game estimate.
- Final release validation: `cargo build --release -p zomboid-client` succeeded (13 warnings, no errors); executable `target/release/zomboid-client`, 26,112,296 bytes, built 2026-11-30 21:07:35 -0300, SHA256 `18c6449e9659cbc1c203ff4b58bf6edd2810fbb6e202fea5cb42820908f3e489`. Fresh release `pz-dump` matched all 22 existing selected goldens (18 player cases, collide, specialcollide, doortoggle, inventory). Release collision and offscreen FBO traces passed on the installed map/GPU, with 2371 changed window pixels and 176 hits / 25 builds / 12 evictions / zero direct-fallback groups. No golden updates. Unknown resident vehicle records can conservatively reject a door context before a definitive locked/barricaded outcome; full original unknown-vehicle handling and interactive visual acceptance remain outstanding. Closing with a pending physical interaction can reject export; finish all interactions before requesting export.
- Final release door and reported-window traces passed: four ordinary doors, both four-section groups with FIFO/stale rejection/unload/reload, stationary window interactions, both counter-window routes via held E and contextual menu, and the reported fixed window. Final installed-script rerun passed all four selected tests (three key/inventory cases and installed GPU page-budget case). Total distinct additional asset/fixture tests: 18. All validation output stays local under target.

## Native player/world snapshot transaction and constructed locks (2026-11-30)

- Baseline: published 82f7595949dcfe014431ef65ecced21a2f7d5f36. Original local screenshots remain untracked. No combat milestone.
- Native player persistence now rewrites admitted v249 player inventory/position/Stats and remaps original hand and worn indices by stable registry/item identity. Unsupported groups/tail bytes are preserved, but unsupported live state and unresolved references are rejected. Real original mixed player record: 3228 bytes -> Rust 3408 bytes; original Java reload consumed every byte, confirmed changed coordinates, key 1111 (7349) and key 3333 (7342) inside ring 2222, and all 24 Stats bits. Original shirt/hand fixture tests actual reorder [7777,1111] -> [1111,7777], reference preservation and rejection of removed referenced item.
- `target/release/zomboid-client "$PZ_ROOT" 32_45 --save /path/to/offline/source --export-native-save /path/to/new-copy` uses private same-filesystem staging, a guarded SQLite row update, dirty resident/parked native chunks and unchanged files, with Linux no-replace atomic publication. No original save is overwritten. Close after pending actions complete; an export error keeps the session open. Source metadata checks reject changes and sidecars; do not run the original against the source simultaneously. Old overlay mode is retained. Restart regression passes with a real opened authored door parked before export, actual nested key transfer, changed hunger, matching coordinates, opaque file preservation, unchanged source database, existing destination rejection, stale row/source rejection and staging cleanup. See COMPATIBILITY.md for precise limitations.
- Constructed locks implement keyed and combination install/remove primitives based on original Lua, item scripts and original native crate fixture (8283,11667)#1, including consumed/returned items, nested matching keys, wrong code and stale-target denial. Keyed local context actions are wired through DesktopPlayer, staged inventory/RNG and authoritative worker validation; same-square/cardinal reach is bounded, with original wall exclusions and conservative window rejection. No original code dialog or distant pathfinding. Obstruction evaluation occurs after lock/barricade gates; unsupported saved vehicle records yield explicit unknown obstruction without overriding earlier lock outcomes. Actual Java lock probe confirms matching and nested key admission and denial with wrong/missing keys or a code lock. Native crate reload and installed-script action tests pass.
- Final combined ordinary suites: 204 engine, 72 scene, 47 client (323 passed, zero failures). New ignored client restart/mixed/reference tests all passed; four selected original-asset engine tests passed. No golden replacements. Remaining: full live character/equipment/body restoration and serialization, code-entry UI, metal barricade construction/removal, full inventory reach and distant context/pathfinding, key generation RNG, dynamic vehicles, original game acceptance of whole snapshots, visual interactive acceptance. Engineering index remains 48/104, not a complete-game percentage.
- Final fixture validation: 19 selected ignored tests passed (3 client, 4 engine, 12 scene), including original equipment indices, actual native lock chunks, both partially resident group fixtures, original saved vehicle differential, reported doors/windows, authored furniture and moved-bin streaming. Original Java reload also accepted the Rust-reordered equipment fixture (primary 1111, worn 7777, remainder 0). Final release build succeeded with 13 warnings; executable 26,355,416 bytes, 2026-11-30 21:45:08 -0300, SHA256 c9b8cd3b49c621648e3c1c14f7e3971f136af71b5e4ce767bf4879ff871de353. Release native save restart and collision traces passed; offscreen FBO trace on RX 7600 passed with 2371 changed window pixels, 176 hits/25 builds/12 evictions and zero direct fallback groups.
- Final release door and reported-window traces passed all four authored doors, four-section double door/garage FIFO mutation and unload/reload, both counter crossings by E/menu, fixed pane lock failure, denied async action and smash/clear. Fresh release pz-dump matched 22/22 selected existing golden hashes (18 player, collide, specialcollide, doortoggle, inventory). All five release traces exited zero. No goldens modified.

## Live hand restoration, original combination dialog and metal sheet substrate (2026-11-30)

- Baseline: published bec04db024f1b6c025f5e3a36fa7e197ccf95f34. Continue persistence and contextual interactions; no new combat.
- Both original saved hand index pairs now resolve admitted live item identities, and the native writer updates editable hands while independently protecting opaque or inconsistent original slots. Worn references remain opaque; complete clothing/body restoration is not established. Original Java hands probe accepts the Rust held/cleared 3408-byte BLOBs with zero remainder, including held Base.Nails ID 4444. The native restart trace now additionally checks the actual equipped item.
- Adjacent constructed-storage combination lock install/remove uses the installed ISDigitalCode layout and logic, scoped single-digit field adapter, actual original context menu and existing staged timed action and authoritative worker. Code 000, wrong removal code, cancellation, sub-tile movement and stale mutations are denied; correct action consumes/returns real items and changes native saved lock state. General textbox editing, distant walk-to and full original Lua action queue remain unported.
- Original MetalBarricadeFixtureProbe measures original native class 27 sheet addition/removal (condition 5/10, 2500 health, damaged north sprite, torch uses 10 -> 9 -> 8, returned condition 5/10). Rust scene primitives compare the actual native class fields and directional sprite, check real material consumption/return, stale denial and native chunk reload on an admitted authored window. The initial original saved-window fixture was correctly rejected by the existing geometry guard; the revised test retains that guard. No desktop metal action or async metal commit yet, no bars, complete welding tool codecs, XP or construction metadata. See COMPATIBILITY.md for exact scope.
- Engineering index unchanged at 48/104; preserve existing goldens and user screenshots. Full character/world lifecycle, arbitrary item transfer, original game acceptance of whole snapshots, dynamic vehicle physics and exact fresh key generation remain open.
- Final debug validation: 204 engine, 73 scene and 47 client ordinary tests passed (324 total); 21 selected ignored installed-asset/fixture tests passed (4 engine, 13 scene including metal, 4 client including code dialog and native restart). Original Java held/cleared and sheet control probes exited zero. No golden replacements.
- Final release: `cargo build --release -p zomboid-client` succeeded (13 warnings, no errors), 26,429,088 bytes, built 2026-11-30 22:17:03 -0300, SHA256 `96003213b06a5267c6978c8693a1e02aa7c6035d545d81c41b9fbdf5d96c6394`. Fresh release pz-dump matched all 22 selected existing golden hashes. Six release traces exited zero: native save restart with held item, original code-lock menu/dialog/timed action/worker/reload, reported doors and both grouped door families, reported windows and both counter crossings by E/menu, collision, and offscreen FBO on RX 7600 (2371 changed window pixels, 176 hits/25 builds/12 evictions/zero direct-fallback groups). No original interactive game or personal save used.

## Native clean eyewear and playable sheet-metal window work (2026-11-30)

- Baseline aaa68fbf164b8e4ae84e67e60ced4c7d0625ae68. Extend the existing native transactional snapshot and physical interactions without starting another combat milestone.
- Restore and serialize admitted Base.BlowTorch and the clean static Glasses/Aviators/Sun accessory class with source-derived ItemVisual/Clothing encoding. Resolve base:eyes by actual native registry/item identity and protect opaque worn entries. Both original hand pairs remain independently checked. Do not replace unsupported item groups or invent IDs.
- Wire the installed context-menu widget to timed sheet-metal installation/removal on admitted adjacent ordinary windows: exact equipped root handles, original BlowTorch animation, fuel/material and condition, revalidation, staged native exportability, authoritative FIFO worker acknowledgement and native chunk persistence. Native saved frame/grass admission is bounded by actual classes and properties; no collision reroutes fabricated.
- Integrated real-map test passed (66.99 s): original inventory menu wear replacement, interruption before/during animation, stale mutation rejection, worker confirmation, parked export, native restart, synchronous removal and second restart. Original Java accepted the 3287-byte Rust player BLOB, torch=9 secondary=none worn=5554 consumed=5552 remainder=0. Ordinary suites: 47 client, 204 engine, 73 scene (324 passed, zero failed).
- Remaining: arbitrary clothing/attachments and nested inventory subclasses, MetalBar weapon codec and bar actions, door welding, automatic equipment/approach/pathfinding, original timed-action modifiers, welding XP, construction metadata, audio, full body/trait/XP persistence, complete original-game save acceptance and exact fresh-world key RNG. Engineering index remains 48/104.
- Final installed-asset/fixture validation: 23 selected ignored tests (5 client including welding, 5 engine, 13 scene) passed. The new release build succeeded in 3m15s (13 warnings), 26,570,136 bytes, built 2026-11-30 22:53:56 -0300, SHA256 `0e94619aa9845555e0168bb5638943192369f07c5af3c07403a3983979d686ad`. All 22 selected existing oracle hashes matched with the freshly built pz-dump. The release welding trace passed, with its rewritten player BLOB byte-identical to the original Java-verified record (SHA256 `de1b92ac0de4b810849aae83f48e344c095b0a316d643785f5ac7fc59d5a1746`).
- All 12 fresh release traces exited zero: welding, native save, code lock, doors/groups, reported windows/counter traversal, collision, GPU FBO, equipment including offscreen hammer/crowbar/glasses rendering, inventory, Lua inventory, wooden window work, and 120 headless ticks. FBO on RX 7600: 2371 changed window pixels, 176 hits / 25 builds / 12 evictions / zero direct-fallback groups. The equipment rendering trace reports existing unsupported Hammer.headcondition and Crowbar.researchablerecipes tooltip branches; these are not claimed complete. The welding clip is verified by the headless player trace, not a dedicated GPU torch-model capture.

## Native metal bars, welding XP and construction-zone milestone (2026-11-30)

- Baseline f4cc839f8082e59f8d7adcfeded5a2ca5992c735. Extend the persistence and physical interaction work without starting combat. The original Java bars fixture provides native stock/modified weapon records, torch, four bars, clean nose/eye accessories, nested key and XP, native chunk control and exact construction-zone differential.
- Admit only stock Base.MetalBar HandWeapon subclass bytes and the two clean nose accessories alongside existing eyewear. Preserve both hand-index pairs and independent original worn locations, protect opaque clothing, and retain nested key ownership. Original inventory grouping is unchanged; the trace expands the Steel Rod stack to select exact ID 6104. Fix default root/loot selection when a reachable KeyRing exists.
- Wire installation and removal of bars on admitted adjacent ordinary windows, first-three consumption with fourth-bar condition, one torch charge each, returned original condition-1 bars. Reuse original timed-action modifier formula; nominal duration is not full original constructor/queue or modern build-entity timing parity. Stage XP 70 to 76, level 0 to 1, book expiry, and preserve all unrelated native XP bytes. Existing map_zone projection marks the single selected native construction flag and preserves all other bytes and sentinel records through worker publication and native snapshot.
- Integrated debug test passed in 73.37 s: actual manual equip/unequip, accessory replacement, cancellation, stale rejection, exact FIFO acknowledgement, parked save and two restarts. Original Java read the installed 3811-byte and removed 3872-byte player records completely (torch 9/8, returned bars 0/3, XP 76, level 1, multiplier 0, worn 6110/6112, nested 6121). Full 291710-byte zone file equals Java's one-byte control at offset 130364. Release records are byte-identical: installed SHA256 `c11aac45f695386483f35760b310710366a8945e4ec59b646813d31b649c2cfb`, removed `b5a9acb1819700beb045d6dcd4e021fef87d076639e1904fefee4c0b66c0e2c7`.
- Ordinary Rust unit tests: 47 client, 206 engine, 74 scene (327 total), zero failures. All 22 selected original oracle hashes match with the rebuilt release pz-dump. The 127 additional oracle harness cases in cargo test were not counted as real differential validation because the separate PZ_ROOT variable was not supplied.
- Remaining: automatic equip/approach and modern build-entity context path, wider door geometry, recursive material handling, general HandWeapon/clothing/attachment and player body codecs, arbitrary XP and action callbacks, original audio/world noise, general construction-zone semantics/other actions, exact fresh-world key RNG and whole-game interactive acceptance. Engineering index remains 48/104.
- Final validation: 25 selected installed-asset/native-fixture tests passed (6 client including the integrated bars trace, 5 engine, 14 scene). All 13 fresh release traces exited zero: bars, welding, native save, code lock, doors, windows/counter traversal, collision, FBO, equipment rendering, inventory, Lua inventory, wooden window work and 120 headless ticks. FBO retained 176 hits, 25 builds, 12 evictions, zero direct-fallback groups and 2371 changed window pixels on RX 7600. Take All still completed in 414 ticks. Existing unsupported Hammer.headcondition and Crowbar.researchablerecipes tooltip branches, headless clock without save time/day length, and dedicated GPU comparison of torch/bar/nose accessories remain limitations. Release binary 26,659,352 bytes, SHA256 `a77eb535e33fd1e7b7eb4e40473094022e3a7ca8bc40158f5f6285a66583a932`; build succeeded with warnings. No golden files were rewritten.

## Contextual native door metal construction (2026-11-30)

- Baseline 674ca4ed799edc9aaa94be4502b13dc42eacc8ad. Extend existing metal construction/persistence rather than start combat. Admit ordinary single IsoDoor and constructed IsoThumpable doors with original canBarricade; reject double/garage sprites and unsupported geometry/class state. Share the existing metal action and native transaction rather than duplicate material/XP/zone handling.
- Original Lua menu and equipment queue, actual ID reservation, bounded local cardinal BFS using resident standability and collision, animated walking with replanning, explicit closure of the original door and exact authoritative acknowledgement are connected to DesktopPlayer. No teleport, fabricated group sections, or arbitrary inventory codec admission. Native serialized door identity rejects concurrent health/metadata changes. Original source-backed saved vehicle geometry also participates in bounded approach admission.
- DoorMetalFixtureProbe uses original constructors, sprites, ToggleDoorActual, IsoBarricade and native serialization. North ordinary sheet and west constructed bars each have health 2500, torch charges 10 -> 8 -> 6, XP 70 -> 82, returned sheet condition 5, returned three bars condition 1. canBarricade=false rejected. The initial integrated debug trace passed in 68.23 s, including movement/auto-equip, cancel before/during welding, stale worker rejection, exact zone differential, parked export and two restarts. Original Java consumed both Rust player BLOBs (3589/3675 bytes) and both native chunks (1428/1394 bytes) with zero remainder, retaining key 7301, constructed health 300, worn IDs 7110/7111 and nested key 7121. Chunk control differs only in blending-modified flag and CRC; complete zone file matches.
- Remaining: full original navmesh and distant non-metal/lock actions, recursive material transfer, arbitrary clothing/HandWeapon/container codecs, complete animation/timing/audio/build-entity lifecycle, wider geometry and grouped/locked door semantics, dynamic vehicles, exact fresh-world key generation ordering and whole original interactive acceptance. Engineering index conservatively stays 48/104.
- Final release validation (2026-12-01): 327 ordinary tests (47 client, 206 engine, 74 scene), 27 selected installed-asset/native-fixture tests (7 client, 5 engine, 15 scene), 22 unchanged oracle goldens and 14 fresh release traces passed. The 127 additional harness cases without PZ_ROOT are not counted as actual differentials. Traces: door-metal, bars, welding, native-save, code-lock, doors, windows, collision, FBO, equipment, inventory, Lua inventory, window-work and headless. RX 7600 FBO retained 176 hits, 25 builds, 12 evictions, zero direct-fallback groups and 2371 changed window pixels; Take All completed in 414 ticks. Headless clock still requires save time/day length. Independent original Java verification of the release outputs exited zero; both player and chunk records consumed with zero remainder. Release chunk differences are confined to the blending flag and CRC; full zone files equal original. Final `cargo build --release -p zomboid-client` succeeded with 14 warnings; executable 26,799,360 bytes, SHA256 `60797700c471acb012d863560bcfa81525c51a26920c54e15b24cc8000fbc392`. No new combat, group mutation or door-padlock parity claim.

## Resident contextual locks and nested welding materials (2026-12-01)

- Baseline `cab6f15d70f7748e4114fcb19dc2d46ba7db78bf`, original 42.21.0/v249. Consolidate physical interactions and native persistence before combat. Add distant door/storage lock selection, exact native record/group identity, bounded resident cardinal route and original animated controller approach; reject ambiguity, stale targets and interrupted actions. Original group helpers retain their measured partial transitions, while gameplay cannot unlock or move an incomplete group.
- Scope storage keyed/code actions with exact item ownership, original timer modifiers, one-shot completion, delayed original code dialog and staged native serialization. No generic padlock-on-door admission. The accepted lock mutation is still mirrored locally; a separate authoritative FIFO acknowledgement and stronger dialog-lifetime identity checks remain next integration work.
- Admit only Base.Plasticbag/Base.Garbagebag material containers, preserve nested identity and ownership, and run installed Lua inventory transfer/equipment before shared door/window metal work. Reject exhausted/broken tools, invalid identity, opaque classes, changed ancestry and material order. Already completed transfers are not undone on cancellation. Direct equipped-material preflight remains required.
- Original Java fixture nested mode creates two real native bags, preserving item IDs 7130/7131, container IDs 8130/8131 and untouched bar 7105. Rust trace exercises distant door close/reopen, cancellation, timed transfer, welding, parked export and two restarts; original torch charges and welding XP/returned condition, worn/keyring references and native zone state remain checked. Nested window execution still needs a dedicated end-to-end fixture.
- Remaining priorities: lock publication boundary, contextual keyed action and nested-window regression, source-proven wider door/lock/container semantics, complete original navigation and dynamic vehicles, remaining player/body/item/XP codecs, animation/timed action/audio callbacks, whole-save original interactive acceptance and exact fresh-world key RNG. No combat milestone or invented RNG. Engineering index remains 48/104.

## Standing blunt melee integration (2026-12-01)

The first weapon-combat slice uses the original player aim action group and
its melee child, installed animation sets, weapon script fields and
AttackCollisionCheck animation events. The desktop accepts primary-hand
Hammer/Crowbar/Plank/MetalBar definitions admitted by the existing live
inventory factory and melee script checks. Only ordinary stationary aimed
blunt attacks are admitted, with exact equipped item identity, same-level
resident cone/range and obstacle checks, hit/miss/critical animation nodes,
endurance loss, and original-engine IsoZombie.Hit damage, stagger,
knockdown, recovery and death/corpse state. The old unarmed Space path is
unchanged.

The world still uses diagnostic zombie markers and placeholder chase
outside native hit reactions. A native actor is lazily constructed on its
first admitted hit; its health and reaction state persist while the marker
is active. Marker centers are used instead of animated head/pelvis samples.
The combat bridge uses a separate seeded zombie world and the existing
ordinary stagger reaction branch; it does not reproduce named
ZombieHitReaction graphs, full world RNG, audio, XP, weapon wear, armor,
floor attacks, grapple, moving attacks, generic weapons, corpse rendering
or native world save of zombie actors. Unsupported behavior is not claimed
as parity. No full combat score revision yet.

Interactive: launch the client with the existing equipment demo
(`--equipment-demo`), equip Hammer or Crowbar in inventory, close
inventory, hold right mouse or left Ctrl to aim, then left-click while
stationary. Do not use `--no-zombies` if testing marker targets.
The headless `--melee-trace` runs against the installed map and exercises
equipped one-/two-handed weapons, rear-target rejection, endurance,
repeated damage, knockdown and native death. The asset controller test
`real_player_asset_blunt_melee` checks hit, critical and miss clips, one
contact per attack, and recovery. This is an integration test using the
original assets, not a new Java differential or complete graphical parity.

Validation: 206 engine, 74 scene and 47 client unit tests passed in the
integration round; the original-asset controller test and existing
`--shove-trace` also passed. The final release build and
`--melee-trace` passed: Hammer reduced target health to 1.6290761,
Crowbar to 1.3780125; three additional contacts completed native
knockdown and death with health 0. No original golden files changed.

## Moving melee, floor stomps and fresh cutting weapons (2026-12-01)

Ordinary aimed melee now uses the original melee child from both Aim and
Strafe, preserving animation-driven movement and collision resolution during
the swing. Run, sprint and crouched attack initiation remain outside this
slice. The contact is emitted once by the installed animation graph, with
equipped-item identity and target reach checked at impact. Moving and
stationary transitions preserve the existing hammer/crowbar path.

The live inventory and hand-equipment bridge admit the stock HuntingKnife,
Machete and MeatCleaver, including their implicit fresh Sharpness=1.0
attribute and indexed weapon visuals. The knife uses the original knife
animation and MeleeStab event; the other two use the original swinging
category. The respective SmallBlade, LongBlade and Axe perk queries are
used. Ordinary knife critical attacks are suppressed as in the original
non-close-kill branch. Long-blade death uses the original HeadSlice sound
selection. This does not implement close kills, arbitrary weapons,
sharpness changes, weapon wear, or new native weapon save formats.

Stationary Space selects a living native OnGround actor when no standing
shove target takes priority. The original Stomp state/animation supplies
the contact and cooldown; six samples from the native animated skeleton
(head, spine, calves and feet) feed the original ten-point 0.3-tile
collision ray. Damage accounts for strength, shoes, fatigue and hit
location, then uses the native zombie hit lifecycle and floor-reaction
graph. Target selection is bounded to marker center/head/spine samples,
rather than the complete original prone hit-list geometry. The older
unarmed standing shove remains unchanged. Moving stomps, prone weapon
swings, crawling conversion, complete zombie population/AI, graphical
zombie models, full shared-world RNG, armor, XP and exact special reaction
parity remain outside this slice. No new Java differential is claimed.

Use `--combat-demo` in a fresh world to seed the three cutting weapons
(or combine with `--equipment-demo` for the existing blunt weapons).
Equip the weapon in inventory, close inventory, hold RMB or left Ctrl,
then left-click while standing or walking. Stop moving and press Space
near a living downed zombie to stomp.

Validation: the installed-asset controller tests passed for the prior
blunt path, moving swings (including movement starting/stopping during
the attack), knife, and unarmed/one-/two-handed stationary stomps
including aiming. The debug `--melee-trace` passed against cell 32_45:
old hammer/crowbar damage and death, moving HuntingKnife (0.25098377
tiles of resolved movement, health 1.644558), MeatCleaver (1.7192769),
Machete (1.357301) and a native floor stomp (1.1179707 -> 1.0670798,
floor reaction observed). No golden updates or coverage-score revision.

Final validation: 207 engine, 74 scene and 47 client ordinary tests
passed, plus both installed-asset melee controller tests and the existing
`--shove-trace`. The release build and expanded `--melee-trace` passed
with the same combat results as debug.

### Desktop combat input regression

The optional fresh-world `--combat-demo` now equips HuntingKnife, or
Hammer when combined with `--equipment-demo`. The previous demo only
seeded items. A world LMB press while aiming is latched for up to six
simulation ticks, until accepted by the controller, so a press/release
between frames or on initial Aim entry is not lost. Releasing aim,
opening inventory or losing focus clears the pending request. Held
attacks retain the previous repeat behavior. Keyboard modifiers are
sampled from both native modifier events and physical key codes; aim
still takes precedence over running in the original controller. Fatal
player-controller errors are reported directly in the terminal and
window title instead of only through the logger.

The headless `--controls-trace` uses the desktop input latch and
modifier sampling with the full combat/equipment demo in a clear real-map
corridor. At cell 32_45 near (8284.5,11658.5), the verified clear spawn
(8283.5,11657.5) gave 1.3696284 tiles walking and 2.60661 tiles running
over 30 ticks each. A released-before-first-tick click on initial aim
entry caused exactly one native Hammer hit (health 1.7214351) and
completed the original Bob_Attack1Hand01_Hit animation. This is a
desktop-input adapter and real-map regression, not a physical mouse or
keyboard recording. The original close-range, unarmed aimed attack and
other combat limitations are unchanged.

### Locomotion presentation and combat responsiveness (2026-12-01)

Following reports of incorrect Shift running and stiff combat, the desktop
render sample now interpolates across ordinary action-state transitions,
keeping position, skeleton and camera on the same timeline. Existing guards
for teleports, floor changes and large turns remain. Equipment movement and
equipped weapon queries read live item handles and their original script
indices without rebuilding the inventory script registry on every tick.
No arbitrary movement speed or animation scale adjustments were made.

The controller preserves live mouse aim during ordinary melee and uses the
original attacking turning condition, critical speed multiplier and charge
reset. The desktop attack latch consumes a pending click only on entry into
a new melee, shove or stomp, rather than while a previous attack is active.
The original shoveAim child and its animation events now support stationary
and moving aimed shoves, including non-firearm equipped weapons. Aimed
unarmed LMB and ordinary swings within MinRange request a shove rather than
discarding the attack. Contact range falloff uses the base weapon reach,
not the skill-expanded admission range. Standing shoves now invoke the
native IsoZombie hit/reaction path with ignoreDamage, and the marker's
stagger timer follows the native reaction. A fresh marker does not inherit
an old actor's health. The interactive client preloads reaction assets at
startup instead of initializing them on first contact (startup/memory cost
is moved, not eliminated).

Validation: 209 engine and 50 client ordinary tests passed, no failures;
22 engine and 20 client tests remain ignored by default. The installed-asset
locomotion, blunt melee, moving melee/stomp, aimed-shove, unarmed-shove
and aim/strafe tests passed.
The release build and all three real-map traces passed. In cell 32_45 the
controls trace held movement for all 30 walking ticks and run for all 30
Shift ticks, with respective displacements 1.3696284 and 2.60661 tiles.
The short-click Hammer trace produced exactly one hit. Melee trace covered
Hammer, Crowbar, HuntingKnife, MeatCleaver, Machete, death and floor stomp;
the shove trace completed its single and nine-contact held scenarios.
The gait displacement matches the earlier release: this is a presentation
and responsiveness fix, not a change to the underlying running speed.

No new Java differential, graphical gameplay recording or comparable
interactive frame-time benchmark was performed. The shove trace checks
the existing contact markers; native critical shove knockdown and health
preservation are not independently asserted there. Special jaw-stab close
kills, firearm shoves, non-aimed moving shoves, run/sprint/crouch attacks,
complete zombie rendering/AI and other earlier combat limitations remain
outside this slice. No golden or historical coverage-score changes.

### Neutral character creation and desktop combat controls (2026-12-01)

The original IsoWorld calls IsoGameCharacter.applyTraits after player
construction. The ordinary desktop neutral profile now initializes Strength
and Fitness at five, including original perk XP thresholds (37500 each),
descriptor boosts of three and capacity 12. The constructor and native
save decoder remain separate; admitted save progress replaces the neutral
profile and recalculates capacity. Full professions, trait creation and
LevelPerk Lua events are not implemented. Unsupported saved progress
continues to use the neutral fallback.

Physical Shift/Alt no longer veto aimed attacks; aiming takes precedence
over movement gait while the attack is admitted. Interactive startup and
controls trace share the same explicit demo initializer. No demo equipment
is added to ordinary startup.

The debug real-map controls trace compared empty inventory, equipment
demo, combat demo and both. Starting loads were 0, 6.6, 3.3 and 9.55 against
capacity 12. All four held walk, run and sprint for 30 ticks, moving
1.6069466, 3.5108645 and 4.558899 tiles respectively without HeavyLoad.
Each independent stationary fixture completed exactly one unarmed shove,
Knife or Hammer contact both with and without Shift (eight cases).
The initial post-sprint fixture did not admit its target; the stationary
contact check now starts at the verified clear corridor spawn, separately
from the gait/stop regression. This is not a physical input recording.
The real-map melee and shove traces also passed (blunt, cutting, death,
knockdown, floor stomp and nine held shove contacts). Engine 210 and client
50 ordinary tests passed before concurrent zombie/wound changes. The
release rebuild was interrupted by compilation errors in the separate
in-progress wound extraction; final release validation is outstanding.

## Native live zombies, ordinary outfits and floor combat (2026-12-01)

The desktop now owns resident IsoZombie instances, with scene markers as
projections rather than a second health/movement simulation. Actual action
groups, animation tracks, root motion and skeletons run in the desktop tick.
Native resident collision, path and vision matrices are published together
on rebuild and streaming updates. This fixes the stationary zombie while
its lunge animation produces motion. Ordinary resident path requests,
exterior spotting with the source-derived climate bridge, player footstep
world sounds, alerted turning, attacks, defended bites, wound evolution
and bounded fatal player reactions are connected. Headless scenario
stand-ins retain their separate deterministic path.

Ordinary zombies now select their outfits through installed clothing.xml,
ZombiesZoneDefinition, DefaultClothing, UnderwearDefinition, BodyLocations
and hair/beard definitions; the persistent outfit seed resolves real
ItemVisuals. The renderer applies authored body masks, texture choices,
tints/hues, UV layers, decals and skinned garment meshes from the installed
assets. Each actor retains its selected appearance and cached GPU model.
An offscreen draw through the normal shared-depth render path produced
target/live-zombie-outfits.png: eight actual outfits, four to seven
garments per zombie, zero omitted assets in that fixture. Hair/beard
selection is retained, but rendering hair/beard models is not yet wired.

Space selects a prone target using the actual head midpoint, pelvis and
dress-front bone, instead of treating the actor center or a knockdown flag
as the prone geometry. Contact evaluates the six real stomp bones from the
completed simulation pose, including during admitted floor reactions and
get-up, without re-evaluating a live skeleton during target selection.
The live stepped-on check tests the original four bones with the player's
actual forward direction; prone actors are excluded from standing pushes.
The original live combat fixture knocks down an actor, positions the player
near the spine using collision-resolved movement, then presses Space via
the same tick bridge used by normal gameplay. The installed clip
Bob_AttackFloorStamp reduced health 1.1451983 -> 1.0826952 and entered the
floor reaction. The fixture's critical hammer hit is controlled setup;
this does not constitute a physical keyboard recording.

Validation before release: 240 engine, 74 scene, 51 client ordinary tests;
installed-asset outfit seed replay, male/female clothing compositor,
live outfit/stomp, GPU outfit render, pursuit/bite wound, footstep hearing,
alerted turn, defended bite and fatal player animation tests passed.
No new Java differential is claimed for the live changes.

Remaining limitations include original outdoor population/virtualization,
actual lighting buffers and complete interior visibility, general clothing
defence/damage and blood/dirt overlays, hair/beard rendering, special zone
outfits, corpse lifecycle and zombie/player save persistence, crawler
conversion, eating bodies, obstacles/special attack states and complete
world RNG/AI parity. The existing provisional spawn list remains distinct
from the original population manager; the indoor population substrate is
not wired into runtime spawn scheduling. Unsupported state branches are
explicitly reported, not replaced with marker simulation.

Final release validation: the optimized client and pz-dump built
successfully. The real-map melee trace passed all standing blunt/cutting
contacts, knockdown, death and live clothed-actor stomp
(1.107655 -> 1.002111); the controls trace passed all four inventory
configurations and all eight aimed attacks with/without Shift. Twenty of
twenty-one selected historical oracle hashes match, including all five
zombie oracles, player combat, movement, pathfinding and climate.
Actioncontext remains the known historical discrepancy: current
15d0a609d61fdd5be37e388374a7d8160212bb125921e67c82bd12268f7bdbe4
equals the previously recorded interactions15 baseline and interactions17
current output (target/interactions17-historical.log), but not the older
Java golden 7085c8f3ae055e6d57d728193d16298bed43db1e3a3c401d12590f5910d22ceb.
No golden hashes were modified.

### Native firearm and melee-combat increment (2026-12-01)

The original stock Base.Pistol, Base.9mmClip and Base.Bullets9mm now use
native live inventory identities, magazine and chamber state, feeding,
manual rack, dry fire, and source-derived jam checks. R selects a supported
root-inventory magazine/reloads it from loose rounds as needed, inserts it
and racks when required; X manually racks. RMB or Ctrl aims, LMB fires.
Original handgun and magazine animation contacts drive mutations, not
arbitrary elapsed-time ammo changes. The opt-in fresh-world
`--firearm-demo` seeds the actual unloaded pistol, one empty magazine and
three loose rounds without changing normal initial inventory.

Live pistol targeting uses the original installed Human skeleton and
ragdoll body-part/anchor definitions, with box/capsule intersections and
separate camera and muzzle rays. The actual animated Prop1 bone and
Handgun03 muzzle attachment produce the firing direction. The bounded
same-level path admits clear resident LOS/open doors only. Body-part
selection, source-derived chance/damage, outfit-derived protection,
non-ragdoll hit reactions, aiming XP and world noise are connected to
native zombie actors. This does not implement the entire original Bullet
physics scene, and it is not a distance-only substitute for hit geometry.

Melee now consumes the original animation contacts for supported armed
floor attacks (one-handed, two-handed and knife), and applies the original
floor-specific damage modifier. Admitted melee condition, hammer head
condition, blade sharpness, combat/maintenance XP, outfit-derived defence
and contact noise are integrated. Native v249 persistence retains these
weapon fields, firearm ammunition/chamber/jam state, original item IDs,
hand references and opaque worn records.

Validation: the final test-profile build passed 245 engine and 51 client
ordinary tests, plus both live pistol map tests and the live clothed zombie
hammer/stomp regression. The pistol fixture loaded three rounds through
the original action graph, fired them and dry-fired without creating or
consuming nonexistent ammunition. A direct shot hit the original body
collider (part 2), health 1.815 -> 0.593, and the actor continued ticking
without a suspended reaction. Hammer/stomp passed after correcting the
OnBreak admission check (1.1451983 -> 1.0823634 for the stomp). Earlier
selected installed-asset tests passed the three armed floor clips,
handgun firing/reloading, individual magazine load/unload contacts, ammo
conservation and ragdoll geometry. The original Java CombatWearFixtureProbe
produced byte-identical admitted item frames; the separate Rust player
record test and independent original Java reopen accepted the changed
inventory, hand references and wear. No new full combat RNG or tick parity
oracle is claimed.

Remaining limitations: other firearm types, attachments, spread,
penetration, object impacts, full Bullet/ragdoll simulation and camera
target adjustment, actual square lighting, FMOD audio, firearm condition
loss on use, complete clothing damage and blood visuals, actual OnBreak
replacement hooks, full melee weapon families and specialized grapples,
jaw stab and related combat/AI states. A declared OnBreak hook no longer
rejects ordinary wear; an actual unsupported break transition is still
rejected. Same-level conservative LOS is not a complete projectile/world
collision port. No new global percentage or complete-combat claim.

### Native detachable semiautomatic firearm families (2026-12-03)

The attachment-free detachable-magazine slice now admits the following
installed stock script families, with validated cross-script ammunition,
magazine GunType, capacity, chamber and automatic-feed facts:

| Weapon | Magazine | Loose round | Capacity | Animation family |
| --- | --- | --- | ---: | --- |
| Base.Pistol | Base.9mmClip | Base.Bullets9mm | 15 | handgun |
| Base.Pistol2 | Base.45Clip | Base.Bullets45 | 7 | handgun |
| Base.Pistol3 | Base.44Clip | Base.Bullets44 | 8 | handgun |
| Base.AssaultRifle2 | Base.M14Clip | Base.308Bullets | 20 | firearm / Single / boltaction |
| Base.JS14_Rifle | Base.JS14_Clip | Base.556Bullets | 20 | firearm / Single / boltaction |
| Base.TrapperCarbine | Base.45Clip | Base.Bullets45 | 7 | firearm / Single / boltaction |

Original animation contacts govern reload, rack, single shot and dry fire.
Long guns require the actual both-hand equipment graph. The desktop
chooses the appropriate root-inventory magazine and loose round, with
first-in-list tie selection as in ItemContainer.getBestOf. Effective range
includes the original Aiming perk range modifier; actual animated weapon
muzzles and body colliders remain the basis of direct hits. Trait IDs for
AllThumbs, ShortSighted and EagleEyed now use the original resource names.

The original CombatManager condition-loss gate and non-maintenance
damageCheck roll are connected to processed firearm hits. An actual
condition-zero stock firearm remains in inventory and its hand references
clear after the attack. Ordinary dry-click animations do not emit the
AttackCollisionCheck event; a direct miss without processed contact does
not request condition loss. Actual world-object hit wear remains dependent
on world-impact support. The original scripts contain no OnBreak hook
for these six guns; the separate melee decomposition hooks remain unported.

Native v249 save admission validates supported magazine counts and
serializes the original Single fire-mode bit for the long guns, rejecting
unadmitted mutable weapon/attachment fields and malformed admitted frames.
The installed original Java SemiautoFrameFixtureProbe generates fresh and
reopened frames for all six guns and five magazines. The Rust differential
matches all 22 frames byte for byte, retaining original IDs, clip,
chamber, jam, count and condition. The installed native player inventory
test also passes.

The admitted firing path still uses one direct body-collider target at
the same resident level with clear LOS/open doors. AssaultRifle2 and
JS14_Rifle have original PiercingBullets flags, but multi-target
penetration is NOT implemented. Automatic/select-fire AssaultRifle,
revolvers, internal magazines, manual cycling, dispersion, world impacts,
complete ranged RNG, attachments, ragdoll physics, audio, arbitrary nested
inventory actions and the remaining special melee/player/zombie states
are not complete. No new global percentage of original parity is claimed.

Final test-profile validation: 245 engine and 51 client ordinary tests
passed; the installed animation/family tests, six-family roundtrip and
condition-roll test, Java frame differential and native player inventory
test passed. Four desktop integration tests exercise all six families
against installed map assets: reload/rack/three shots/dry fire, actual
body-collider hits and subsequent actor ticks. The condition-zero attack
exit fixture verifies clearing both hand references while retaining the
original broken item ID and inventory container. The clothed native
zombie hammer/stomp regression also passed. The condition-roll and
attack-exit checks are separate fixtures, not a full Java combat RNG
or end-to-end stochastic break differential.

The optimized release build succeeded. Its installed-map melee trace
passed standing hammer/crowbar strikes, repeated knockdown/death,
hunting knife/meat cleaver/machete strikes, native clothed zombie
and floor stomp. This is an executable headless regression, not a
manual graphical playtest.
