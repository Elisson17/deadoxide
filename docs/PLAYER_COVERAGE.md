# Local single-player character coverage (2026-11-29)

Reference: pinned Project Zomboid Build 42.21.0, the original `IsoPlayer.initializeStates`, `IsoPlayer`, `IsoLivingCharacter`, `IsoGameCharacter`, their direct functional dependencies, and the implemented Rust controller/client and recorded tests. This snapshot accompanies the inventory, awake-needs, food, water, sneak, mouse aim, low-fence and bounded window, lock, glass, curtain, wooden barricade ordinary collision, height-fall and bounded tall-wall, running-vault and sheet-rope milestones, plus bounded hand and eyewear equipment and standing unarmed shove foundations.

## How to interpret the estimate

The functional coverage index is **48 / 104 = 46.2% (approximately 46%)**. It is an engineering estimate, not a measured percentage of original methods, lines, time remaining, or full behavior parity. The denominator is 26 equally weighted functional areas of an ordinary local single-player human, including the player-side state/actions for specialized activities. It excludes complete multiplayer, vehicle simulation, animal simulation and every unrelated item or world subsystem. The groups deliberately have equal weight for repeatability, not equal implementation cost. Future audits should retain these groups or explicitly explain a changed denominator.

Each area is assigned one score on the following conservative scale:

- 0: no live player implementation or relevant player-side stage.
- 1: partial data, algorithms, or reusable primitives, without the main live feature.
- 2: bounded live implementation, important features still missing.
- 3: principal controlled slice running and verified, remaining branches/integration incomplete.
- 4: ordinary single-player scope complete and validated against the original, with no material known gaps.

The window-action, lock, window-work and bounded climbing milestones extend the existing 2/4 traversal area without raising it to 3/4; important traversal branches remain missing. The initial glass, tree and stumble wounds do not yet complete the main live health lifecycle, so health remains 1/4. Ordinary player collision reactions extend locomotion without completing its remaining branches, so locomotion stays 3/4. No area is scored 4 yet. The earlier dependency matrix in PLAYER_ROADMAP.md records its historical baseline; this table is the current coverage snapshot.

