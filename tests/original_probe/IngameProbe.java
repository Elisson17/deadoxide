import java.io.InputStream;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassTransform;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.MethodTransform;
import java.lang.classfile.Opcode;
import java.lang.classfile.TypeKind;
import java.lang.classfile.instruction.FieldInstruction;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.classfile.instruction.NewObjectInstruction;
import java.lang.classfile.instruction.StackInstruction;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import zombie.characters.IsoGameCharacter;
import zombie.characters.IsoPlayer;
import zombie.core.Core;
import zombie.core.SpriteRenderer;
import zombie.core.raknet.UdpConnection;
import zombie.core.textures.Texture;
import zombie.core.textures.TextureDraw;
import zombie.iso.IsoChunk;
import zombie.iso.IsoChunkMap;

/** Oracle probe (tools/oracle.sh ingame): the ORIGINAL zombie.gameStates.IngameState over tests/ingame_cases.txt. The
 * class and ScreenFader run from their own bytecode, loaded once more in a child class loader with every call out of them
 * redirected here (java.lang.classfile): a void call is logged as `Class.method` (without `zombie.`; a one-argument one
 * as `name(value)`, `_` for an object), a boolean read answers the script's flag of that name, a static write is logged
 * as `name=value`, a constructor logs `new Class` and allocates without running it. The rest is listed below. Prints
 * every outgoing call, and after each command the state's fields. */
public class IngameProbe {
    static final String STATE = "zombie.gameStates.IngameState";
    static final String FADER = "zombie.ui.ScreenFader";
    static final StringBuilder out = new StringBuilder();
    static sun.misc.Unsafe unsafe;
    static Class<?> cls;
    static Object state;

    // what the stand-ins answer
    static final Map<String, Boolean> flags = new LinkedHashMap<>();
    static String fail = "", gameMode;
    static long clock, clockStep;
    static int updatesToId, busy, current;
    static final IsoPlayer[] allocated = new IsoPlayer[4];
    static final Map<Integer, IsoChunk> chunks = new HashMap<>();
    static final Map<String, IsoChunk> grid = new HashMap<>();

    // statics read by the class
    public static IsoPlayer[] players = new IsoPlayer[4];
    public static int numPlayers, chunkGridWidth, port = 16261;
    public static String ip = "127.0.0.1";
    public static IsoChunkMap[] chunkMaps = new IsoChunkMap[0];

    static void log(String s) { out.append(s).append('\n'); }

    static <T extends Throwable> void sneaky(Throwable t) throws T { throw (T) t; }

    public static void call(String member) {
        log(member);
        if (member.equals("network.GameClient.update") && --updatesToId <= 0 && players[current] != null) {
            players[current].onlineId = 7;
        }
        int eq = member.indexOf('=');
        if (eq > 0 && member.indexOf('(') < 0) {
            String value = member.substring(eq + 1);
            if (value.equals("true") || value.equals("false")) flags.put(member.substring(0, eq), value.equals("true"));
        }
        if (fail.equals(member)) {
            // `catch (IOException)` needs one
            IngameProbe.<RuntimeException>sneaky(member.equals("ZomboidFileSystem.init")
                ? new java.io.IOException(member) : new RuntimeException(member));
        }
    }
    public static void call(boolean v, String name) { call(name + "(" + v + ")"); }
    public static void call(int v, String name) { call(name + "(" + v + ")"); }
    public static void call(float v, String name) { call(name + "(" + v + ")"); }
    public static void call(double v, String name) { call(name + "(" + v + ")"); }
    public static void call(long v, String name) { call(name + "(" + v + ")"); }
    public static void call(String v, String name) { call(name + "(" + v + ")"); }
    public static void call(Object v, String name) { call(name + "(" + (v instanceof String s ? s : "_") + ")"); }
    public static void set(boolean v, String name) { call(name + "=" + v); }
    public static void set(int v, String name) {
        if (name.equals("characters.IsoPlayer.numPlayers")) numPlayers = v;
        call(name + "=" + v);
    }
    public static void set(float v, String name) { call(name + "=" + v); }
    public static void set(double v, String name) { call(name + "=" + v); }
    public static void set(long v, String name) { call(name + "=" + v); }
    public static void set(Object v, String name) { call(name + "=" + (v == null ? "null" : "_")); }
    public static void set(String v, String name) { call(name + "=" + v); }
    public static boolean flag(String name) {
        if (name.equals("iso.WorldStreamer.isBusy")) return busy-- > 0;
        return flags.getOrDefault(name, false);
    }
    public static Object make(String name) throws Exception {
        call("new " + name);
        return unsafe.allocateInstance(Class.forName("zombie." + name));
    }

