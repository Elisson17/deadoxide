import java.io.File;
import java.io.InputStream;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassTransform;
import java.lang.classfile.MethodTransform;
import java.lang.classfile.Opcode;
import java.lang.classfile.instruction.FieldInstruction;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.constant.ClassDesc;
import java.lang.constant.MethodTypeDesc;
import java.lang.reflect.Field;
import java.lang.reflect.Proxy;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import se.krka.kahlua.vm.KahluaThread;
import zombie.BaseAmbientStreamManager;
import zombie.BaseSoundManager;
import zombie.ChunkMapFilenames;
import zombie.GameWindow;
import zombie.SandboxOptions;
import zombie.characters.IsoGameCharacter;
import zombie.characters.IsoPlayer;
import zombie.config.StringConfigOption;
import zombie.core.Core;
import zombie.core.SpriteRenderer;
import zombie.core.skinnedmodel.ModelManager;
import zombie.core.skinnedmodel.population.OutfitManager;
import zombie.core.skinnedmodel.runtime.RuntimeAnimationScript;
import zombie.core.textures.Texture;
import zombie.core.textures.TextureDraw;
import zombie.debug.DebugType;
import zombie.fileSystem.FileSystem;
import zombie.gameStates.GameState;
import zombie.input.GameKeyboard;
import zombie.input.JoypadManager;
import zombie.iso.IsoGridSquare;
import zombie.iso.IsoWorld;
import zombie.iso.WorldStreamer;
import zombie.iso.areas.SafeHouse;
import zombie.modding.ActiveMods;
import zombie.modding.ActiveModsFile;
import zombie.network.GameClient;
import zombie.network.GameServer;
import zombie.network.ServerOptions;
import zombie.scripting.ScriptManager;
import zombie.ui.SpeedControls;
import zombie.ui.TextManager;
import zombie.ui.UIFont;

/** Oracle probe (tools/oracle.sh gameloading): the ORIGINAL zombie.gameStates.GameLoadingState over
 * tests/gameloading_cases.txt. The class and ScreenFader run from their own bytecode, loaded once more in a child class
 * loader with every call out of them redirected here (java.lang.classfile) and the singletons they only call through
 * read as null; the loading thread is made but not started. GameClient's, GameServer's, Core's, GameWindow's and
 * GameKeyboard's static fields are the real ones; UIManager's suspend, useUiFbo and UI are stand-ins. Prints every
 * outgoing call, and after each command the state's fields and the statics. */
public class GameLoadingProbe {
    static final String STATE = "zombie.gameStates.GameLoadingState";
    static final String FADER = "zombie.ui.ScreenFader";
    static StringBuilder out = new StringBuilder();
    static sun.misc.Unsafe unsafe;
    static Class<?> cls;
    static GameState state;

    // what the stand-ins answer
    static final Map<String, Boolean> flag = new LinkedHashMap<>();
    static long clock;
    static int updatesToId, newId, options, asleep = -1;
    static List<String> uiKeys = new ArrayList<>();
    static String world = "w", fail = "";
    static Path dir;
    static IsoPlayer player;

    // UIManager's statics
    public static boolean suspend, useUiFbo;
    public static ArrayList<Object> ui = new ArrayList<>();
    public static IsoPlayer[] players = new IsoPlayer[4];
    public static KahluaThread thread;

    static boolean is(String name) { return flag.getOrDefault(name, false); }
    static void log(String s) { out.append(s.replace(dir.toString(), "<dir>")).append('\n'); }
    static void maybeFail(String what) { if (fail.equals(what)) throw new RuntimeException(what); }