| Functional area | Score | Current evidence | Main gaps |
|---|---:|---|---|
| Character creation and identity | 2/4 | Controlled male constructor, descriptor and bare hands; playerinit. | Character creation, professions/traits, full local registration, female descriptor and saved identity. |
| Player lifecycle and components | 2/4 | Live pre/update/post controller and resolved position. | Complete IsoPlayer/IsoLivingCharacter/IsoGameCharacter update order, ECS component callbacks, lifecycle Lua events, state ownership. |
| Input and controls | 3/4 | Keyboard locomotion, C edge, run/sprint, mouse aim, E context timing and GameTime integration. | Remapping, muted input, gamepad, complete interaction input and blocking rules. |
| Locomotion and collision | 3/4 | Idle/walk/run/sprint, turning, root motion, resident square, doors/walls, stairs, source-derived vegetation movement and sprint trips, ordinary player/harness-zombie reciprocal separation, bump/stumble, sprint wall impact and recovery, resident-floor gravity and height-fall landing, ordinary running/sprint vault and recovery. | Full dynamic character scheduling/target-side reactions, equipment effects, advanced obstacle responses and full collision parity. |
| Sneak locomotion | 3/4 | C toggle, near-wall queries, six original animation variants, sneak footstep event parameters; playersneak. | Zombie detection, Sneak/Lightfoot XP, nearby vehicle branch, complete armed aiming and combat while sneaking. |
| Aim and strafing | 3/4 | Live unarmed mouse aiming, original aim/strafe callbacks and animation layers, playeraim oracle and asset trace. | Armed aiming, target selection, ballistic aiming, gamepad and complete camera options. |
| Traversal and world interactions | 2/4 | E context ordering and timing, verified resident-map low-fence traversal; bounded window open/close/climb controller verified with original assets and resident-map client trace, directional door selection, source-derived locked-window struggle/exertion/permanent jam and verified interior/exterior unlock, synthetic scene/stream tests; source-derived smash, frame-glass removal, floor-glass pickup, curtain and wooden barricade actions; source-derived tall-wall success/struggle/failure, running/sprint vault, sheet-rope ascent/descent through ordinary fence/open window, exact live track skeleton flip, playerclimb oracle and bounded geometry/asset tests. | Complete special door/lock/vehicle and broader real-map window admission, armed smash, metal barricades, full contextual dispatch, rope creation/removal and live rope-map validation, unsupported top exits and vault branches, special falls/knockdowns, reach and interaction gating. |
| Skeletal animation | 3/4 | Actual Human clips, pose blending, masks, root motion, twist/reparent, original collision and tree animation tracks; bounded asset and differential tests. | Remaining action graphs, armed aiming pose, full action callbacks, animation/Java end-to-end parity. |
| Rendering, camera and visibility | 2/4 | Live textured male body, shared world/model depth and follow camera. | Female mesh, original light/shadow, cutaway, FBO lifecycle, LOS/visibility and pixel parity. |
| Appearance and clothing visuals | 1/4 | Visual/save data, original skin, model/attachment loading and bounded clean eyewear ItemVisual; held-model and maskless accessory GPU path. | Live general HumanVisual/ItemVisual lifecycle, complete garment compositing, hair/beard, masks, smart textures, rendered parity. |
| Endurance and carrying | 3/4 | Original endurance, recovery, HeavyLoad, carry strength and gait gates. | Full equipment, temperature, fatigue, fitness and injury coupling. |
| Awake needs and moodles | 3/4 | Live hunger/thirst/fatigue, needs thresholds, satiation and loaded tuning. | Remaining moodles, stress/panic/boredom and full stats/Lua ordering; original HUD. |
| Food consumption | 2/4 | Bounded shelf-stable food, portions, original Eat menu, timers and cancellation; playerconsumption. | Perishable foods, cooking, spoilage, utensils, replacements, medical/custom callbacks, animation/audio. |
| Water and fluid consumption | 2/4 | Clean Water/CarbonatedWater, actual containers, manual incremental drinking and autoDrink; playerdrink. | Refill from world, pour/transfer/empty, supported save/load, dirty/boiled water, other liquids, mixtures and full actions. |
| Health, injuries and disease | 1/4 | BodyDamage/BodyPart data, isolated body update helpers, initial live window, floor-glass, tree and stumble wounds, landing injury rolls, fractures and bounded fall death, and injury moodles. | Complete ongoing wound/bleeding/infection/pain/sickness/healing/death, medical interactions and original health UI. |
| Nutrition, temperature and wetness | 1/4 | Nutrition values, thermal/body helpers and consumption deltas. | Live metabolism, weight change, caloric expenditure, climate and worn-clothing wetness; resolve existing body discrepancy. |
| Sleep and rest | 1/4 | Isolated body/sleep math; live fatigue. | Sit/lie/rest/sleep states, bed/furniture, fatigue/endurance recovery, wake conditions and time acceleration. |
| Inventory and world containers | 2/4 | Live handles, ownership/weights, ordinary supported items, same-square loot, scoped transfers, narrow window-tool and floor-glass item factory, native keys/key rings and scoped nested ownership. | Authentic loot, adjacent reach, floor/drop, nested bags, item classes and full transfer/save lifecycle. |
| Equipment and hands | 2/4 | Stable primary/secondary/both-hand item handles, ordinary equip/unequip and wearable location rules, equipped weight, scoped original Lua actions, original weapon type and equipment movement facts; actual tool/eyewear assets. | General clothing and footwear factory, bags, hotbar/attachments, action model overrides, complete wear/condition/defense effects, save and combat. |
| Traits, skills, XP and progression | 1/4 | Trait/perk/XP data and read-side modifiers. | Character build, XP awards, leveling, fitness/exercise, books, trait effects and unlocks. |
| Lua, UI and timed actions | 2/4 | Original inventory panes/menu, limited timed transfer/eat/drink driver and scoped window-work actions with original context menu widgets. | Player lifecycle events, general action queue/animation, moodle/health/skills HUD, crafting and full Lua API. |
| Combat and hit/death states | 1/4 | Live stationary, non-aiming empty-hand shove using original graph/clip/contact and delay events, original BareHands script and measured force/critical primitives; bounded center-only marker target selection and ordinary noncritical chase pause. | Real animated zombie hit/knockdown recovery, aimed/moving shove, stomp, weapons, full CombatManager ordering and effects, player hit reactions, grappling and combat death. |
| Audio, noise and zombie perception | 1/4 | Original footstep event and RNG/radius computation; no actual gameplay sound dispatch. | WorldSoundManager/emitter integration, zombie hearing/visibility and player stealth consequences. |
| Save and restore | 1/4 | Read-side player coordinates, save models, limited inventory import, transactional native key/ring restore path, building key metadata and isolated native grouped-door roundtrips. | Safe full player restoration and serialization, persistent ownership and stats, transactions and roundtrip tests. |
| Pathfinding and autonomous walking | 1/4 | Existing pathfinding primitives, not live player path following. | Walk-to, auto-walk, path cancellation, path/animation and reachability integration. |
| Specialized player actions | 0/4 | No live corresponding player states credited. | Emotes, fitness state, fishing, animal actions, corpse dragging and remaining player state callbacks; defer underlying activity systems as needed. |

