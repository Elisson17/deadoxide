import java.io.PrintStream;
import java.lang.reflect.Method;
import zombie.characters.IsoGameCharacter;
import zombie.characters.IsoPlayer;
import zombie.characters.TimedInputHandler;
import zombie.characters.BodyDamage.BodyPart;
import zombie.core.Core;
import zombie.iso.IsoCell;
import zombie.iso.IsoDirections;
import zombie.iso.IsoGridSquare;
import zombie.iso.IsoWorld;
import zombie.iso.SpriteDetails.IsoFlagType;
import zombie.network.GameServer;
import zombie.scripting.objects.MoodleType;
import zombie.ui.SpeedControls;
import zombie.ui.UIManager;

/** Original keyboard edge handler and isolated local-player sneak/rate methods. */
public final class PlayerSneakProbe {
    static class Input extends PlayerMoveProbe.Input {
        boolean crouch;
        @Override public boolean isCrouchButtonDown() { return crouch; }
    }
    static String f(float v) { return PlayerMoveProbe.f(v); }
    static int b(boolean v) { return PlayerMoveProbe.b(v); }

    static void keys(PrintStream out, PlayerMoveProbe.Player p, Input input) throws Exception {
        TimedInputHandler handler=(TimedInputHandler)BodyProbe.g(input,"toggleCrouch");
        Method sneak=PlayerMoveProbe.method(IsoPlayer.class,"updateSneakKey");
        Method sample=PlayerMoveProbe.method(IsoPlayer.class,"UpdateInputState",IsoPlayer.InputState.class);
        Core.getInstance().setOptiondblTapJogToSprint(false);
        p.setSneaking(false);
        IsoPlayer.InputState state=new IsoPlayer.InputState();
        // Press, hold, release, press again; also run/sprint/aim while sneaking.
        int[] masks={0,1,1,0,3,3,0,1,5,9,0,1,0};
        for(int n=0;n<masks.length;n++) {
            int mask=masks[n];
            input.crouch=(mask&1)!=0;
            input.run=(mask&2)!=0;
            input.sprint=(mask&4)!=0;
            input.aim=(mask&8)!=0;
            handler.updateState();
            boolean pressed=input.isCrouchButtonPressed();
            sneak.invoke(p);
            sample.invoke(p,state);
            out.println("KEY "+n+" "+mask+" "+b(pressed)+" "+b(p.isSneaking())+" "+
                b(p.getVariableBoolean("sneaking"))+" "+f(state.movementRate)+" "+b(state.sprinting)+" "+
                b(state.isAiming)+" "+b(state.isCharging));
        }
    }

    static void rates(PrintStream out, PlayerMoveProbe.Player p) throws Exception {
        Method walk=PlayerMoveProbe.method(IsoPlayer.class,"calculateWalkSpeed");
        Method idle=PlayerMoveProbe.method(IsoGameCharacter.class,"calculateIdleSpeed");
        BodyPart foot=p.getBodyDamage().getBodyParts().get(15);
        // Full sneak/near-wall/foot injury/run-request combinations, plus sprint,
        // effective endurance gates, barefoot modifiers and aimed strafe.
        for(int n=0;n<24;n++) {
            boolean sneak=n<16?(n&1)!=0:true;
            boolean wall=n<16?(n&2)!=0:n==18||n==20;
            boolean injury=n<16?(n&4)!=0:n!=22;
            boolean run=n<16?(n&8)!=0:n==19;
            boolean sprint=n==16||n==17||n==18;
            int endurance=n==17?2:n==19?3:0;
            p.setSneaking(sneak);p.setNearWallCrouching(wall);
            p.setRunning(run);p.setSprinting(sprint);p.setIsAiming(n==20||n==22);
            PlayerMoveProbe.moodle(p,MoodleType.ENDURANCE,endurance);
            BodyProbe.setField(foot,"haveBullet",injury);
            BodyProbe.setField(p,"runSpeedModifier",n==21?.85f:1f);
            BodyProbe.setField(p,"walkSpeedModifier",n==21?.85f:1f);
            p.setSlowFactor(n==23?.1f:0f);
            walk.invoke(p);
            out.println("RATE "+n+" "+b(p.getVariableBoolean("sneaking"))+" "+b(p.getVariableBoolean("nearWallCrouching"))+" "+
                b(p.isRunning())+" "+b(p.isSprinting())+" "+f(p.getVariableFloat("WalkSpeed",0))+" "+
                f(p.getVariableFloat("RunSpeed",0))+" "+f(p.getVariableFloat("WalkInjury",0))+" "+
                f((Float)idle.invoke(p))+" "+f(p.getVariableFloat("sneakLimpSpeedScale",0))+" "+
                f(p.getVariableFloat("StrafeSpeed",0))+" "+BodyProbe.fv(p,"fullSpeedMod"));
        }
    }