    // Core
    public static Core core() { return null; }
    public static void startFrame(Core c) { log("StartFrame"); }
    public static void endFrame(Core c) { log("EndFrame"); }
    public static boolean startFrameUi(Core c) { log("StartFrameUI"); return true; }
    public static void endFrameUi(Core c) { log("EndFrameUI"); }
    public static int screenWidth(Core c) { return 1280; }
    public static int screenHeight(Core c) { return 720; }
    public static void initFbos(Core c) { log("initFBOs"); }
    public static void initShaders(Core c) { log("initShaders"); }
    public static void setInitialSize() { log("setInitialSize"); }
    public static void setGameMode(Core c, String mode) { log("setGameMode " + mode); Core.gameMode = mode; }
    public static String getGameMode(Core c) { return Core.gameMode; }
    public static boolean isNoSave(Core c) { return is("noSave"); }
    public static boolean isLastStand() { return is("lastStand"); }
    // GameClient, network
    public static void clientInit(GameClient c) { log("client.init"); }
    public static void clientUpdate(GameClient c) {
        log("client.update");
        if (--updatesToId <= 0) GameClient.instance.id = (byte) newId;
    }
    public static void sendLoginQueueDone(GameClient c, long ms) { log("sendLoginQueueDone " + ms); }
    public static void shutdown(GameClient c) { log("client.Shutdown"); }
    public static void steamShutdown() { log("steam.shutdown"); }
    public static void networkAiInit() { log("NetworkAIParams.Init"); }
    public static int udpPort(ServerOptions.IntegerServerOption o) { return 16261; }
    public static boolean trepass(ServerOptions.BooleanServerOption o) { return is("trepass"); }
    public static void suppress(boolean b) { log("suppressLuaCallbacks " + b); }
    // files and world
    public static String saveDir(zombie.ZomboidFileSystem f) { return dir.resolve(is("saveMissing") ? "none" : "save").toString(); }
    public static File fileInSave(zombie.ZomboidFileSystem f, String name) { return dir.resolve("save").resolve(name).toFile(); }
    public static String fileNameInSave(zombie.ZomboidFileSystem f, String name) { return dir.resolve("save").resolve(name).toString(); }
    public static String cacheDir(zombie.ZomboidFileSystem f) { return dir.resolve(is("cacheMissing") ? "none" : "cache").toString(); }
    public static void ensureSubdirectories(String d) { log("ensureSubdirectoriesExist " + d); }
    public static String getWorld(IsoWorld w) { return world; }
    public static void deleteSave(String name) { log("deleteSave " + name); }
    public static void createWorld(String name) { log("createWorld " + name); }
    public static void imagesReset() { log("WorldMapImages.Reset"); maybeFail("images"); }
    public static void visitedReset() { log("WorldMapVisited.Reset"); maybeFail("visited"); }
    public static void videos() { log("releaseAllVideoTextures"); maybeFail("videos"); }
    public static void filenamesClear(ChunkMapFilenames c) { log("ChunkMapFilenames.clear"); }
    public static void loadDirBase(String d) { log("LoadDirBase " + d); maybeFail("lua"); }
    public static void finishChecksum() { log("finishChecksum"); maybeFail("checksum"); }
    public static void loadedAfterLua(ScriptManager s) { log("LoadedAfterLua"); }
    public static zombie.iso.sprite.SkyBox skyBox() { log("SkyBox"); return null; }
    public static zombie.iso.IsoPuddles puddles() { log("IsoPuddles"); return null; }
    public static zombie.iso.IsoWater water() { log("IsoWater"); return null; }
    public static void calcChunkWidth() { log("CalcChunkWidth"); }
    public static void losInit(int w, int h) { log("LosUtil.init " + w + " " + h); }
    public static void setIsNewGame(boolean b) { log("setIsNewGame " + b); }
    public static boolean loadingClothing(OutfitManager m) { return is("clothing"); }
    public static void debugOutfits(OutfitManager m) { log("debugOutfits"); }
    public static boolean loadingAnimations(ModelManager m) { return is("animations"); }
    public static ArrayList<RuntimeAnimationScript> runtimeScripts(ScriptManager s) {
        log("runtimeAnimationScripts.exec");
        return new ArrayList<>();
    }
    public static boolean streamerBusy(WorldStreamer w) { return is("busy"); }
    public static boolean hasWork(FileSystem f) { return is("fsWork"); }
    // input, sound, time, process
    public static boolean mouseDown(int b) { return is("mouse") && b == 0; }
    public static boolean keyDownRaw(int k) { return is("esc") && k == 1; }
    public static boolean aPressed(JoypadManager.Joypad p) { return is("pad"); }
    public static void purge(BaseSoundManager s) { log("sound.Purge"); }
    public static void music(BaseSoundManager s, String name) { log("music " + name); }
    public static void stopMusic(BaseSoundManager s, String name) { log("stopMusic " + name); }
    public static long uiSound(BaseSoundManager s, String name) { log("uiSound " + name); return 0; }
    public static void ambientInit(BaseAmbientStreamManager a) { log("ambient.init"); }
    public static long now() { return clock; }
    public static void sleep(long ms) { log("sleep " + ms); clock += ms; }
    public static void exit(int code) { log("System.exit " + code); }
    public static void start(Thread t) { log("start " + t.getName()); }
    // text
    public static String getText(String key, Object[] args) {
        return "T:" + key + (args.length == 0 ? "" : java.util.Arrays.toString(args));
    }
    public static Map<String, String> getUi() {
        Map<String, String> m = new LinkedHashMap<>();
        for (String k : uiKeys) m.put(k, k);
        return m;
    }
    public static int measure(TextManager t, UIFont f, String s) { return s.length() * 7; }
    public static void loadingText(String s) { log("DoLoadingText " + s); }
    // log, Lua, UI
    public static void debugLog(String s) { log("log " + s); }
    public static void detailed(DebugType t, String s) { log("detailed " + s); }
    public static void logException(Throwable e) { log("exception " + (e instanceof java.io.IOException ? "io" : e.getMessage())); }
    public static void runQueued() { log("RunQueuedEvents"); }
    public static void event(String name) { log("event " + name); }
    public static void event(String name, Object a, Object b) { log("event " + name + " " + a); }
    public static void eventReset() { log("LuaEventManager.Reset"); }
    public static void luaCall(String f, Object a) { log("lua " + f); }
    public static void uiClear(ArrayList<?> l) { log("UI.clear"); }
    public static void uiInit() { log("UIManager.init"); }
    public static void fadeBeforeUi(int p, boolean b) { log("setFadeBeforeUI " + p + " " + b); }
    public static void fadeOut(double p, double s) { log("FadeOut " + p + " " + s); }
    public static void fadeTime(double p, double t) { log("setFadeTime " + p + " " + t); }
    public static SpeedControls speedControls() { return null; }
    public static void gameSpeed(SpeedControls s, int v) { log("SetCurrentGameSpeed " + v); }
    public static void renderi(SpriteRenderer s, Texture t, int x, int y, int w, int h, float r, float g, float b, float a,
            java.util.function.Consumer<TextureDraw> m) {
        log("renderi " + t + " " + x + " " + y + " " + w + " " + h + " " + r + " " + g + " " + b + " " + a);
    }
    // player
    public static IsoPlayer getPlayer() { return player; }
    public static void setPlayer(IsoPlayer p) { log("clear player"); player = p; }
    public static void follow(IsoGameCharacter c) { log("camera " + (c != null)); }
    public static IsoGridSquare square(IsoPlayer p) { return null; }
    public static SafeHouse safehouse(IsoGridSquare s, String user, boolean b) {
        log("isSafeHouse " + user + " " + b);
        return is("safehouse") ? safeHouse : null;
    }
    static SafeHouse safeHouse;
    public static int safeX(SafeHouse s) { return 100; }
    public static int safeY(SafeHouse s) { return 200; }
    public static float setX(IsoPlayer p, float x) { log("setX " + x); return x; }
    public static float setY(IsoPlayer p, float y) { log("setY " + y); return y; }
    public static boolean isAsleep(IsoPlayer p) { return asleep >= 0; }
    public static int index(IsoPlayer p) { return asleep; }
    // mods and sandbox
    public static ActiveMods byId(String id) { return null; }
    public static void missingMods(ActiveMods m) { log("checkMissingMods"); }
    public static void missingMaps(ActiveMods m) { log("checkMissingMaps"); }
    public static void loadedMods(ActiveMods m) { log("setLoadedMods"); }
    public static boolean writeMods(ActiveModsFile f, String path, ActiveMods m) { log("write " + path); return true; }
    public static SandboxOptions sandbox() { return null; }
    public static int numOptions(SandboxOptions s) { return options; }
    public static SandboxOptions.SandboxOption option(SandboxOptions s, int i) {
        return (SandboxOptions.SandboxOption) Proxy.newProxyInstance(GameLoadingProbe.class.getClassLoader(),
            new Class<?>[]{SandboxOptions.SandboxOption.class}, (p, m, args) -> switch (m.getName()) {
                case "getShortName" -> "Opt" + i;
                case "asConfigOption" -> new StringConfigOption("o", "value" + i, 64);
                default -> throw new AssertionError(m.getName());
            });
    }