    // players
    static int index(Object p) {
        for (int i = 0; i < 4; i++) if (p != null && players[i] == p) return i;
        return -1;
    }
    public static IsoPlayer player() { return players[current]; }
    public static zombie.inventory.ItemContainer inventory(IsoPlayer p) { return null; }
    public static void setPlayer(IsoPlayer p) {
        int i = index(p);
        if (i < 0) { call("characters.IsoPlayer.setInstance(_)"); return; }
        current = i;
        log("setInstance " + i);
    }
    public static boolean camera(IsoGameCharacter c) { log("camera " + index(c)); return true; }
    public static void startFrame(Core c, int n, boolean clear) { log("StartFrame " + n + " " + clear); }
    public static boolean startFrameUi(Core c) { log("StartFrameUI"); return true; }
    public static void dirty(IsoGameCharacter p, boolean v) { call("players[" + index(p) + "].dirtyRecalcGridStack=" + v); }
    // enter and exit
    public static String getGameMode(Core c) { return gameMode; }
    public static UdpConnection connection() throws Exception {
        return flag("network.GameClient.connection") ? (UdpConnection) unsafe.allocateInstance(UdpConnection.class) : null;
    }
    public static void richPresence(String status, String connect) { log("richPresence [" + status + "] [" + connect + "]"); }
    public static zombie.ui.FPSGraph fpsGraph() throws Exception {
        return flag("ui.FPSGraph.instance") ? (zombie.ui.FPSGraph) unsafe.allocateInstance(zombie.ui.FPSGraph.class) : null;
    }
    public static IsoChunk getChunk(IsoChunkMap map, int x, int y) {
        for (int i = 0; i < chunkMaps.length; i++) if (chunkMaps[i] == map) return grid.get(i + " " + x + " " + y);
        throw new AssertionError("unknown chunk map");
    }
    static int chunkId(IsoChunk c) { return chunks.entrySet().stream().filter(e -> e.getValue() == c).findFirst().get().getKey(); }
    public static void removeFromWorld(IsoChunk c) { call("iso.IsoChunk.removeFromWorld " + chunkId(c)); }
    public static void doReuseGridsquares(IsoChunk c) { call("iso.IsoChunk.doReuseGridsquares " + chunkId(c)); }
    public static java.util.HashSet<String> nullTextures() {
        call("core.textures.Texture.nullTextures.clear");
        return new java.util.HashSet<>();
    }
    public static int fmodUpdate() { call("fmod.javafmod.FMOD_System_Update"); return 0; }
    public static void logException(Throwable e) { log("exception " + e.getMessage()); }
    public static long now() { return clock; }
    public static void sleep(long ms) { log("sleep " + ms); clock += Math.max(ms, clockStep); }
    public static int screenWidth(Core c) { return 1280; }
    public static int screenHeight(Core c) { return 720; }
    public static void renderi(SpriteRenderer s, Texture t, int x, int y, int w, int h, float r, float g, float b, float a,
            java.util.function.Consumer<TextureDraw> m) {
        log("renderi " + (t == null ? "null" : "tex") + " " + x + " " + y + " " + w + " " + h + " " + r + " " + g + " " + b + " " + a);
    }

    static final Map<String, String> REDIRECT = new HashMap<>();
    static {
        String[] pairs = {
            "characters/IsoPlayer.getInstance", "player", "characters/IsoPlayer.getInventory", "inventory",
            "characters/IsoPlayer.setInstance", "setPlayer", "iso/IsoCamera.setCameraCharacter", "camera",
            "core/Core.StartFrame", "startFrame", "core/Core.StartFrameUI", "startFrameUi",
            "core/Core.getGameMode", "getGameMode", "core/znet/SteamFriends.UpdateRichPresenceConnectionInfo", "richPresence",
            "iso/IsoChunkMap.getChunk", "getChunk", "iso/IsoChunk.removeFromWorld", "removeFromWorld",
            "iso/IsoChunk.doReuseGridsquares", "doReuseGridsquares", "core/logger/ExceptionLogger.logException", "logException",
            "core/Core.getScreenWidth", "screenWidth", "core/Core.getScreenHeight", "screenHeight",
            "core/SpriteRenderer.renderi", "renderi"};
        for (int i = 0; i < pairs.length; i += 2) REDIRECT.put("zombie/" + pairs[i], pairs[i + 1]);
        REDIRECT.put("fmod/javafmod.FMOD_System_Update", "fmodUpdate");
        REDIRECT.put("java/lang/System.currentTimeMillis", "now");
        REDIRECT.put("java/lang/Thread.sleep", "sleep");
    }
    /** static reads answered by this class's fields */
    static final Map<String, String> STATIC_FIELDS = Map.of("zombie/characters/IsoPlayer.players", "players",
        "zombie/characters/IsoPlayer.numPlayers", "numPlayers", "zombie/iso/IsoChunkMap.chunkGridWidth", "chunkGridWidth",
        "zombie/network/GameClient.ip", "ip", "zombie/network/GameClient.port", "port");
    /** static reads answered by a method */
    static final Map<String, String> STATIC_METHODS = Map.of("zombie/network/GameClient.connection", "connection",
        "zombie/ui/FPSGraph.instance", "fpsGraph", "zombie/core/textures/Texture.nullTextures", "nullTextures");
    /** static objects the class only calls through: read as null */
    static final Set<String> NULL_STATICS = Set.of("zombie/iso/IsoCamera.frameState");
    /** fields read through those nulls: the null stays */
    static final Set<String> SKIPPED_FIELDS = Set.of("zombie/iso/IsoWorld.currentCell", "zombie/core/Core.offscreenBuffer");

