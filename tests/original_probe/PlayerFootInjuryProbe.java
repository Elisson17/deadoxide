import java.lang.reflect.Method;
import zombie.GameTime;
import zombie.SandboxOptions;
import zombie.characters.IsoPlayer;
import zombie.characters.BodyDamage.BodyPart;
import zombie.core.PerformanceSettings;
import zombie.core.random.Rand;
import zombie.inventory.InventoryItem;
import zombie.inventory.InventoryItemFactory;
import zombie.iso.IsoCell;
import zombie.iso.IsoGridSquare;
import zombie.iso.IsoObject;
import zombie.iso.IsoWorld;
import zombie.iso.objects.IsoBrokenGlass;
import zombie.iso.zones.Zone;
import zombie.network.GameServer;
import zombie.scripting.objects.CharacterTrait;
import zombie.scripting.objects.ItemBodyLocation;

/** Actual IsoPlayer.updateFootInjuries on fresh real square objects and
 * successive ticks. Floor/zone/shoes are original objects, not overridden predicates. */
public final class PlayerFootInjuryProbe {
    private static String part(BodyPart p) {
        return PlayerDrinkProbe.fields(p.getHealth(), p.getScratchTime(), p.getCutTime(),
            p.getDeepWoundTime(), p.getBleedingTime(), p.getPain()) +
            " " + PlayerDrinkProbe.b(p.scratched()) +
            " " + PlayerDrinkProbe.b(p.isCut()) +
            " " + PlayerDrinkProbe.b(p.isDeepWounded()) +
            " " + PlayerDrinkProbe.b(p.haveGlass()) +
            " " + PlayerDrinkProbe.b(p.bleeding()) +
            " " + PlayerDrinkProbe.b(p.IsInfected());
    }
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell = IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            IsoPlayer player = new PlayerWindowProbe.Player(cell);
            GameServer.server = false;
            IsoPlayer.setInstance(player);
            player.getWornItems().clear();
            InventoryItem shoes = InventoryItemFactory.CreateItem("Base.Shoes_Black");
            if (shoes == null) throw new AssertionError("missing original shoes");
            Method update = PlayerMoveProbe.method(IsoPlayer.class, "updateFootInjuries");
            GameTime.instance.setMultiplier(1f);
            GameTime.instance.fpsMultiplier = 2f;
            GameTime.instance.multiplierBias = 1f;
            GameTime.instance.perObjectMultiplier = 1f;
            PerformanceSettings.setLockFPS(30);
            if (GameTime.instance.getThirtyFPSMultiplier() != 1f)
                throw new AssertionError("unexpected thirty FPS multiplier");
            int n = 0;
            for (int mode = 0; mode < 10; mode++) {
                IsoGridSquare sq = IsoGridSquare.getNew(cell, null, 8280, 11670, 0);
                sq.getObjects().clear();
                sq.getSpecialObjects().clear();
                sq.setRoom(null);
                sq.zone = null;
                boolean glass = mode == 0 || mode == 1 || mode == 3 || mode == 4 || mode == 5;
                int modifier = mode >= 5 ? (mode == 7 ? 2 : 1) : 0;
                if (glass) {
                    IsoBrokenGlass debris = new IsoBrokenGlass(cell);
                    debris.setSquare(sq);
                    sq.getObjects().add(debris);
                    sq.getSpecialObjects().add(debris);
                }
                if (modifier != 0) {
                    String tile = modifier == 2 ? "blends_natural_01_0" : "floors_interior_tilesandwood_01_0";
                    IsoObject floor = new IsoObject(cell, sq, tile);
                    sq.getObjects().add(floor);
                    if (sq.getFloor() != floor || !tile.equals(floor.getSprite().getName()))
                        throw new AssertionError("fixture not original floor: " + tile);
                    if (modifier == 2) sq.zone = new Zone("forest", "Forest", 8280, 11670, 0, 1, 1);
                }
                player.setCurrent(sq);
                player.setX(8280.5f);
                player.setY(11670.5f);
                player.setZ(0f);
                player.getWornItems().clear();
                if (mode == 3 || mode == 4) {
                    shoes.setCondition(mode == 3 ? 5 : 0, false);
                    player.getWornItems().setItem(ItemBodyLocation.SHOES, shoes);
                }
                boolean walking = mode == 1 || mode == 6 || mode == 9;
                boolean running = mode == 5;
                boolean sprinting = mode == 7;
                BodyProbe.setTyped(player, "isWalking", walking ? "1" : "0");
                player.setRunning(running);
                player.setSprinting(sprinting);
                if (player.isRunning() != running || player.isSprinting() != sprinting)
                    throw new AssertionError("movement fixture rejected");
                for (int severity = 1; severity <= 3; severity++) {
                    SandboxOptions.instance.injurySeverity.setValue(severity);
                    for (int trait = 0; trait < 3; trait++) {
                        player.getCharacterTraits().set(CharacterTrait.FAST_HEALER, trait == 1);
                        player.getCharacterTraits().set(CharacterTrait.SLOW_HEALER, trait == 2);
                        for (long seed : new long[]{0,1,42,12345,2654435761L,987654321}) {
                            for (BodyPart p : player.getBodyDamage().getBodyParts()) p.RestoreToFullHealth();
                            BodyPart left = player.getBodyDamage().getBodyParts().get(15);
                            BodyPart right = player.getBodyDamage().getBodyParts().get(16);
                            if (mode == 6 || mode == 7) {
                                for (BodyPart p : new BodyPart[]{left,right}) {
                                    BodyProbe.setTyped(p,"scratched","1");
                                    p.setScratchTime(mode == 6 ? 25f : 35f);
                                }
                            }
                            float timer = mode >= 5 && mode <= 7 ? 8499f : mode == 8 ? .25f : 0f;
                            BodyProbe.set(player, IsoPlayer.class, "footInjuryTimer", timer);
                            PlayerDrinkProbe.seed(seed);
                            for (int step = 0; step < 5; step++) {
                                update.invoke(player);
                                int draws = PlayerDrinkProbe.draws();
                                out.println("FOOT " + n++ + " " + mode + " " + severity + " " + trait +
                                    " " + seed + " " + step + " " + BodyProbe.fv(player,"footInjuryTimer") +
                                    part(left) + part(right) + " " + draws + " " + Rand.Next(1000000));
                            }
                        }
                    }
                }
            }
        });
    }
}