## Separate state-machine coverage metric

The on-foot branch of the original `IsoPlayer.initializeStates()` registers 81 named state mappings (34 unique AI-state classes). The current live Rust `AiState` mapping accepts twenty-four names, `idle`, `movement`, `run`, `sprint`, `aim`, `aim-sneak`, `strafe`, `aim-strafe`, `climbfence`, `climbwall`, `climbrope`, `climbdownrope`, `openwindow`, `closewindow`, `climbwindow`, `smashwindow`, `shove`, `bumped`, `bumped-bump`, `collide`, `getup`, `falling`, `knockeddown`, `onground`, corresponding to nineteen original classes: IdleState, PlayerMovementState, PlayerAimState, PlayerStrafeState, ClimbOverFenceState, ClimbOverWallState, ClimbSheetRopeState, ClimbDownSheetRopeState, OpenWindowState, CloseWindowState, ClimbThroughWindowState, SmashWindowState, SwipeStatePlayer, BumpedState, CollideWithWallState, PlayerGetUpState, PlayerFallingState, PlayerKnockedDown and PlayerOnGroundState. Aim-strafe is used as a child; the aim-sneak alias is not reached by the controlled original graph.

- Registered-name coverage: 24/81 (~29.6%).
- Unique AI-state class coverage: 19/34 (~55.9%).

These counts indicate the breadth of the implemented root-state dispatcher, not percentage of the player's behavior. Sneaking and turning already use the original animation variables and graphs without introducing extra AI-state classes; 26 original names map to PlayerDraggingCorpse alone. Even the nineteen represented classes are scoped, not exhaustive. The original count includes specialized and PVP-only branches; it is deliberately reported separately from the single-player functional index.

## Development priorities

1. **Player control and ordinary interaction:** extend the implemented unarmed aim/strafe and ordinary low-fence slices; complete context object selection and remaining window variants, broader wall/rope/vault branches, special falls/knockdowns and remaining collision branches. Ordinary collision-induced bump, height-fall landing and get-up are already supported.
2. **Survival loop in parallel:** live health, nutrition/metabolism, thermal/wetness, moodles and sleep/rest; continue food and water improvements, prioritizing perishable food, actual world water refilling, dirty water and supported consumption/transfer semantics. Expand only the item behavior needed for functional player survival, not every item in the game.
3. **Equipment and character representation:** extend the bounded live equipment slice to general clothing, nested carried containers, attachments, male/female visuals, clothing effects and HUD.
4. **Combat and perception:** unarmed attacks/shove/stomp, melee/ranged, hit reactions and injuries, noise/detection, XP; actual zombies and the corresponding player-side states.
5. **Lifecycle, persistence and broader actions:** full player creation, original Lua events and generic timed actions, path following, save/load roundtrips and remaining specialized state integration. Persistence and lifecycle foundations should be developed alongside earlier steps where required, not deferred until all gameplay is done.

These are priorities, not a rule that blocks parallel work on food, water or other player dependencies. For each milestone, use original Java/Lua as the behavioral reference, state the admitted scope, run an appropriate differential oracle and exercise the real client integration where feasible. Keep known pre-existing body and Lua startup mismatches visible; do not overwrite goldens to conceal them. No full tick, graphical or complete save parity is implied by the current scores.


### Interaction consolidation scope