    static final ClassDesc PROBE = ClassDesc.of("IngameProbe");

    static boolean own(String owner) {
        return owner.startsWith("zombie/gameStates/IngameState") || owner.startsWith("zombie/gameStates/GameState")
            || owner.startsWith("zombie/ui/ScreenFader");
    }
    static boolean game(String owner) {
        return owner.startsWith("zombie/") && !own(owner) || owner.startsWith("fmod/") || owner.startsWith("org/lwjglx/");
    }
    static String label(String owner, String member) {
        return (owner.startsWith("zombie/") ? owner.substring(7) : owner).replace('/', '.') + "." + member;
    }
    /** what the verifier calls the type of a primitive or reference argument */
    static ClassDesc passed(ClassDesc d) {
        if (d.isPrimitive()) {
            String s = d.descriptorString();
            return s.equals("B") || s.equals("S") || s.equals("C") ? ConstantDescs.CD_int : d;
        }
        return d.descriptorString().equals("Ljava/lang/String;") ? ConstantDescs.CD_String : ConstantDescs.CD_Object;
    }
    static void pop(CodeBuilder cb, ClassDesc d) {
        if (TypeKind.from(d).slotSize() == 2) cb.pop2(); else cb.pop();
    }

    static boolean invoke(CodeBuilder cb, InvokeInstruction ii) {
        String owner = ii.owner().asInternalName(), name = ii.name().stringValue(), key = owner + "." + name;
        MethodTypeDesc t = ii.typeSymbol();
        boolean receiver = ii.opcode() != Opcode.INVOKESTATIC;
        String to = REDIRECT.get(key);
        if (to != null) {
            if (receiver) t = t.insertParameterTypes(0, ii.owner().asSymbol());
            cb.invokestatic(PROBE, to, t);
            return true;
        }
        if (!game(owner)) return false;
        String ret = t.returnType().descriptorString();
        List<ClassDesc> args = t.parameterList();
        if (ret.equals("V") && args.size() <= 1) {
            if (args.isEmpty()) {
                if (receiver) cb.pop();
                cb.ldc(label(owner, name));
                cb.invokestatic(PROBE, "call", MethodTypeDesc.of(ConstantDescs.CD_void, ConstantDescs.CD_String));
                return true;
            }
            ClassDesc a = passed(args.get(0));
            if (receiver) {
                if (TypeKind.from(a).slotSize() == 2) { cb.dup2_x1(); cb.pop2(); cb.pop(); }
                else { cb.swap(); cb.pop(); }
            }
            cb.ldc(label(owner, name));
            cb.invokestatic(PROBE, "call", MethodTypeDesc.of(ConstantDescs.CD_void, a, ConstantDescs.CD_String));
            return true;
        }
        if (ret.equals("Z") && args.size() <= 1) {
            for (ClassDesc a : args) pop(cb, a);
            if (receiver) cb.pop();
            cb.ldc(label(owner, name));
            cb.invokestatic(PROBE, "flag", MethodTypeDesc.of(ConstantDescs.CD_boolean, ConstantDescs.CD_String));
            return true;
        }
        if (!receiver && args.isEmpty() && name.equals("getInstance")) {
            cb.aconst_null();
            return true;
        }
        return false;
    }

