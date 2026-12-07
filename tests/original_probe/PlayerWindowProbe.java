import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import zombie.characters.ContextualAction;
import zombie.characters.IsoGameCharacter;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.iso.IsoCell;
import zombie.iso.IsoDirections;
import zombie.iso.IsoGridSquare;
import zombie.iso.IsoWorld;
import zombie.iso.objects.IsoWindow;
import zombie.network.GameServer;

/** Original doContextWindow, isolating the caller's window standability
 * predicate from the streamed polygon map. All classification and candidate
 * creation are the actual Java methods; no reimplementation in the probe. */
public final class PlayerWindowProbe {
    static final class Player extends IsoPlayer {
        Player(IsoCell cell) { super(cell,new SurvivorDesc(),8280,11670,0); }
        @Override public boolean isShiftKeyDown() { return false; }
    }
    static final class Window extends IsoWindow {
        final IsoGridSquare opposite;
        boolean standable;
        Window(IsoCell cell,IsoGridSquare square,IsoGridSquare opposite) {
            super(cell);setSquare(square);this.opposite=opposite;
        }
        @Override public IsoGridSquare getOppositeSquare(){return opposite;}
        @Override public boolean canClimbThrough(IsoGameCharacter character) {
            // Preserve actual intact/open/barricade/closing checks, bypass
            // only world geometry (canClimbThroughHelper receives null).
            return standable && super.canClimbThrough(null);
        }
    }
    static void set(Object object,String name,boolean value)throws Exception {
        Field f=IsoWindow.class.getDeclaredField(name);f.setAccessible(true);f.setBoolean(object,value);
    }
    @SuppressWarnings("unchecked")
    public static void main(String[] args)throws Exception {
        ServerHarness.run(args[0],out->{
            IsoCell cell=IsoWorld.instance.currentCell;BodyProbe.load(cell);
            Player p=new Player(cell);GameServer.server=false;IsoPlayer.setInstance(p);
            Method classify=PlayerMoveProbe.method(IsoPlayer.class,"doContextWindow",IsoDirections.class,IsoWindow.class,boolean.class);
            ArrayList<ContextualAction> actions=(ArrayList<ContextualAction>)BodyProbe.g(p,"contextualActions");
            int n=0;
            for(IsoDirections dir:new IsoDirections[]{IsoDirections.N,IsoDirections.W,IsoDirections.S,IsoDirections.E}){
                int x=8280,y=11670;
                IsoGridSquare start=IsoGridSquare.getNew(cell,null,x,y,0);
                IsoGridSquare end=IsoGridSquare.getNew(cell,null,x+dir.dx(),y+dir.dy(),0);
                start.setAdjacentSquare(dir,end);end.setAdjacentSquare(dir.Rot180(),start);
                p.setX(x+.5f);p.setY(y+.5f);p.setZ(0);p.setCurrent(start);p.setForwardIsoDirection(dir);
                boolean own=dir==IsoDirections.N||dir==IsoDirections.W;
                Window window=new Window(cell,own?start:end,own?end:start);
                set(window,"north",dir==IsoDirections.N||dir==IsoDirections.S);
                window.getSquare().getObjects().add(window);
                for(boolean open:new boolean[]{false,true})for(boolean standable:new boolean[]{false,true})
                    for(float seconds:new float[]{0f,.125f,Math.nextDown(.5f),.5f,Math.nextUp(.5f),1f}){
                        set(window,"open",open);window.standable=standable;p.timePressedContext=seconds;
                        ContextualAction.releaseAll(actions);
                        boolean result=(Boolean)classify.invoke(p,dir,window,false);
                        if(actions.size()>1||result!=(actions.size()==1))throw new AssertionError("unexpected original classification count");
                        String action="-";
                        if(result){
                            ContextualAction a=actions.get(0);
                            if(a.object!=window||a.square!=window.getSquare()||a.dir!=dir||a.behind||a.priority!=100)
                                throw new AssertionError("unexpected original candidate fields");
                            action=a.action.name();
                        }
                        out.println("WINDOW "+n+++" "+dir.name()+" "+PlayerMoveProbe.f(seconds)+" "+PlayerMoveProbe.b(open)+" "+PlayerMoveProbe.b(window.canClimbThrough(p))+" "+PlayerMoveProbe.b(result)+" "+action);
                    }
                ContextualAction.releaseAll(actions);
            }
        });
    }
}