    static final Map<String, String> REDIRECT = new java.util.HashMap<>();
    static {
        String z = "zombie/";
        String[] pairs = {
            "core/Core.getInstance", "core", "core/Core.StartFrame", "startFrame", "core/Core.EndFrame", "endFrame",
            "core/Core.StartFrameUI", "startFrameUi", "core/Core.EndFrameUI", "endFrameUi",
            "core/Core.getScreenWidth", "screenWidth", "core/Core.getScreenHeight", "screenHeight",
            "core/Core.initFBOs", "initFbos", "core/Core.initShaders", "initShaders",
            "core/Core.setInitialSize", "setInitialSize", "core/Core.setGameMode", "setGameMode",
            "core/Core.getGameMode", "getGameMode", "core/Core.isNoSave", "isNoSave",
            "core/Core.isLastStand", "isLastStand",
            "network/GameClient.init", "clientInit", "network/GameClient.update", "clientUpdate",
            "network/GameClient.sendLoginQueueDone", "sendLoginQueueDone", "network/GameClient.Shutdown", "shutdown",
            "core/znet/SteamUtils.shutdown", "steamShutdown", "network/NetworkAIParams.Init", "networkAiInit",
            "network/ServerOptions$IntegerServerOption.getValue", "udpPort",
            "network/ServerOptions$BooleanServerOption.getValue", "trepass",
            "core/znet/ServerBrowser.setSuppressLuaCallbacks", "suppress",
            "ZomboidFileSystem.getCurrentSaveDir", "saveDir", "ZomboidFileSystem.getFileInCurrentSave", "fileInSave",
            "ZomboidFileSystem.getFileNameInCurrentSave", "fileNameInSave", "ZomboidFileSystem.getCacheDir", "cacheDir",
            "savefile/SavefileNaming.ensureSubdirectoriesExist", "ensureSubdirectories",
            "iso/IsoWorld.getWorld", "getWorld", "Lua/LuaManager$GlobalObject.deleteSave", "deleteSave",
            "Lua/LuaManager$GlobalObject.createWorld", "createWorld", "worldMap/WorldMapImages.Reset", "imagesReset",
            "worldMap/WorldMapVisited.Reset", "visitedReset", "Lua/LuaManager.releaseAllVideoTextures", "videos",
            "ChunkMapFilenames.clear", "filenamesClear", "Lua/LuaManager.LoadDirBase", "loadDirBase",
            "Lua/LuaManager.finishChecksum", "finishChecksum", "scripting/ScriptManager.LoadedAfterLua", "loadedAfterLua",
            "iso/sprite/SkyBox.getInstance", "skyBox", "iso/IsoPuddles.getInstance", "puddles",
            "iso/IsoWater.getInstance", "water", "iso/IsoChunkMap.CalcChunkWidth", "calcChunkWidth",
            "iso/LosUtil.init", "losInit", "world/WorldDictionary.setIsNewGame", "setIsNewGame",
            "core/skinnedmodel/population/OutfitManager.isLoadingClothingItems", "loadingClothing",
            "core/skinnedmodel/population/OutfitManager.debugOutfits", "debugOutfits",
            "core/skinnedmodel/ModelManager.isLoadingAnimations", "loadingAnimations",
            "scripting/ScriptManager.getAllRuntimeAnimationScripts", "runtimeScripts",
            "iso/WorldStreamer.isBusy", "streamerBusy", "fileSystem/FileSystem.hasWork", "hasWork",
            "input/Mouse.isButtonDown", "mouseDown", "input/GameKeyboard.isKeyDownRaw", "keyDownRaw",
            "input/JoypadManager$Joypad.isAPressed", "aPressed", "BaseSoundManager.Purge", "purge",
            "BaseSoundManager.setMusicState", "music", "BaseSoundManager.stopMusic", "stopMusic",
            "BaseSoundManager.playUISound", "uiSound", "BaseAmbientStreamManager.init", "ambientInit",
            "core/Translator.getText", "getText", "core/Translator.getUI", "getUi", "ui/TextManager.MeasureStringX", "measure",
            "GameWindow.DoLoadingText", "loadingText", "debug/DebugLog.log", "debugLog",
            "debug/DebugType.println", "detailed", "core/logger/ExceptionLogger.logException", "logException",
            "Lua/LuaEventManager.RunQueuedEvents", "runQueued", "Lua/LuaEventManager.triggerEvent", "event",
            "Lua/LuaEventManager.Reset", "eventReset", "Lua/LuaManager.call", "luaCall", "ui/UIManager.init", "uiInit",
            "ui/UIManager.setFadeBeforeUI", "fadeBeforeUi", "ui/UIManager.FadeOut", "fadeOut",
            "ui/UIManager.setFadeTime", "fadeTime", "ui/UIManager.getSpeedControls", "speedControls",
            "ui/SpeedControls.SetCurrentGameSpeed", "gameSpeed", "core/SpriteRenderer.renderi", "renderi",
            "characters/IsoPlayer.getInstance", "getPlayer", "characters/IsoPlayer.setInstance", "setPlayer",
            "iso/IsoCamera.SetCharacterToFollow", "follow", "characters/IsoPlayer.getCurrentSquare", "square",
            "iso/areas/SafeHouse.isSafeHouse", "safehouse", "iso/areas/SafeHouse.getX", "safeX",
            "iso/areas/SafeHouse.getY", "safeY", "characters/IsoPlayer.setX", "setX", "characters/IsoPlayer.setY", "setY",
            "characters/IsoPlayer.isAsleep", "isAsleep", "characters/IsoPlayer.getIndex", "index",
            "modding/ActiveMods.getById", "byId", "modding/ActiveMods.checkMissingMods", "missingMods",
            "modding/ActiveMods.checkMissingMaps", "missingMaps", "modding/ActiveMods.setLoadedMods", "loadedMods",
            "modding/ActiveModsFile.write", "writeMods", "Lua/LuaManager$GlobalObject.getSandboxOptions", "sandbox",
            "SandboxOptions.getNumOptions", "numOptions", "SandboxOptions.getOptionByIndex", "option"};
        for (int i = 0; i < pairs.length; i += 2) REDIRECT.put(z + pairs[i], pairs[i + 1]);
        REDIRECT.put("java/lang/System.currentTimeMillis", "now");
        REDIRECT.put("java/lang/System.exit", "exit");
        REDIRECT.put("java/lang/Thread.sleep", "sleep");
        REDIRECT.put("java/lang/Thread.start", "start");
        REDIRECT.put("java/util/ArrayList.clear", "uiClear");
    }