    static boolean field(CodeBuilder cb, FieldInstruction fi) {
        String owner = fi.owner().asInternalName(), name = fi.name().stringValue(), key = owner + "." + name;
        ClassDesc type = fi.typeSymbol();
        if (key.equals("zombie/characters/IsoPlayer.dirtyRecalcGridStack")) {
            cb.invokestatic(PROBE, "dirty", MethodTypeDesc.of(ConstantDescs.CD_void,
                ClassDesc.of("zombie.characters.IsoGameCharacter"), type));
            return true;
        }
        if (!game(owner)) return false;
        if (fi.opcode() == Opcode.GETFIELD) {
            if (key.equals("zombie/iso/IsoCell.chunkMap")) {
                cb.pop();
                cb.getstatic(PROBE, "chunkMaps", type);
                return true;
            }
            return SKIPPED_FIELDS.contains(key);
        }
        if (fi.opcode() == Opcode.PUTFIELD) {
            // a write through a null singleton
            cb.ldc(label(owner, name));
            cb.invokestatic(PROBE, "set", MethodTypeDesc.of(ConstantDescs.CD_void, passed(type), ConstantDescs.CD_String));
            cb.pop();
            return true;
        }
        boolean instance = name.equals("instance") || name.equals("INSTANCE") || name.equals("Instance");
        if (fi.opcode() == Opcode.PUTSTATIC) {
            if (instance) cb.pop();
            else {
                cb.ldc(label(owner, name));
                cb.invokestatic(PROBE, "set", MethodTypeDesc.of(ConstantDescs.CD_void, passed(type), ConstantDescs.CD_String));
            }
            return true;
        }
        if (STATIC_FIELDS.containsKey(key)) cb.getstatic(PROBE, STATIC_FIELDS.get(key), type);
        else if (STATIC_METHODS.containsKey(key)) cb.invokestatic(PROBE, STATIC_METHODS.get(key), MethodTypeDesc.of(type));
        else if (type.descriptorString().equals("Z")) {
            cb.ldc(label(owner, name));
            cb.invokestatic(PROBE, "flag", MethodTypeDesc.of(ConstantDescs.CD_boolean, ConstantDescs.CD_String));
        } else if (instance || NULL_STATICS.contains(key)) cb.aconst_null();
        else return false;
        return true;
    }

    static byte[] redirected(byte[] bytes) {
        ClassFile cf = ClassFile.of();
        boolean[] dropDup = {false};
        return cf.transformClass(cf.parse(bytes), ClassTransform.transformingMethods(
            MethodTransform.transformingCode((cb, ce) -> {
                // `new X; dup; invokespecial <init>()` of a game class becomes one call to `make`
                if (ce instanceof NewObjectInstruction n && game(n.className().asInternalName())) {
                    dropDup[0] = true;
                    return;
                }
                if (dropDup[0] && ce instanceof StackInstruction s && s.opcode() == Opcode.DUP) {
                    dropDup[0] = false;
                    return;
                }
                if (ce instanceof InvokeInstruction ii && ii.name().stringValue().equals("<init>")) {
                    String owner = ii.owner().asInternalName();
                    if (game(owner)) {
                        for (int i = ii.typeSymbol().parameterCount() - 1; i >= 0; i--) pop(cb, ii.typeSymbol().parameterType(i));
                        cb.ldc(label(owner, "").replaceAll("\\.$", ""));
                        cb.invokestatic(PROBE, "make", MethodTypeDesc.of(ConstantDescs.CD_Object, ConstantDescs.CD_String));
                        cb.checkcast(ii.owner().asSymbol());
                        return;
                    }
                } else if (ce instanceof InvokeInstruction ii && invoke(cb, ii)) return;
                if (ce instanceof FieldInstruction fi && field(cb, fi)) return;
                cb.with(ce);
            })));
    }

    static Class<?> load() throws Exception {
        ClassLoader loader = new ClassLoader(IngameProbe.class.getClassLoader()) {
            @Override
            protected Class<?> loadClass(String name, boolean resolve) throws ClassNotFoundException {
                String outer = name.split("\\$")[0];
                if (!outer.equals(STATE) && !outer.equals(FADER)) return super.loadClass(name, resolve);
                Class<?> done = findLoadedClass(name);
                if (done != null) return done;
                try (InputStream in = getParent().getResourceAsStream(name.replace('.', '/') + ".class")) {
                    byte[] code = redirected(in.readAllBytes());
                    return defineClass(name, code, 0, code.length);
                } catch (java.io.IOException e) {
                    throw new ClassNotFoundException(name, e);
                }
            }
        };
        return loader.loadClass(STATE);
    }