    // Fixture grammar: '-' absent square, '.' empty properties, comma-separated
    // actual IsoFlagType names and @<CloseSneakBonus> from the shipped tiles.
    static IsoGridSquare square(IsoCell cell,int x,int y,String spec) {
        if(spec.equals("-")) return null;
        IsoGridSquare sq=IsoGridSquare.getNew(cell,null,x,y,0);
        if(!spec.equals(".")) for(String token:spec.split(",")) {
            if(token.startsWith("@")) {
                String value=token.substring(1);
                sq.getProperties().set("CloseSneakBonus",value);
                if(!value.equals(sq.getProperties().get("CloseSneakBonus")))
                    throw new IllegalStateException("missing tile alias "+value);
            } else sq.getProperties().set(IsoFlagType.valueOf(token));
        }
        return sq;
    }
    static void grid(PrintStream out,IsoCell cell,PlayerMoveProbe.Player p) {
        String[] modifiers={".","solidtrans","collideN","collideW","WindowN","WindowW","doorN","doorW",
            "solid","solidtrans,collideN","@250","@250,collideN","@1000,solidtrans,doorW"};
        for(int n=0;n<modifiers.length;n++) {
            IsoGridSquare sq=square(cell,8280,11670,modifiers[n]);
            out.println("MOD "+n+" "+f(sq.getGridSneakModifier(false))+" "+f(sq.getGridSneakModifier(true)));
        }
        // Current, north, south, east, west. All fixtures are vehicle-free.
        String[][] cases={
            {".",".",".",".","."}, {".","collideN",".",".","."},
            {".","@1000",".",".","."}, {".","solidtrans,collideN","@1000",".","."},
            {".",".","solidtrans,collideN","@1000","@1000"},
            {".",".","@250,solidtrans,collideN","@1000","@1000"},
            {".",".","solidtrans","@1000","@1000"},
            {".",".",".","@250,solidtrans","@1000"},
            {".",".",".","solidtrans","@1000"},
            {".",".",".",".","@250,solidtrans,doorW"},
            {"@250,collideN",".",".",".","."}, {"solidtrans",".",".",".","."},
            {"@1000",".","@250",".","."}, {".","-","-","-","-"},
            {".","-","-","-","solidtrans"}, {"@1000","solidtrans","@1000",".","."},
            {"@1000","solidtrans","@1000",".","."}, {"-","-","-","-","-"}
        };
        IsoDirections[] dirs={IsoDirections.N,IsoDirections.S,IsoDirections.E,IsoDirections.W};
        int[] dx={0,0,1,-1},dy={-1,1,0,0};
        if(p.isNearVehicle()) throw new IllegalStateException("grid fixture unexpectedly near vehicle");
        for(int n=0;n<cases.length;n++) {
            IsoGridSquare center=square(cell,8280,11670,cases[n][0]);
            if(center!=null) for(int i=0;i<4;i++)
                center.setAdjacentSquare(dirs[i],square(cell,8280+dx[i],11670+dy[i],cases[n][i+1]));
            p.setCurrent(center);
            p.setSneaking(n!=16);
            // Ensure checkIsNearWall clears a previously set flag on no-near.
            p.setNearWallCrouching(true);
            float bonus=p.checkIsNearWall();
            out.println("GRID "+n+" "+b(p.isSneaking())+" "+f(bonus)+" "+b(p.isNearWallCrouching())+" "+b(p.getVariableBoolean("nearWallCrouching")));
        }
        p.setCurrent(null);
    }

    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0],out->{
            IsoCell cell=IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            PlayerMoveProbe.Player p=new PlayerMoveProbe.Player(cell);
            Input input=new Input();p.input=input;
            UIManager.speedControls=new SpeedControls();
            GameServer.server=false;
            p.setCurrent(null);
            keys(out,p,input);
            rates(out,p);
            grid(out,cell,p);
        });
    }
}
