# Local single-player character coverage (2026-11-29)

Reference: pinned Project Zomboid Build 42.21.0, the original `IsoPlayer.initializeStates`, `IsoPlayer`, `IsoLivingCharacter`, `IsoGameCharacter`, their direct functional dependencies, and the implemented Rust controller/client and recorded tests. This snapshot accompanies the inventory, awake-needs, food, water, sneak, mouse aim, low-fence and bounded window, lock, glass, curtain, wooden barricade and ordinary collision milestones.

## How to interpret the estimate

The functional coverage index is **46 / 104 = 44.2% (approximately 44%)**. It is an engineering estimate, not a measured percentage of original methods, lines, time remaining, or full behavior parity. The denominator is 26 equally weighted functional areas of an ordinary local single-player human, including the player-side state/actions for specialized activities. It excludes complete multiplayer, vehicle simulation, animal simulation and every unrelated item or world subsystem. The groups deliberately have equal weight for repeatability, not equal implementation cost. Future audits should retain these groups or explicitly explain a changed denominator.

Each area is assigned one score on the following conservative scale:

- 0: no live player implementation or relevant player-side stage.
- 1: partial data, algorithms, or reusable primitives, without the main live feature.
- 2: bounded live implementation, important features still missing.
- 3: principal controlled slice running and verified, remaining branches/integration incomplete.
- 4: ordinary single-player scope complete and validated against the original, with no material known gaps.

The window-action, lock and window-work milestones extend the existing 2/4 traversal area without raising it to 3/4; important traversal branches remain missing. The initial glass, tree and stumble wounds do not yet complete the main live health lifecycle, so health remains 1/4. Ordinary player collision reactions extend locomotion without completing its remaining branches, so locomotion stays 3/4. No area is scored 4 yet. The earlier dependency matrix in PLAYER_ROADMAP.md records its historical baseline; this table is the current coverage snapshot.

| Functional area | Score | Current evidence | Main gaps |
|---|---:|---|---|
| Character creation and identity | 2/4 | Controlled male constructor, descriptor and bare hands; playerinit. | Character creation, professions/traits, full local registration, female descriptor and saved identity. |
| Player lifecycle and components | 2/4 | Live pre/update/post controller and resolved position. | Complete IsoPlayer/IsoLivingCharacter/IsoGameCharacter update order, ECS component callbacks, lifecycle Lua events, state ownership. |
| Input and controls | 3/4 | Keyboard locomotion, C edge, run/sprint, mouse aim, E context timing and GameTime integration. | Remapping, muted input, gamepad, complete interaction input and blocking rules. |
| Locomotion and collision | 3/4 | Idle/walk/run/sprint, turning, root motion, resident square, doors/walls, stairs, source-derived vegetation movement and sprint trips, ordinary player/harness-zombie reciprocal separation, bump/stumble, sprint wall impact and recovery. | Full dynamic character scheduling/target-side reactions, equipment effects, advanced obstacle responses and full collision parity. |
| Sneak locomotion | 3/4 | C toggle, near-wall queries, six original animation variants, sneak footstep event parameters; playersneak. | Zombie detection, Sneak/Lightfoot XP, nearby vehicle branch, complete armed aiming and combat while sneaking. |
| Aim and strafing | 3/4 | Live unarmed mouse aiming, original aim/strafe callbacks and animation layers, playeraim oracle and asset trace. | Armed aiming, target selection, ballistic aiming, gamepad and complete camera options. |
| Traversal and world interactions | 2/4 | E context ordering and timing, verified resident-map low-fence traversal; bounded window open/close/climb controller verified with original assets and resident-map client trace, directional door selection, source-derived locked-window struggle/exertion/permanent jam and verified interior/exterior unlock, synthetic scene/stream tests; source-derived smash, frame-glass removal, floor-glass pickup, curtain and wooden barricade actions. | Broader real-map window admission, armed smash, metal barricades, full contextual dispatch, tall fence/wall/rope, running vault, other falls and knockdowns beyond collision recovery; reach and interaction gating. |
| Skeletal animation | 3/4 | Actual Human clips, pose blending, masks, root motion, twist/reparent, original collision and tree animation tracks; bounded asset and differential tests. | Remaining action graphs, armed aiming pose, full action callbacks, animation/Java end-to-end parity. |
| Rendering, camera and visibility | 2/4 | Live textured male body, shared world/model depth and follow camera. | Female mesh, original light/shadow, cutaway, FBO lifecycle, LOS/visibility and pixel parity. |
| Appearance and clothing visuals | 1/4 | Visual/save data, clothing definitions, original skin and model asset primitives. | Live HumanVisual/ItemVisual, worn/attached rendering, hair/beard, masks and texture composition. |
| Endurance and carrying | 3/4 | Original endurance, recovery, HeavyLoad, carry strength and gait gates. | Full equipment, temperature, fatigue, fitness and injury coupling. |
| Awake needs and moodles | 3/4 | Live hunger/thirst/fatigue, needs thresholds, satiation and loaded tuning. | Remaining moodles, stress/panic/boredom and full stats/Lua ordering; original HUD. |
| Food consumption | 2/4 | Bounded shelf-stable food, portions, original Eat menu, timers and cancellation; playerconsumption. | Perishable foods, cooking, spoilage, utensils, replacements, medical/custom callbacks, animation/audio. |
| Water and fluid consumption | 2/4 | Clean Water/CarbonatedWater, actual containers, manual incremental drinking and autoDrink; playerdrink. | Refill from world, pour/transfer/empty, supported save/load, dirty/boiled water, other liquids, mixtures and full actions. |
| Health, injuries and disease | 1/4 | BodyDamage/BodyPart data, isolated body update helpers, initial live window, floor-glass, tree and stumble wounds and injury moodles. | Complete ongoing wound/bleeding/infection/pain/sickness/healing/death, medical interactions and original health UI. |
| Nutrition, temperature and wetness | 1/4 | Nutrition values, thermal/body helpers and consumption deltas. | Live metabolism, weight change, caloric expenditure, climate and worn-clothing wetness; resolve existing body discrepancy. |
| Sleep and rest | 1/4 | Isolated body/sleep math; live fatigue. | Sit/lie/rest/sleep states, bed/furniture, fatigue/endurance recovery, wake conditions and time acceleration. |
| Inventory and world containers | 2/4 | Live handles, ownership/weights, ordinary supported items, same-square loot, scoped transfers, narrow window-tool and floor-glass item factory. | Authentic loot, adjacent reach, floor/drop, nested bags, item classes and full transfer/save lifecycle. |
| Equipment and hands | 1/4 | BareHands, worn/attached locations and data models. | Equip/unequip, hand ownership, clothing/bags/weapon modifiers, held models and attachment lifecycle. |
| Traits, skills, XP and progression | 1/4 | Trait/perk/XP data and read-side modifiers. | Character build, XP awards, leveling, fitness/exercise, books, trait effects and unlocks. |
| Lua, UI and timed actions | 2/4 | Original inventory panes/menu, limited timed transfer/eat/drink driver and scoped window-work actions with original context menu widgets. | Player lifecycle events, general action queue/animation, moodle/health/skills HUD, crafting and full Lua API. |
| Combat and hit/death states | 0/4 | No live player combat; existing zombie combat code is not credited. | Unarmed attacks, targeting, shove/stomp, melee/ranged, weapon/ammo, hit reactions, grappling, knockdown/get-up and death. |
| Audio, noise and zombie perception | 1/4 | Original footstep event and RNG/radius computation; no actual gameplay sound dispatch. | WorldSoundManager/emitter integration, zombie hearing/visibility and player stealth consequences. |
| Save and restore | 1/4 | Read-side player coordinates, save models, limited inventory import. | Safe full player restoration and serialization, persistent ownership and stats, transactions and roundtrip tests. |
| Pathfinding and autonomous walking | 1/4 | Existing pathfinding primitives, not live player path following. | Walk-to, auto-walk, path cancellation, path/animation and reachability integration. |
| Specialized player actions | 0/4 | No live corresponding player states credited. | Emotes, fitness state, fishing, animal actions, corpse dragging and remaining player state callbacks; defer underlying activity systems as needed. |

