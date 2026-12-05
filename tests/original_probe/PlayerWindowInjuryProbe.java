import zombie.SandboxOptions;
import zombie.characters.IsoPlayer;
import zombie.characters.BodyDamage.BodyDamage;
import zombie.characters.BodyDamage.BodyPart;
import zombie.core.random.Rand;
import zombie.iso.IsoCell;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;
import zombie.scripting.objects.CharacterTrait;

/** Fresh local-player window injuries through the original BodyDamage method.
 * The seeded RandStandard fixture is shared with PlayerDrinkProbe. */
public final class PlayerWindowInjuryProbe {
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell = IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            IsoPlayer player = new PlayerWindowProbe.Player(cell);
            GameServer.server = false;
            IsoPlayer.setInstance(player);
            BodyDamage body = player.getBodyDamage();
            int n = 0;
            for (int severity = 1; severity <= 3; severity++) {
                SandboxOptions.instance.injurySeverity.setValue(severity);
                for (int trait = 0; trait < 3; trait++) {
                    player.getCharacterTraits().set(CharacterTrait.FAST_HEALER, trait == 1);
                    player.getCharacterTraits().set(CharacterTrait.SLOW_HEALER, trait == 2);
                    for (int i = 0; i < 64; i++) {
                        long seed = i * 2654435761L;
                        for (BodyPart part : body.getBodyParts()) part.RestoreToFullHealth();
                        PlayerDrinkProbe.seed(seed);
                        BodyPart part = body.setScratchedWindow();
                        if (part == null) throw new AssertionError("no local injury");
                        int count = 0;
                        for (BodyPart p : body.getBodyParts()) if (p.getHealth() < 100f) count++;
                        int draws = PlayerDrinkProbe.draws();
                        int next = Rand.Next(1000000);
                        float following = Rand.Next(0f, 1f);
                        out.println("INJURY " + n++ + " " + severity + " " + trait + " " + seed +
                            " " + part.getIndex() + " " + count +
                            " " + BodyProbe.f(part.getHealth()) +
                            " " + PlayerDrinkProbe.b(part.scratched()) +
                            " " + PlayerDrinkProbe.b(part.isDeepWounded()) +
                            " " + PlayerDrinkProbe.b(part.haveGlass()) +
                            " " + PlayerDrinkProbe.b(part.bleeding()) +
                            " " + PlayerDrinkProbe.b(part.bandaged()) +
                            " " + PlayerDrinkProbe.b(part.stitched()) +
                            " " + PlayerDrinkProbe.b(part.IsInfected()) +
                            " " + BodyProbe.f(part.getScratchTime()) +
                            " " + BodyProbe.f(part.getDeepWoundTime()) +
                            " " + BodyProbe.f(part.getBleedingTime()) +
                            " " + BodyProbe.f(part.getPain()) +
                            " " + draws + " " + next + " " + BodyProbe.f(following));
                    }
                }
            }
        });
    }
}
