import java.io.PrintStream;
import java.lang.reflect.Method;
import java.util.Map;
import zombie.GameTime;
import zombie.characters.CharacterInputMode;
import zombie.characters.IsoGameCharacter;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.characters.component.CharacterInputComponent;
import zombie.characters.skills.PerkFactory;
import zombie.characters.BodyDamage.BodyPart;
import zombie.core.Core;
import zombie.iso.IsoCell;
import zombie.iso.IsoDirections;
import zombie.iso.IsoWorld;
import zombie.iso.Vector2;
import zombie.network.GameServer;
import zombie.scripting.objects.CharacterTrait;
import zombie.scripting.objects.MoodleType;
import zombie.ui.SpeedControls;
import zombie.ui.UIManager;

/** Actual isolated local-player methods, not a synthetic reimplementation of a complete game tick. */
public final class PlayerMoveProbe {
    static class Input extends CharacterInputComponent {
        boolean forward, backward, left, right, run, previous, sprint, aim, gamepad;
        @Override public CharacterInputMode getInputMode() { return gamepad ? CharacterInputMode.GAMEPAD : CharacterInputMode.KEYBOARD; }
        @Override public boolean isForwardKeyDown() { return forward; }
        @Override public boolean isBackwardKeyDown() { return backward; }
        @Override public boolean isLeftKeyDown() { return left; }
        @Override public boolean isRightKeyDown() { return right; }
        @Override public boolean isRunButtonDown() { return run && isAllowRun(); }
        @Override public boolean wasRunButtonDown() { return previous && isAllowRun(); }
        @Override public boolean isSprintButtonDown() { return sprint; }
        @Override public boolean isAnyAimKeyDown() { return aim || isForceAim(); }
        @Override public boolean isAttackButtonDown() { return false; }
        @Override public boolean isMeleeButtonDown() { return false; }
        @Override public boolean isInteractButtonDown() { return false; }
    }
    static class Player extends IsoPlayer {
        Input input = new Input();
        Vector2 aimVector = new Vector2();
        Player(IsoCell cell) { super(cell, new SurvivorDesc(), 8280, 11670, 0); }
        @Override public CharacterInputComponent getCharacterInputComponent() {
            return input == null ? super.getCharacterInputComponent() : input;
        }
        @Override public Vector2 getAimVector(Vector2 out) { return out.set(aimVector); }
    }
    static String f(float v) { return Integer.toHexString(Float.floatToRawIntBits(v)); }
    static int b(boolean v) { return v ? 1 : 0; }
    static String v(Vector2 v) { return f(v.x)+" "+f(v.y); }
    static Method method(Class<?> c, String name, Class<?>... types) throws Exception {
        Method m = c.getDeclaredMethod(name, types); m.setAccessible(true); return m;
    }
    static void keys(Input i, int mask) {
        i.forward=(mask&1)!=0; i.backward=(mask&2)!=0; i.left=(mask&4)!=0; i.right=(mask&8)!=0;
    }
    static void moodle(Player p, MoodleType t, int value) throws Exception {
        Object m=((Map<?,?>)BodyProbe.g(p.getMoodles(),"moodles")).get(t);
        BodyProbe.setField(m,"moodleLevel",value);
    }
    static void rates(PrintStream out, Player p) throws Exception {
        Method walk=method(IsoPlayer.class,"calculateWalkSpeed");
        Method idle=method(IsoGameCharacter.class,"calculateIdleSpeed");
        for(int n=0;n<18;n++) {
            int end=n<5?n:0, heavy=n==5?3:0, panic=n==6?4:0;
            moodle(p,MoodleType.ENDURANCE,end);
            moodle(p,MoodleType.HEAVY_LOAD,heavy);
            moodle(p,MoodleType.PANIC,panic);
            moodle(p,MoodleType.HYPOTHERMIA,n==7?2:0);
            moodle(p,MoodleType.HYPERTHERMIA,n==8?3:0);
            p.getCharacterTraits().set(CharacterTrait.ADRENALINE_JUNKIE,n==6);
            p.setPerkLevelDebug(PerkFactory.Perks.Sprinting,n==9?5:0);
            p.setPerkLevelDebug(PerkFactory.Perks.Nimble,n==10?6:0);
            p.setRunning(n>=1&&n<=5 || n==9);
            p.setSprinting(n==11);
            p.setIsAiming(n==10);
            p.setSneaking(n==12||n==13);
            p.setSlowFactor(n==14?0.1f:0);
            BodyProbe.setField(p,"runSpeedModifier",n==15?0.85f:1f);
            BodyProbe.setField(p,"walkSpeedModifier",n==15?0.85f:1f);
            BodyPart torso=p.getBodyDamage().getBodyParts().get(6);
            BodyPart upper=p.getBodyDamage().getBodyParts().get(11);
            BodyPart footL=p.getBodyDamage().getBodyParts().get(15);
            BodyPart footR=p.getBodyDamage().getBodyParts().get(16);
            BodyProbe.setField(torso,"scratchTime",n==16?3f:0f);
            BodyProbe.setField(torso,"bandaged",n==16);
            BodyProbe.setField(upper,"additionalPain",n==17?30f:0f);
            BodyProbe.setField(footL,"haveBullet",n==12||n==17);
            BodyProbe.setField(footR,"fractureTime",n==13?21f:0f);
            BodyProbe.setField(footR,"splintFactor",n==13?3f:0f);
            walk.invoke(p);
            float idleSpeed=(Float)idle.invoke(p);
            out.println("RATE "+n+" "+b(p.isRunning())+" "+b(p.isSprinting())+" "+
                f(p.getVariableFloat("WalkSpeed",0))+" "+f(p.getVariableFloat("RunSpeed",0))+" "+
                f(p.getVariableFloat("WalkInjury",0))+" "+f(idleSpeed)+" "+
                f(p.getVariableFloat("sneakLimpSpeedScale",0))+" "+f(p.getVariableFloat("StrafeSpeed",0))+" "+
                BodyProbe.fv(p,"fullSpeedMod"));
        }
    }
    static void rawInput(PrintStream out, Player p) throws Exception {
        Method update=method(IsoPlayer.class,"UpdateInputState",IsoPlayer.InputState.class);
        IsoPlayer.InputState state=new IsoPlayer.InputState();
        for (int n=0;n<16;n++) {
            Input i=p.input;
            i.gamepad=n>=12;
            i.run=n==1||n==4||n==6||n==8||n==12||n==13||n==14;
            i.previous=n==5||n==7||n==9;
            i.sprint=n==2||n==3||n==12||n==15;
            i.aim=n==0||n==1||n==2;
            i.setAllowSprint(n!=3&&n!=14);
            i.setAllowRun(n!=13);
            i.setForceAim(n==10||n==1);
            i.setForceRun(n==11);
            i.setForceSprint(n==14);
            Core.getInstance().setOptiondblTapJogToSprint(n>=4&&n<=9);
            update.invoke(p,state);
            out.println("INPUT "+n+" "+f(state.movementRate)+" "+b(state.sprinting)+" "+
                b(state.isAiming)+" "+b(state.isCharging)+" "+b(i.isForceAim())+" "+
                BodyProbe.fv(p,"pressedRun")+" "+BodyProbe.fv(p,"pressedRunTimer"));
        }
        p.input.setAllowRun(true); p.input.setAllowSprint(true); p.input.setForceRun(false);
        p.input.setForceSprint(false); p.input.setForceAim(false); p.input.gamepad=false;
    }
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell=IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            Player p=new Player(cell);
            // Construct the real speed controls in dedicated-server mode (HUDButton does not load textures).
            UIManager.speedControls=new SpeedControls();
            // IsJustMoved and input now follow the local single-player branch. No renderer is ticked.
            GameServer.server=false;
            p.setCurrent(null); // explicitly isolate indoor/no-square speed math, no trees or floor side effects.
            Input i=p.input;
            for(int allow=0;allow<2;allow++) for(int run=0;run<2;run++) for(int mask=0;mask<16;mask++) {
                i.setAllowRun(allow!=0); i.run=run!=0; keys(i,mask);
                out.println("KEY "+allow+" "+run+" "+mask+" "+v(i.getInputMoveVector(new Vector2())));
            }
            i.setAllowRun(true); i.run=false;
            rawInput(out,p);
            Method move=method(IsoPlayer.class,"updateMovementFromInput",IsoPlayer.MoveVars.class);
            for(int run=0;run<2;run++) for(int mask=0;mask<16;mask++) {
                i.run=run!=0; keys(i,mask); p.setJustMoved(false);
                p.setIsAiming(false); p.setForwardIsoDirection(IsoDirections.W);
                IsoPlayer.MoveVars mv=new IsoPlayer.MoveVars();
                move.invoke(p,mv);
                out.println("MOVE "+run+" "+mask+" "+b(p.isJustMoved())+" "+mv.newFacing.name()+" "+
                    f(mv.moveX)+" "+f(mv.moveY)+" "+f(mv.strafeX)+" "+f(mv.strafeY)+" "+
                    v(p.playerMoveDir)+" "+p.getForwardIsoDirection().name()+" "+v(p.getForwardDirection()));
            }
            Method timers=method(IsoPlayer.class,"setBeenMovingSprinting");
            GameTime.instance.setMultiplier(1f);
            for(int n=0;n<8;n++) {
                p.setBeenMovingFor(n==0?0:n==1?69.9f:n==2?0.1f:12f);
                p.setBeenSprintingFor(n==0?0:n==1?99.9f:10f);
                p.setJustMoved(n!=2&&n!=4);
                p.setSprinting(n<4);
                timers.invoke(p);
                out.println("TIMER "+n+" "+f(GameTime.instance.getMultiplier())+" "+
                    f(p.getBeenMovingFor())+" "+f(p.getBeenSprintingFor()));
            }
            rates(out,p);
        });
    }
}
