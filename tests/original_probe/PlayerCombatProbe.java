import java.lang.reflect.Method;
import zombie.ai.states.StaggerBackState;
import zombie.characters.CharacterStat;
import zombie.characters.IsoGameCharacter;
import zombie.characters.IsoPlayer;
import zombie.characters.IsoZombie;
import zombie.characters.SurvivorDesc;
import zombie.characters.skills.PerkFactory;
import zombie.inventory.types.HandWeapon;
import zombie.iso.IsoCell;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;
import zombie.scripting.objects.CharacterTrait;
import zombie.scripting.objects.MoodleType;

/** Real original standing shove leaf methods with controlled damageSplit,
 * modDelta and trait/moodle facts. Hit callbacks, RNG ordering and animation
 * state transitions are intentionally outside this differential. */
public final class PlayerCombatProbe {
    static String f(float value) { return Integer.toHexString(Float.floatToRawIntBits(value)); }
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell=IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            IsoPlayer p=new IsoPlayer(cell,new SurvivorDesc(),8280,11670,0);
            IsoZombie z=new IsoZombie(cell);
            GameServer.server=false;
            IsoPlayer.setInstance(p);
            IsoPlayer.setLocalPlayer(0,p);
            p.setCurrent(cell.getGridSquare(8280,11670,0));
            z.setCurrent(p.getCurrentSquare());
            p.setX(0f);p.setY(0f);p.setZ(0f);
            p.setForwardDirection(1f,0f);
            p.setDoShove(true);
            HandWeapon w=p.bareHands;
            out.println("WEAPON "+f(w.getMaxRange(p))+" "+f(w.getMinAngle())+" "+f(w.getMaxAngle())+" "+f(w.getPushBackMod())+" "+f(w.hitAngleMod));
            Method direction=IsoGameCharacter.class.getDeclaredMethod("calculateHitDirection",HandWeapon.class,IsoGameCharacter.class);
            direction.setAccessible(true);
            for(int n=0;n<128;n++){
                int strength=n%11, end=n%5, heavy=(n/3)%5, panic=(n/7)%5;
                boolean strong=n%4==1, weak=n%4==2;
                float endurance=new float[]{1f,.5f,.49f,.25f,.1f}[n%5];
                float split=new float[]{.1f,.4f,.8f,4f}[(n/5)%4];
                float mod=new float[]{.3f,1f,1.5f,2f}[(n/11)%4];
                float x=new float[]{0f,.25f,.8f,1.1f,-.5f}[n%5];
                float y=new float[]{0f,.25f,-.5f}[(n/3)%3];
                p.setPerkLevelDebug(PerkFactory.Perks.Strength,strength);
                PlayerEnduranceProbe.moodle(p,MoodleType.ENDURANCE,end);
                PlayerEnduranceProbe.moodle(p,MoodleType.HEAVY_LOAD,heavy);
                PlayerEnduranceProbe.moodle(p,MoodleType.PANIC,panic);
                p.getCharacterTraits().set(CharacterTrait.STRONG,strong);
                p.getCharacterTraits().set(CharacterTrait.WEAK,weak);
                p.getStats().set(CharacterStat.ENDURANCE,endurance);
                p.knockbackAttackMod=1f;
                z.setX(x);z.setY(y);z.setZ(0f);
                // Hit() applies 1.5 before the real processHitDamage call.
                direction.invoke(z,w,p);
                z.processHitDamage(w,p,split,true,mod*1.5f);
                z.setStaggerTimeMod(w.getStaggerBackTimeMod(p,z));
                out.println("HIT "+n+" "+f(p.getShovingMod())+" "+p.calculateCritChance(z)+" "+
                    f(z.getHitDir().x)+" "+f(z.getHitDir().y)+" "+f(z.getHitForce())+" "+
                    f(StaggerBackState.instance().getMaxStaggerTime(z)));
            }
        });
    }
}