    /** singletons the class only calls methods on: read as null */
    static final List<String> NULL_STATICS = List.of("zombie/ChunkMapFilenames.instance", "zombie/scripting/ScriptManager.instance",
        "zombie/SoundManager.instance", "zombie/AmbientStreamManager.instance", "zombie/iso/IsoWorld.instance",
        "zombie/core/skinnedmodel/ModelManager.instance", "zombie/core/skinnedmodel/population/OutfitManager.instance",
        "zombie/iso/WorldStreamer.instance", "zombie/ui/TextManager.instance", "zombie/core/SpriteRenderer.instance",
        "zombie/GameWindow.fileSystem");
    /** statics replaced by this class's fields */
    static final Map<String, String> STATICS = Map.of(
        "zombie/ui/UIManager.suspend", "suspend", "zombie/ui/UIManager.useUiFbo", "useUiFbo", "zombie/ui/UIManager.UI", "ui",
        "zombie/characters/IsoPlayer.players", "players", "zombie/Lua/LuaManager.thread", "thread",
        "zombie/Lua/LuaManager.debugthread", "thread");

    static byte[] redirected(byte[] bytes) {
        ClassFile cf = ClassFile.of();
        ClassDesc probe = ClassDesc.of("GameLoadingProbe");
        return cf.transformClass(cf.parse(bytes), ClassTransform.transformingMethods(
            MethodTransform.transformingCode((cb, ce) -> {
                if (ce instanceof InvokeInstruction ii && !ii.name().stringValue().equals("<init>")) {
                    String to = REDIRECT.get(ii.owner().asInternalName() + "." + ii.name().stringValue());
                    if (to != null) {
                        MethodTypeDesc t = ii.typeSymbol();
                        if (ii.opcode() != Opcode.INVOKESTATIC) t = t.insertParameterTypes(0, ii.owner().asSymbol());
                        cb.invokestatic(probe, to, t);
                        return;
                    }
                }
                if (ce instanceof FieldInstruction fi) {
                    String key = fi.owner().asInternalName() + "." + fi.name().stringValue();
                    if (fi.opcode() == Opcode.GETSTATIC && NULL_STATICS.contains(key)) {
                        cb.aconst_null();
                        return;
                    }
                    String to = STATICS.get(key);
                    if (to != null) {
                        cb.fieldAccess(fi.opcode(), probe, to, fi.typeSymbol());
                        return;
                    }
                }
                cb.with(ce);
            })));
    }

