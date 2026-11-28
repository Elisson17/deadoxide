import java.lang.reflect.Field;
import zombie.GameTime;
import zombie.gameStates.GameStateMachine;
import zombie.gameStates.TISLogoState;

/** Oracle probe (tools/oracle.sh tislogo): zombie.gameStates.TISLogoState.enter and update, the original's, frame by
 * frame over scripted runs. The state is allocated without its constructor (the LogoElements' getSharedTexture needs
 * the render thread; update never reads them) and its field initialisers are set as the constructor sets them.
 * GameTime.instance's fpsMultiplier is the run's (FPSTracking sets it per frame in the game). Input: zombie.input.Mouse's
 * buttonDownStates (left) and GameKeyboard's `down` (Enter 28, Space 57, Escape 1) for one frame.
 * Prints per frame: run, frame, the StateAction, stage, screenNumber, then alpha, targetAlpha and logoDisplayTime as
 * raw float bits in hex, then noRender. A run ends at Continue or after 600 frames. */
public class TISLogoProbe {
    /** fpsMultiplier, the frame of the input (-1: none), the input (0 left, else the key) */
    static final float[][] RUNS = {{1.0f, -1, 0}, {2.37f, -1, 0}, {0.5f, -1, 0}, {1.0f, 30, 0}, {1.0f, 200, 57},
        {2.37f, 5, 1}, {1.0f, 120, 28}, {1.0f, 0, 0}};

    static Field f(String n) throws Exception {
        Field x = TISLogoState.class.getDeclaredField(n);
        x.setAccessible(true);
        return x;
    }

    public static void main(String[] a) throws Exception {
        Field uf = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        uf.setAccessible(true);
        sun.misc.Unsafe u = (sun.misc.Unsafe) uf.get(null);
        Field kd = zombie.input.GameKeyboard.class.getDeclaredField("down");
        kd.setAccessible(true);
        zombie.core.random.RandStandard.INSTANCE.init(); // GameTime.getMultiplier loads GameClient, whose ServerOptions draw
        StringBuilder sb = new StringBuilder();
        for (int r = 0; r < RUNS.length; r++) {
            float[] run = RUNS[r];
            GameTime.instance.fpsMultiplier = run[0];
            TISLogoState s = (TISLogoState) u.allocateInstance(TISLogoState.class);
            s.alphaStep = 0.02f;
            s.logoDisplayTime = 20.0f;
            s.screenNumber = 1;
            s.stage = 0;
            s.enter();
            for (int fr = 0; fr < 600; fr++) {
                boolean[] mouse = new boolean[8];
                boolean[] keys = new boolean[256];
                if (fr == (int) run[1]) {
                    if (run[2] == 0) mouse[0] = true;
                    else keys[(int) run[2]] = true;
                }
                zombie.input.Mouse.buttonDownStates = mouse;
                kd.set(null, keys);
                GameStateMachine.StateAction act = s.update();
                sb.append(r).append(' ').append(fr).append(' ').append(act).append(' ').append(s.stage).append(' ')
                    .append(s.screenNumber).append(' ').append(Integer.toHexString(Float.floatToRawIntBits(s.alpha)))
                    .append(' ').append(Integer.toHexString(Float.floatToRawIntBits(s.targetAlpha))).append(' ')
                    .append(Integer.toHexString(Float.floatToRawIntBits(s.logoDisplayTime))).append(' ')
                    .append(f("noRender").getBoolean(s)).append('\n');
                if (act == GameStateMachine.StateAction.Continue) break;
            }
        }
        System.out.print(sb);
    }
}
