import java.lang.reflect.Field;
import java.util.Random;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.core.Color;
import zombie.core.random.RandAbstract;
import zombie.core.random.RandStandard;
import zombie.iso.IsoCell;
import zombie.iso.IsoWorld;

/** Constructor state of the original human player, with an explicit empty descriptor. */
public final class PlayerInitProbe {
    static void seed(long seed) throws Exception {
        Field r = RandAbstract.class.getDeclaredField("rand"); r.setAccessible(true); r.set(RandStandard.INSTANCE,new Random(seed));
        Field id = RandAbstract.class.getDeclaredField("id"); id.setAccessible(true); id.setInt(RandStandard.INSTANCE,0);
    }
    static String f(float v) { return Integer.toHexString(Float.floatToRawIntBits(v)); }
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell = IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            for(long s : new long[]{0,1,42,12345,-1}) for(boolean female : new boolean[]{false,true}) {
                SurvivorDesc desc = new SurvivorDesc(); desc.setFemale(female);
                seed(s);
                IsoPlayer p = new IsoPlayer(cell,desc,8280,11670,0);
                Color c = p.getSpeakColour();
                out.println("INIT "+s+" "+(female?1:0)+" "+BodyProbe.g(RandStandard.INSTANCE,"id")+" "+p.getPatience()+" "+f(p.getX())+" "+f(p.getY())+" "+f(p.getZ())+" "+f(p.getNextX())+" "+f(p.getNextY())+" "+f(p.getLastX())+" "+f(p.getLastY())+" "+f(p.getHealth())+" "+p.getForwardIsoDirection().name()+" "+f(p.getForwardDirection().x)+" "+f(p.getForwardDirection().y)+" "+f(c.r)+" "+f(c.g)+" "+f(c.b)+" "+p.bareHands.getFullType());
                cell.getObjectList().remove(p);
            }
        });
    }
}