    static Class<?> load() throws Exception {
        ClassLoader loader = new ClassLoader(GameLoadingProbe.class.getClassLoader()) {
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

    static Field f(Class<?> c, String name) throws Exception {
        Field x = c.getDeclaredField(name);
        x.setAccessible(true);
        return x;
    }
    static Object get(String name) throws Exception { return f(cls, name).get(state); }
    static void set(String name, Object v) throws Exception { f(cls, name).set(state, v); }

    static void fields() throws Exception {
        StringBuilder s = new StringBuilder("=");
        for (String n : new String[]{"newGame", "startTime", "worldVersionError", "unexpectedError", "gameLoadingString",
                "playerWrongIP", "showedUI", "showedClickToSkip", "playerCreated", "done", "convertingWorld",
                "convertingFileCount", "convertingFileMax", "waitForAssetLoadingToFinish1",
                "waitForAssetLoadingToFinish2", "time", "forceDone", "text", "width", "stage", "clickToSkipAlpha",
                "clickToSkipFadeIn", "progressFadeStartMs", "quickTipsList", "quickTipsListJoke"}) {
            // the tip lists are null until enter makes them; the port's start empty
            Object v = get(n);
            s.append(' ').append(v == null && n.startsWith("quickTips") ? "[]" : v);
        }
        Object fader = get("screenFader");
        s.append(" | ").append(fader.getClass().getMethod("getAlpha").invoke(fader))
            .append(' ').append(fader.getClass().getMethod("isFading").invoke(fader));
        s.append(" | ").append(GameWindow.loadedAsClient).append(' ').append(GameWindow.okToSaveOnExit)
            .append(' ').append(GameWindow.serverDisconnected).append(' ').append(Core.gameSaveWorld)
            .append(' ').append(Core.gameMode).append(' ').append(GameKeyboard.noEventsWhileLoading)
            .append(' ').append(suspend).append(' ').append(useUiFbo).append(' ').append(get("loader") != null);
        log(s.toString());
        Path ini = dir.resolve("cache").resolve("latestSave.ini");
        if (Files.exists(ini)) {
            log("latestSave.ini " + Files.readString(ini).replace("\r", "\\r").replace("\n", "\\n"));
            Files.delete(ini);
        }
    }

    static void reset() throws Exception {
        state = (GameState) cls.getConstructor().newInstance();
        Object fader = FADERS.getDeclaredConstructor().newInstance();
        Field stat = f(cls, "screenFader");
        unsafe.putObject(unsafe.staticFieldBase(stat), unsafe.staticFieldOffset(stat), fader);
        Object[][] statics = {{"newGame", true}, {"startTime", 0L}, {"worldVersionError", false}, {"unexpectedError", false},
            {"gameLoadingString", ""}, {"playerWrongIP", false}, {"showedUI", false}, {"showedClickToSkip", false},
            {"playerCreated", false}, {"done", false}, {"convertingWorld", false}, {"convertingFileCount", -1},
            {"convertingFileMax", -1}, {"loader", null}};
        for (Object[] v : statics) set((String) v[0], v[1]);
        flag.clear();
        clock = 1000;
        updatesToId = 0;
        newId = 0;
        options = 0;
        asleep = -1;
        uiKeys = new ArrayList<>();
        world = "w";
        fail = "";
        player = null;
        suspend = useUiFbo = false;
        GameClient.client = false;
        GameClient.username = "user";
        GameClient.instance.connected = false;
        GameClient.instance.id = -1;
        GameServer.server = false;
        Core.gameSaveWorld = "save";
        Core.gameMode = "Apocalypse";
        Core.tutorial = false;
        Core.debug = false;
        GameWindow.loadedAsClient = false;
        GameWindow.okToSaveOnExit = false;
        GameWindow.serverDisconnected = false;
        GameKeyboard.noEventsWhileLoading = false;
        Files.deleteIfExists(dir.resolve("save").resolve("map_ver.bin"));
    }

    static Class<?> FADERS;

    public static void main(String[] a) throws Throwable {
        java.io.PrintStream stdout = System.out;
        Field uf = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        uf.setAccessible(true);
        unsafe = (sun.misc.Unsafe) uf.get(null);
        zombie.core.random.RandStandard.INSTANCE.init(); // GameClient's ServerOptions draw
        dir = Files.createTempDirectory("pz-gameloading");
        Files.createDirectories(dir.resolve("save"));
        Files.createDirectories(dir.resolve("cache"));
        cls = load();
        FADERS = cls.getClassLoader().loadClass(FADER);
        thread = (KahluaThread) unsafe.allocateInstance(KahluaThread.class);
        GameWindow.activatedJoyPad = (JoypadManager.Joypad) unsafe.allocateInstance(JoypadManager.Joypad.class);
        safeHouse = (SafeHouse) unsafe.allocateInstance(SafeHouse.class);
        IsoPlayer somePlayer = (IsoPlayer) unsafe.allocateInstance(IsoPlayer.class);
        for (String line : Files.readAllLines(Path.of(a[0]), StandardCharsets.UTF_8)) {
            if (line.isEmpty() || line.startsWith("#")) continue;
            String[] w = line.split(" ");
            log("> " + line);
            switch (w[0]) {
                case "reset" -> reset();
                case "flag" -> flag.put(w[1], Boolean.parseBoolean(w[2]));
                case "client" -> GameClient.client = Boolean.parseBoolean(w[1]);
                case "connected" -> GameClient.instance.connected = Boolean.parseBoolean(w[1]);
                case "id" -> { updatesToId = Integer.parseInt(w[1]); newId = Integer.parseInt(w[2]); }
                case "server" -> GameServer.server = Boolean.parseBoolean(w[1]);
                case "tutorial" -> Core.tutorial = Boolean.parseBoolean(w[1]);
                case "debug" -> Core.debug = Boolean.parseBoolean(w[1]);
                case "saveName" -> Core.gameSaveWorld = w.length > 1 ? w[1] : "";
                case "gameMode" -> Core.gameMode = w[1];
                case "world" -> world = w[1];
                case "serverDisconnected" -> GameWindow.serverDisconnected = Boolean.parseBoolean(w[1]);
                case "useUiFbo" -> useUiFbo = Boolean.parseBoolean(w[1]);
                case "mapver" -> Files.write(dir.resolve("save").resolve("map_ver.bin"), new byte[0]);
                case "fail" -> fail = w[1];
                case "ui" -> uiKeys = List.of(w[1].split(","));
                case "options" -> options = Integer.parseInt(w[1]);
                case "asleep" -> asleep = Integer.parseInt(w[1]);
                case "player" -> player = somePlayer;
                case "clock" -> clock += Long.parseLong(w[1]);
                case "set" -> {
                    Field x = f(cls, w[1]);
                    if (x.getType() == boolean.class) set(w[1], Boolean.parseBoolean(w[2]));
                    else if (x.getType() == int.class) set(w[1], Integer.parseInt(w[2]));
                    else set(w[1], w[2]);
                }
                case "enter" -> state.enter();
                case "update" -> log("action " + state.update());
                case "exit" -> state.exit();
                case "sendDone" -> cls.getMethod("SendDone").invoke(null);
                case "done" -> cls.getMethod("Done").invoke(null);
                case "redirect" -> log("redirect " + state.redirectState().getClass().getName());
                default -> throw new AssertionError(line);
            }
            fields();
        }
        stdout.print(out);
        stdout.flush();
        System.exit(0);
    }
}
