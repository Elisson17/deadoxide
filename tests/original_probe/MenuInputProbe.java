import java.io.PrintStream;
import zombie.core.SpriteRenderer;
import zombie.core.sprite.SpriteRenderState;

/** Oracle probe (tools/oracle.sh menuinput): the main menu LuaGameProbe builds (as MenuDrawProbe), then a scripted run
 * of frames with the mouse: per frame zombie.input.Mouse's statics are set (x, y, the left button; the previous button
 * states kept as Mouse.update keeps them), then the whole zombie.ui.UIManager.update(), SpriteRenderer's
 * prePopulating and UIManager.render(). The frames are 1100 ms of wall clock apart, so every UITransition fade has run
 * out and UIManager's render interval is its 1000 ms cap: what the frames draw does not depend on timing. LWJGL's
 * MouseStates are marked created with 8 buttons (headless, none is). Prints per
 * frame its sprite count, then every TextureDraw of the last frame in MenuDrawProbe's format.
 * Script (UI pixels): (0, 0); over ACCEPT (609, 506); left down; left up; still; over SOLO (170, 381); still.
 * Args: <scratch cache dir> <dir>... ; run from the game root with GlChecksAgent. */
public class MenuInputProbe {
    static final int[][] SCRIPT = {{0, 0, 0}, {609, 506, 0}, {609, 506, 1}, {609, 506, 0}, {609, 506, 0}, {170, 381, 0}, {170, 381, 0}};

    public static void main(String[] a) throws Exception {
        PrintStream out = new PrintStream(new java.io.FileOutputStream(java.io.FileDescriptor.out), false, "UTF-8");
        System.setOut(System.err);
        LuaGameProbe.init(a);
        LuaGameProbe.clock();
        LuaBootProbe.events(LuaGameProbe::enter);
        StringBuilder sb = new StringBuilder();
        Class<?> mouse = zombie.input.Mouse.class;
        // without a window LWJGL's mouse is never created, so MouseState.getButtonCount() is 0 and UIManager handles no
        // button: both cached MouseStates are marked created with GLFW's 8 buttons, as with a window
        Object cache = LuaLoadEnvProbe.field(null, mouse, "s_mouseStateCache");
        for (Object ms : (Object[]) LuaLoadEnvProbe.field(cache, cache.getClass(), "states")) {
            java.lang.reflect.Field c = ms.getClass().getDeclaredField("isCreated");
            java.lang.reflect.Field b = ms.getClass().getDeclaredField("buttonDownStates");
            c.setAccessible(true);
            b.setAccessible(true);
            c.setBoolean(ms, true);
            b.set(ms, new boolean[8]);
        }
        for (int f = 0; f < SCRIPT.length; f++) {
            int[] s = SCRIPT[f];
            final int frame = f;
            LuaGameProbe.step("frame " + f, () -> {
                // Mouse.update makes the arrays (GLFW's 8 buttons) on its first poll, which never runs headless
                if (zombie.input.Mouse.buttonDownStates == null) zombie.input.Mouse.buttonDownStates = new boolean[8];
                if (zombie.input.Mouse.buttonPrevStates == null) zombie.input.Mouse.buttonPrevStates = new boolean[8];
                boolean[] down = zombie.input.Mouse.buttonDownStates;
                boolean[] prev = zombie.input.Mouse.buttonPrevStates;
                System.arraycopy(down, 0, prev, 0, down.length);
                java.util.Arrays.fill(down, false);
                down[0] = s[2] != 0;
                java.lang.reflect.Field fx = mouse.getDeclaredField("x");
                java.lang.reflect.Field fy = mouse.getDeclaredField("y");
                fx.setAccessible(true);
                fy.setAccessible(true);
                fx.setInt(null, s[0]);
                fy.setInt(null, s[1]);
                zombie.ui.UIManager.update();
                SpriteRenderer.instance.prePopulating();
                zombie.ui.UIManager.render();
            });
            SpriteRenderState st = SpriteRenderer.instance.states.getPopulating();
            sb.append("FRAME ").append(frame).append(' ').append(st.stateUi.numSprites).append(' ').append(st.numSprites).append('\n');
            if (f + 1 < SCRIPT.length) Thread.sleep(1100);
        }
        SpriteRenderState st = SpriteRenderer.instance.states.getPopulating();
        MenuDrawProbe.dump(sb, "ui", st.stateUi);
        MenuDrawProbe.dump(sb, "main", st);
        out.print(sb);
        out.flush();
        Runtime.getRuntime().halt(0);
    }
}