## Separate state-machine coverage metric

The on-foot branch of the original `IsoPlayer.initializeStates()` registers 81 named state mappings (34 unique AI-state classes). The current live Rust `AiState` mapping accepts seventeen names, `idle`, `movement`, `run`, `sprint`, `aim`, `aim-sneak`, `strafe`, `aim-strafe`, `climbfence`, `openwindow`, `closewindow`, `climbwindow`, `smashwindow`, `bumped`, `bumped-bump`, `collide`, `getup`, corresponding to twelve original classes: IdleState, PlayerMovementState, PlayerAimState, PlayerStrafeState, ClimbOverFenceState, OpenWindowState, CloseWindowState, ClimbThroughWindowState, SmashWindowState, BumpedState, CollideWithWallState and PlayerGetUpState. Aim-strafe is used as a child; the aim-sneak alias is not reached by the controlled original graph.

- Registered-name coverage: 17/81 (~21.0%).
- Unique AI-state class coverage: 12/34 (~35.3%).

These counts indicate the breadth of the implemented root-state dispatcher, not percentage of the player's behavior. Sneaking and turning already use the original animation variables and graphs without introducing extra AI-state classes; 26 original names map to PlayerDraggingCorpse alone. Even the twelve represented classes are scoped, not exhaustive. The original count includes specialized and PVP-only branches; it is deliberately reported separately from the single-player functional index.

## Development priorities

1. **Player control and ordinary interaction:** extend the implemented unarmed aim/strafe and ordinary low-fence slices; complete context object selection and remaining window variants, tall fences/walls/ropes, running vault, general falls/knockdowns and remaining collision branches. Ordinary collision-induced bump and get-up are already supported.
2. **Survival loop in parallel:** live health, nutrition/metabolism, thermal/wetness, moodles and sleep/rest; continue food and water improvements, prioritizing perishable food, actual world water refilling, dirty water and supported consumption/transfer semantics. Expand only the item behavior needed for functional player survival, not every item in the game.
3. **Equipment and character representation:** equip/unequip, hands, nested carried containers, worn clothing, attachments, male/female visuals, clothing effects and HUD.
4. **Combat and perception:** unarmed attacks/shove/stomp, melee/ranged, hit reactions and injuries, noise/detection, XP; actual zombies and the corresponding player-side states.
5. **Lifecycle, persistence and broader actions:** full player creation, original Lua events and generic timed actions, path following, save/load roundtrips and remaining specialized state integration. Persistence and lifecycle foundations should be developed alongside earlier steps where required, not deferred until all gameplay is done.

These are priorities, not a rule that blocks parallel work on food, water or other player dependencies. For each milestone, use original Java/Lua as the behavioral reference, state the admitted scope, run an appropriate differential oracle and exercise the real client integration where feasible. Keep known pre-existing body and Lua startup mismatches visible; do not overwrite goldens to conceal them. No full tick, graphical or complete save parity is implied by the current scores.