    static Field f(String name) throws Exception {
        Field x = cls.getDeclaredField(name);
        x.setAccessible(true);
        return x;
    }
    static Object run(String name) throws Throwable {
        Method m = cls.getDeclaredMethod(name);
        m.setAccessible(true);
        try {
            return m.invoke(state);
        } catch (java.lang.reflect.InvocationTargetException e) {
            log("threw " + e.getCause().getMessage());
            if (!fail.equals(e.getCause().getMessage())) throw e.getCause();
            return null;
        }
    }

    static void fields() throws Exception {
        StringBuilder s = new StringBuilder("=");
        for (String n : new String[]{"waitMul", "numberTicks", "paused", "saveDelay", "redirectState",
                "didServerDisconnectState", "fpsKeyDown", "tickCount", "showAnimationViewer", "showAttachmentEditor",
                "showChunkDebugger", "showSpriteModelEditor", "showTileGeometryEditor", "showGlobalObjectDebugger",
                "showVehicleEditor", "showWorldMapEditor", "showSeamEditor", "loading"}) {
            Object v = f(n).get(state);
            s.append(' ').append(n.equals("redirectState") && v != null ? v.getClass().getName() : v);
        }
        log(s.toString());
    }

    static void reset() throws Throwable {
        flags.clear();
        fail = "";
        gameMode = "Apocalypse";
        clock = 1000;
        clockStep = 0;
        updatesToId = busy = current = 0;
        chunks.clear();
        grid.clear();
        chunkMaps = new IsoChunkMap[]{(IsoChunkMap) unsafe.allocateInstance(IsoChunkMap.class)};
        chunkGridWidth = 0;
        numPlayers = 1;
        for (int i = 0; i < 4; i++) players[i] = null;
        f("waitMul").set(null, 20);
        f("loading").set(null, false);
        state = cls.getConstructor().newInstance();
    }

    public static void main(String[] a) throws Throwable {
        java.io.PrintStream stdout = System.out;
        Field uf = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        uf.setAccessible(true);
        unsafe = (sun.misc.Unsafe) uf.get(null);
        cls = load();
        for (int i = 0; i < 4; i++) {
            allocated[i] = (IsoPlayer) unsafe.allocateInstance(IsoPlayer.class);
        }
        for (String line : Files.readAllLines(Path.of(a[0]), StandardCharsets.UTF_8)) {
            if (line.isEmpty() || line.startsWith("#")) continue;
            String[] w = line.split(" ", 2);
            String arg = w.length > 1 ? w[1] : "";
            String[] n = arg.split(" ");
            log("> " + line);
            switch (w[0]) {
                case "reset" -> reset();
                case "flag" -> flags.put(n[0], Boolean.parseBoolean(n[1]));
                case "fail" -> fail = arg;
                case "gameMode" -> gameMode = arg;
                case "clockStep" -> clockStep = Long.parseLong(arg);
                case "idAfter" -> updatesToId = Integer.parseInt(arg);
                case "busy" -> busy = Integer.parseInt(arg);
                case "numPlayers" -> numPlayers = Integer.parseInt(arg);
                case "player" -> {
                    int i = Integer.parseInt(arg);
                    allocated[i].onlineId = -1;
                    players[i] = allocated[i];
                }
                case "chunkMaps" -> {
                    chunkMaps = new IsoChunkMap[Integer.parseInt(n[0])];
                    chunkGridWidth = Integer.parseInt(n[1]);
                    for (int i = 0; i < chunkMaps.length; i++) {
                        chunkMaps[i] = (IsoChunkMap) unsafe.allocateInstance(IsoChunkMap.class);
                    }
                }
                // chunk <map> <x> <y> <id> <ref maps, comma separated or ->
                case "chunk" -> {
                    IsoChunk c = chunks.get(Integer.parseInt(n[3]));
                    if (c == null) {
                        c = (IsoChunk) unsafe.allocateInstance(IsoChunk.class);
                        ArrayList<IsoChunkMap> refs = new ArrayList<>();
                        if (!n[4].equals("-")) for (String r : n[4].split(",")) refs.add(chunkMaps[Integer.parseInt(r)]);
                        Field x = IsoChunk.class.getDeclaredField("refs");
                        unsafe.putObject(c, unsafe.objectFieldOffset(x), refs);
                        chunks.put(Integer.parseInt(n[3]), c);
                    }
                    grid.put(n[0] + " " + n[1] + " " + n[2], c);
                }
                case "enter", "exit", "yield", "reenter" -> run(w[0]);
                case "focusGained" -> run("onDisplayFocusGained");
                case "focusLost" -> run("onDisplayFocusLost");
                case "redirect" -> log("redirect " + run("redirectState").getClass().getName());
                default -> throw new AssertionError(line);
            }
            fields();
        }
        stdout.print(out);
        stdout.flush();
        System.exit(0);
    }
}