Complete resident double-door/garage groups, native constructed-door fields/collision, saved building and recursive key identity, and validated counter-window geometry extend the existing interaction/inventory slices. The isolated native group roundtrip and installed-map scene regressions pass, as does the original-asset counter animation test. This historical consolidation preceded the new independent headless Java fixture and native overlay milestone below; general save restoration and complete world writing remain incomplete. The engineering index remains 48/104 (46.2%); these bounded improvements do not justify claiming an additional completed category.


### Saved interaction persistence milestone (2026-11-30)

The actual original player-record fixture is now available in local scratch storage, with an isolated localPlayers SQL envelope and a byte-exact original normalized six-item inventory section. Native v249 export of supported player inventory sections and dirty world chunks is connected to the client, including the authoritative async worker. A real authored door survives export after parking and native reload. Saved building keys, native barricades, partial double doors/garages, static saved-vehicle obstruction and keyed constructed-storage admission extend the existing areas. See COMPATIBILITY.md for the measured differential results and restrictions. This is not a full save: unsupported subclasses remain opaque or rejected, general equipment/body/lifecycle restoration and the full player BLOB/DB transaction remain unported. No new full-score area is credited. The engineering index stays 48/104 (46.2%); no new combat milestone.

### Native snapshot and lock milestone (2026-11-30)

The previous standalone player inventory/chunk overlay now has an opt-in isolated transactional snapshot path for admitted native v249 player records and world mutations. Coordinates, Stats, supported item identities/ownership and original positional equipment references are rewritten with strict admission, while opaque bytes are preserved. Actual original Java accepts the changed mixed player record and the Rust restart regression checks the parked door, inventory nesting, stats and failure handling. Keyed constructed-storage padlock install/remove is connected to the local contextual action path with staged inventory/RNG and stale-target rejection. Combination lock mutation primitives and native reload tests are implemented; code-entry dialog and distant walk-to are not. Full body, general live equipment, unsupported inventory classes, complete world lifecycle, vehicle physics and fresh-world key generation remain outstanding. No additional full-score area is credited: 48/104 (46.2%) remains a conservative engineering index, not a percentage of complete game parity.

### Live hand and combination-dialog milestone (2026-11-30)

Admitted ordinary live hand items are restored from both original saved index pairs and can be equipped/cleared in the native player snapshot, with independent original Java acceptance of both changed records. Unadmitted or inconsistent slots are protected; opaque worn entries remain preserved, not restored live. The adjacent combination lock now uses installed ISDigitalCode via a scoped numeric-field adapter and the actual staged timed lock action/worker path, including movement, invalid code and stale-target rejection. Metal sheet construction/removal has a source-backed bounded scene primitive and native roundtrip differential, but no complete desktop/async welding action or bars. These extend partial categories without completing another entire category. Engineering index remains 48/104, not a percentage of complete-game parity.

### Native clean eyewear and sheet-metal actions (2026-11-30)

The live native player codec now restores admitted BlowTorch hand references and clean static base:eyes eyewear, including safe replacement and native index rewriting; opaque worn records retain protection. The bounded original-menu welding action consumes actual items/fuel, uses the original animation, rejects interrupted/stale actions, and confirms the authoritative worker snapshot before allowing another interaction. The installed-map test passes installation, parked chunk export, native restart, synchronous removal, returned material and a second restart. Original Java consumes the rewritten player BLOB in full. Unknown clothing/weapon/container classes, bars, automatic contextual approach/equip, broader doors, XP/construction metadata and complete body/world lifecycle remain unported. Engineering index remains 48/104, not a percentage of complete-game parity.

### Native metal bars, two accessory slots and construction progression (2026-11-30)

Stock Base.MetalBar native HandWeapon persistence (noncombat subset) and adjacent-window metal-bar installation/removal now run through the original menu widget and staged worker/native save path. Clean nose and eye accessories coexist and retain native IDs; nested keyring ownership is preserved. Six unboosted welding XP, threshold crossing and book expiry, shared timed-action modifiers and the existing v249 map_zone construction flag are implemented for the admitted metal action. The original Java fixture accepts both player records with no unread bytes; the full zone file equals its original one-byte differential. The exact fourth bar is re-equipped through expanded original Lua inventory grouping. Automatic context approach/equip, full modern build-entity flow, arbitrary weapon/clothing state, door welding, complete timing/XP/body/audio and general zone/world lifecycle remain incomplete. Engineering index remains 48/104, not a percentage of complete-game parity.

