import java.lang.reflect.Method;
import zombie.ai.states.OpenWindowState;
import zombie.characters.CharacterStat;
import zombie.characters.IsoGameCharacter;
import zombie.characters.IsoPlayer;
import zombie.characters.skills.PerkFactory;
import zombie.core.random.Rand;
import zombie.iso.IsoCell;
import zombie.iso.IsoDirections;
import zombie.iso.IsoGridSquare;
import zombie.iso.IsoWorld;
import zombie.iso.SpriteDetails.IsoFlagType;
import zombie.iso.objects.IsoWindow;
import zombie.network.GameServer;
import zombie.scripting.objects.CharacterTrait;

/** Exercise the actual attempt callback with a seeded java.util.Random
 * substituted for RandStandard, as in PlayerDrinkProbe. */
public final class PlayerWindowLockProbe {
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell=IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            IsoPlayer p=new PlayerWindowProbe.Player(cell);
            GameServer.server=false; IsoPlayer.setInstance(p);
            IsoGridSquare square=IsoGridSquare.getNew(cell,null,8280,11670,0);
            IsoGridSquare other=IsoGridSquare.getNew(cell,null,8279,11670,0);
            square.setAdjacentSquare(IsoDirections.W,other);
            other.setAdjacentSquare(IsoDirections.E,square);
            p.setX(8280.5f);p.setY(11670.5f);p.setZ(0);p.setCurrent(square);
            PlayerWindowProbe.Window w=new PlayerWindowProbe.Window(cell,square,other);
            square.getObjects().add(w);
            OpenWindowState state=OpenWindowState.instance();
            Method attempt=PlayerMoveProbe.method(OpenWindowState.class,"onAttemptFinished",IsoGameCharacter.class,IsoWindow.class);
            int n=0;
            for(int mode=0;mode<5;mode++) {
                boolean locked=mode!=0, permanent=mode==3||mode==4, exterior=mode!=1&&mode!=4;
                if(exterior)square.getProperties().set(IsoFlagType.exterior);else square.getProperties().unset(IsoFlagType.exterior);
                for(int strength=0;strength<=10;strength++)for(boolean burglar:new boolean[]{false,true})
                    for(long seed:new long[]{0,1,2,3,4,5,6,7,8,9,42,12345,987654321}) {
                        int fitness=(int)(seed%11);
                        boolean jogger=(seed&1)!=0;
                        float before=seed==0?.001f:.75f;
                        p.getCharacterTraits().set(CharacterTrait.BURGLAR,burglar);
                        p.getCharacterTraits().set(CharacterTrait.JOGGER,jogger);
                        p.setPerkLevelDebug(PerkFactory.Perks.Strength,strength);
                        p.setPerkLevelDebug(PerkFactory.Perks.Fitness,fitness);
                        p.getStats().set(CharacterStat.ENDURANCE,before);
                        PlayerWindowProbe.set(w,"locked",locked);
                        PlayerWindowProbe.set(w,"permaLocked",permanent);
                        PlayerWindowProbe.set(w,"open",false);
                        p.set(OpenWindowState.WINDOW,w);
                        p.setVariable("OpenWindowOutcome","struggle");
                        p.clearVariable("StopAfterAnimLooped");
                        PlayerDrinkProbe.seed(seed);
                        attempt.invoke(state,p,w);
                        String outcome=p.getVariableString("OpenWindowOutcome");
                        String stop=p.getVariableString("StopAfterAnimLooped");
                        out.println("LOCK "+n+++" "+mode+" "+strength+" "+fitness+" "+PlayerMoveProbe.b(burglar)+" "+PlayerMoveProbe.b(jogger)+" "+seed+" "+PlayerMoveProbe.f(before)+" "+outcome+" "+(stop.isEmpty()?"-":stop)+" "+PlayerMoveProbe.b(w.isPermaLocked())+" "+PlayerMoveProbe.b(p.get(OpenWindowState.WINDOW)!=null)+" "+PlayerMoveProbe.f(p.getStats().get(CharacterStat.ENDURANCE))+" "+PlayerDrinkProbe.draws()+" "+Rand.Next(1000000));
                    }
            }
        });
    }
}
