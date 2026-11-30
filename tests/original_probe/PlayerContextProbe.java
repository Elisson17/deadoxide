import java.io.PrintStream;
import java.lang.reflect.Method;
import java.util.ArrayList;
import zombie.GameTime;
import zombie.characters.ContextualAction;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.core.math.PZMath;
import zombie.input.GameKeyboard;
import zombie.iso.IsoCell;
import zombie.iso.IsoDirections;
import zombie.iso.IsoGridSquare;
import zombie.iso.IsoObject;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;

/** Calls original doContext, pickBestContextualAction and updateUseKey. */
public final class PlayerContextProbe {
    static class Player extends IsoPlayer {
        final ArrayList<IsoDirections> calls=new ArrayList<>();
        final IsoObject dummy;
        int shiftCalls;
        boolean timing,down,local=true,success;
        int actionCalls;
        float actionTime;
        Player(IsoCell cell){super(cell,new SurvivorDesc(),8280,11670,0);dummy=new IsoObject(cell);}
        @Override public IsoObject getContextDoorOrWindowOrWindowFrame(IsoDirections dir){
            calls.add(dir);
            // A plain IsoObject terminates NSWE lookup without creating an
            // action. No fake action order; original doContext makes each call.
            return dummy;
        }
        @Override public boolean isShiftKeyDown(){shiftCalls++;return true;}
        @Override public boolean isInteractButtonDown(){return down;}
        @Override public boolean isLocalPlayer(){return local;}
        @Override public boolean doContext(){
            if(!timing)return super.doContext();
            actionCalls++;actionTime=timePressedContext;return success;
        }
    }
    static String f(float v){return PlayerMoveProbe.f(v);}
    static int b(boolean v){return PlayerMoveProbe.b(v);}
    static String dirs(ArrayList<IsoDirections> calls){
        if(calls.isEmpty())return "-";
        return String.join(",",calls.stream().map(IsoDirections::name).toList());
    }
    static void directions(PrintStream out,Player p,IsoCell cell) throws Exception {
        IsoDirections[] facing={IsoDirections.N,IsoDirections.NW,IsoDirections.W,IsoDirections.SW,IsoDirections.S,IsoDirections.SE,IsoDirections.E,IsoDirections.NE};
        float[][] offsets={{.25f,.125f},{.125f,.75f},{.5f,.5f},{.75f,.875f},{.875f,.25f}};
        int n=0;
        for(IsoDirections dir:facing)for(float[] xy:offsets){
            direction(out,p,cell,n++,dir,8280+xy[0],11670+xy[1],255,true);
        }
        direction(out,p,cell,n++,IsoDirections.NW,8280.75f,11670.25f,255&~(1<<IsoDirections.NW.ordinal()),true);
        direction(out,p,cell,n++,IsoDirections.NW,8280.75f,11670.25f,1<<IsoDirections.NW.ordinal(),true);
        direction(out,p,cell,n++,IsoDirections.NE,8280.25f,11670.25f,(1<<IsoDirections.NE.ordinal())|(1<<IsoDirections.E.ordinal()),true);
        direction(out,p,cell,n++,IsoDirections.S,8280.25f,11670.25f,1<<IsoDirections.S.ordinal(),true);
        direction(out,p,cell,n++,IsoDirections.W,8280.25f,11670.25f,0,true);
        direction(out,p,cell,n++,IsoDirections.E,8280.25f,11670.25f,255,false);
        direction(out,p,cell,n++,IsoDirections.NW,-1.25f,-2.75f,255,true);
        direction(out,p,cell,n++,IsoDirections.SE,-1.75f,-2.25f,255,true);
    }
    static void direction(PrintStream out,Player p,IsoCell cell,int n,IsoDirections dir,float x,float y,int mask,boolean current) throws Exception {
        p.setX(x);p.setY(y);p.setZ(0);p.setForwardIsoDirection(dir);
        int ix=PZMath.fastfloor(x),iy=PZMath.fastfloor(y);
        IsoGridSquare sq=current?IsoGridSquare.getNew(cell,null,ix,iy,0):null;
        if(sq!=null)for(IsoDirections d:IsoDirections.values()){
            if(d.ordinal()<8&&(mask&(1<<d.ordinal()))!=0)
                sq.setAdjacentSquare(d,IsoGridSquare.getNew(cell,null,ix+d.dx(),iy+d.dy(),0));
        }
        p.setCurrent(sq);p.calls.clear();p.shiftCalls=0;p.timePressedContext=.125f;
        boolean result=p.doContext();
        out.println("DIR "+n+" "+dir.name()+" "+f(x)+" "+f(y)+" "+mask+" "+b(current)+" "+dirs(p.calls)+" "+b(p.shiftCalls>0)+" "+b(result));
    }
    static void priorities(PrintStream out,Player p) throws Exception {
        for(ContextualAction.Action a:ContextualAction.Action.values()){
            ContextualAction c=ContextualAction.alloc(a);
            out.println("PRIORITY "+a.name()+" "+c.priority+" "+b(c.behind));c.release();
        }
        Method pick=PlayerMoveProbe.method(IsoPlayer.class,"pickBestContextualAction",ArrayList.class);
        int[][] cases={{},{-1,0},{-2,1},{0,0},{90,0,100,1},{100,1,100,0},{100,0,100,1},
            {100,0,100,0},{100,1,100,1},{90,0,100,0,100,1},{0,1,-1,0},{-1,1,0,0},
            {-1,0,-1,1},{Integer.MAX_VALUE,1,Integer.MAX_VALUE,0},{90,1,100,1,90,0,100,0},{100,1,90,0}};
        for(int n=0;n<cases.length;n++){
            ArrayList<ContextualAction> list=new ArrayList<>();int[] row=cases[n];
            for(int i=0;i<row.length;i+=2){ContextualAction a=ContextualAction.alloc(ContextualAction.Action.ToggleDoor);a.priority=row[i];a.behind=row[i+1]!=0;list.add(a);}
            Object best=pick.invoke(p,list);out.println("PICK "+n+" "+list.indexOf(best));
            ContextualAction.releaseAll(list);
        }
    }
    static void timing(PrintStream out,Player p) throws Exception {
        Method update=PlayerMoveProbe.method(IsoPlayer.class,"updateUseKey");
        Method clear=PlayerMoveProbe.method(IsoPlayer.class,"clearUseKeyVariables");
        p.timing=true;p.setCurrent(null);
        // bit 1 down, 2 local, 4 Lua allowed, 8 action succeeds, 16 server,
        // 32 grapple cancellation. Fractional fps multipliers exercise dt.
        int[][] sequences={{6,7,7,14},{7,7,7,7,7,6},{7,7,15,15,6},{7,3,7,6},{7,2,6},{7,5,6},{7,23,6},{7,39,6},{15,14},{7,7,7,7,7,7,14}};
        for(int n=0;n<sequences.length;n++){
            clear.invoke(p);
            for(int i=0;i<sequences[n].length;i++){
                int mask=sequences[n][i];p.down=(mask&1)!=0;p.local=(mask&2)!=0;
                GameKeyboard.doLuaKeyPressed=(mask&4)!=0;p.success=(mask&8)!=0;
                GameServer.server=(mask&16)!=0;p.setGrappleThrowOutWindow((mask&32)!=0);
                GameTime.instance.fpsMultiplier=n==9?1.25f:n==8?30f:7.5f;
                float dt=GameTime.instance.getRealworldSecondsSinceLastUpdate();p.actionCalls=0;p.actionTime=0;
                boolean result=(Boolean)update.invoke(p);
                out.println("KEY "+n+" "+i+" "+mask+" "+f(dt)+" "+f(p.timePressedContext)+" "+b((Boolean)BodyProbe.g(p,"pressContext"))+" "+b(result)+" "+p.actionCalls+" "+f(p.actionTime)+" "+PZMath.fastfloor(p.actionTime*1000f));
            }
        }
        p.timing=false;GameServer.server=false;GameKeyboard.doLuaKeyPressed=true;p.setGrappleThrowOutWindow(false);
    }
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0],out->{
            IsoCell cell=IsoWorld.instance.currentCell;BodyProbe.load(cell);
            Player p=new Player(cell);GameServer.server=false;IsoPlayer.setInstance(p);
            directions(out,p,cell);priorities(out,p);timing(out,p);
        });
    }
}