### Contextual native door metal work (2026-11-30)

Admitted ordinary and constructed doors share the native sheet/bar action with windows. The desktop can select a resident door, find a bounded collision-checked walking route, equip the exact supported root items through original Lua timed actions, close an open door, weld/remove and commit after revalidation and worker acknowledgement. Original Java accepts both changed player and chunk records after the integrated parked-save/two-restart trace; existing nested key and nose/eye identity, welding XP and construction metadata remain intact. This is local same-level pathfinding, not general original navigation; arbitrary nested material transfer, unsupported item classes, modern build-entity lifecycle, broader door/lock/vehicle actions and whole-world acceptance remain partial. Engineering index stays 48/104, not a complete-game percentage.

Final release validation: 327 ordinary tests, 27 selected asset/native fixture tests, 22 unchanged oracle goldens and 14 release traces passed. The actual release-generated installed/removed player records and native chunks were independently loaded by original Java with zero remaining bytes; both exported construction-zone files match the original control in full. Existing double/garage and lock regression coverage passed; generic distant lock/toggle and new door-padlock actions are not implemented in this increment.

### Contextual door/lock actions and native nested metal materials (2026-12-01)

Resident distant ordinary door toggles and admitted storage lock selection now use exact targets, bounded collision-checked walking with real root motion, cancellation and arrival revalidation. Distant code dialogs open only on arrival; timed lock completion requires a one-shot ready token and reserved item identity. Incomplete or ambiguous double/garage groups reject without unlocking. The lower-level original partial-group helpers remain distinct. Base.Garbagebag and Base.Plasticbag support native nested ownership/IDs and original timed transfer before automatic metal equipment; the original direct preflight is preserved. The original two-level bag fixture covers actual door work, untouched material, fuel, XP, worn/keyring identity and two native restarts. Other bag classes, worn bag traversal, complete nested-window fixture, original navmesh, door padlock installation, full lock queue/FIFO result semantics, dynamic vehicles, fresh-world key RNG and full original interactive save acceptance are not established. These extend existing partial categories; engineering index stays **48/104**, not a percentage of game parity.

### Live zombie and outfit/floor-combat increment (2026-12-01)

See PLAYER_ROADMAP.md for the bounded live zombie integration and actual
clothing, floor-stomp, pursuit/wound, hearing and GPU render regressions.
The previous table predates these changes and is not a fresh coverage
audit. No full player/zombie parity or new numerical completion score is
claimed. Hair/beard rendering, general clothing defence, full population,
interior light, corpse and save lifecycles, crawler and other special AI
branches remain incomplete.

### Native pistol and weapon wear (2026-12-01)

The bounded original stock Pistol, magazine and loose ammunition are live
items with original animation-contact reload/rack/fire actions, direct
animated muzzle/body-collider hits on native resident zombies, same-level
clear-LOS admission, targeted non-ragdoll reactions and noise. Supported
armed prone attacks, melee condition/head wear, sharpness, combat XP and
outfit-derived defence extend the existing combat slice. Native item
frames and the rewritten player record pass original Java fixture/reopen
checks. See PLAYER_ROADMAP.md for controls, actual validation and admitted
scope. Other firearms, full projectile/world physics, firearm use wear,
actual break replacement hooks, general clothing damage, full melee
families and special combat states remain incomplete. The historical
48/104 engineering index is not a new coverage audit or a percentage of
complete game parity.

### Detachable semiautomatic firearms (2026-12-03)

The stock original handgun and Single long-gun families listed in
PLAYER_ROADMAP.md now share script-validated native ammunition, magazine,
chamber, condition, animation contacts, effective range and direct
same-level native actor targeting. The original Java v249 fixture and
Rust comparison match 22 fresh/reopened frames across six weapons and
five magazines. This is not full ranged combat: penetration/spread,
world impacts, attachments, automatic fire, integral magazines, manual
cycling, full audio/physics and exact RNG/order remain incomplete.
Melee replacement hooks, clothing damage, special player/zombie combat
states and lifecycle persistence remain open. No new engineering index
or full-game completion percentage is asserted.
