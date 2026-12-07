import zombie.characters.IsoPlayer;
import zombie.characters.IsoZombie;
import zombie.iso.IsoCell;
import zombie.iso.IsoGridSquare;
import zombie.iso.IsoWorld;

/** Call the actual ordinary-character separation passes, not a duplicate
 * numerical implementation. The Rust scene tests use the same cases.
 * ServerHarness supplies the initialized original ECS and Lua runtime.
 * No AI update, bump (runningTime=0), or static postupdate is involved. */
public final class PlayerSeparationProbe {
    private static String f(float value) {
        return String.format("%08x", Float.floatToIntBits(value));
    }

    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell = IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            IsoPlayer player = new PlayerWindowProbe.Player(cell);
            IsoZombie zombie = new IsoZombie(cell);
            IsoPlayer.setInstance(player);
            // A synthetic resident square is sufficient for same-square
            // separate(): it uses the moving object list and current square.
            IsoGridSquare square = IsoGridSquare.getNew(cell, null, 1, 1, 0);
            player.setCurrent(square);
            zombie.setCurrent(square);
            player.setSolid(true);
            zombie.setSolid(true);
            player.setZ(0);
            zombie.setZ(0);
            square.getMovingObjects().clear();
            square.getMovingObjects().add(player);
            square.getMovingObjects().add(zombie);
            if (Float.floatToIntBits(player.getWidth()) != Float.floatToIntBits(.24f)
                    || Float.floatToIntBits(zombie.getWidth()) != Float.floatToIntBits(.3f))
                throw new AssertionError("unexpected original character widths");
            if (!player.isSolidForSeparate() || !zombie.isSolidForSeparate()
                    || !player.isPushableForSeparate() || !zombie.isPushableForSeparate())
                throw new AssertionError("fixture is not an ordinary standing pair");
            float[][] cases = {
                {1.25f,1.5f,1.75f,1.5f,.1f,0,0,0},
                {1.25f,1.5f,1.25f,1.5f,0,0,0,0},
                {1.1f,1.1f,1.8f,1.8f,0,0,0,0},
                {1.25f,1.25f,1.5f,1.5f,.02f,.03f,-.02f,0},
            };
            for (int i=0;i<cases.length;i++) {
                float[] c=cases[i];
                player.setX(c[0]); player.setY(c[1]);
                zombie.setX(c[2]); zombie.setY(c[3]);
                player.setNextX(c[0]+c[4]); player.setNextY(c[1]+c[5]);
                zombie.setNextX(c[2]+c[6]); zombie.setNextY(c[3]+c[7]);
                player.separate();
                zombie.separate();
                out.println("SEPARATE "+i+" "+f(player.getNextX())+" "+f(player.getNextY())
                    +" "+f(zombie.getNextX())+" "+f(zombie.getNextY()));
            }
        });
    }
}
