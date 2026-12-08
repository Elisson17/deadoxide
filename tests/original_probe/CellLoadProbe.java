import java.io.File;
import java.io.InputStream;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassTransform;
import java.lang.classfile.MethodTransform;
import java.lang.classfile.Opcode;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;

/** Oracle probe (tools/oracle.sh cellload): the ORIGINAL zombie.iso.CellLoader.LoadCellBinaryChunk(IsoSpriteManager,
 * int, int) as IsoWorld.init calls it on a single-player Continue, then the World Streamer's jobs and the part of
 * IsoWorld.init that takes the loaded chunks (IsoChunk.loadGridSquare.copyTo, IsoChunkMap.setChunkDirect).
 * Real: `new IsoCell(256, 256)` (its four IsoChunkMaps), IsoChunkMap.setInitialPos / LoadChunk / setChunkDirect,
 * IsoMetaGrid.isValidChunk (the grid's bounds from the arguments), `new IsoChunk(cell)`, assignLoadID,
 * WorldStreamer.addJob, its private threadLoop (jobQueue → jobList, the ChunkComparator sort, the pick from the end),
 * DoChunk / DoChunkAlways, IsoChunk.loadGridSquare, ConnectMultitileObjects. Every other class is loaded child-first
 * from the jar with the same bytes. Redirected to the probe, and logged: the chunk's data load (IsoChunk.LoadChunk,
 * answering true; `disk` when the save has map/<wx>/<wy>.bin, as LoadOrCreate tests, else `new`),
 * VehiclesDB2.loadChunk, IsoChunk.loadInWorldStreamerThread, IsoChunk.setCache, IsoChunk.updateBuildings, the
 * OnPostMapLoad event; made no-ops: Thread.sleep, ChunkSaveWorker.Update, WorldReuserThread.run (a thread),
 * PlayerDB.isAvailable (false), VehiclesDB2.updateWorldStreamer. The streamer thread is modelled as polling once the
 * main thread has queued every job (it sleeps 140 ms while its list is empty).
 * Args: <save dir> <worldXa> <worldYa> <chunkGridWidth> <minX> <minY> <maxX> <maxY>: the player's square as
 * IsoWorld.init leaves IsoChunkMap.worldXa / worldYa (the chunk is PZMath.fastfloor(square / 8.0F), as init computes
 * IsoWorld.worldX / worldY), the chunk map width IsoChunkMap.CalcChunkWidth left, the meta grid's bounds in cells. */
public class CellLoadProbe {
    static final StringBuilder out = new StringBuilder();
    static File save;
    static ClassLoader game;

    static void log(String s) { out.append(s).append('\n'); }

    static Object get(Object o, String cls, String name) throws Exception {
        Field f = game.loadClass(cls).getDeclaredField(name);
        f.setAccessible(true);
        return f.get(o);
    }
    static void set(Object o, String cls, String name, Object v) throws Exception {
        Field f = game.loadClass(cls).getDeclaredField(name);
        f.setAccessible(true);
        f.set(o, v);
    }
    static Object call(Object o, String cls, String name, Class<?>[] types, Object... args) throws Exception {
        Method m = game.loadClass(cls).getDeclaredMethod(name, types);
        m.setAccessible(true);
        return m.invoke(o, args);
    }

    static String chunk(Object c) throws Exception {
        return get(c, "zombie.iso.IsoChunk", "wx") + " " + get(c, "zombie.iso.IsoChunk", "wy") + " "
            + get(c, "zombie.iso.IsoChunk", "loadId");
    }

    // the redirected calls (receiver first, as Object)
    public static boolean loadChunk(Object c, int wx, int wy, ByteBuffer b) throws Exception {
        boolean disk = new File(save, "map" + File.separator + wx + File.separator + wy + ".bin").exists();
        log("LoadChunk " + chunk(c) + " " + (disk ? "disk" : "new") + (b == null ? "" : " buffer"));
        return true;
    }
    public static void vehiclesLoadChunk(Object db, Object c) throws Exception { log("VehiclesDB2.loadChunk " + chunk(c)); }
    public static void loadInWorldStreamerThread(Object c) throws Exception { log("loadInWorldStreamerThread " + chunk(c)); }
    public static void setCache(Object c) throws Exception { log("setCache " + chunk(c)); }
    public static void updateBuildings(Object c) throws Exception { log("updateBuildings " + chunk(c)); }
    public static void triggerEvent(String name, Object a, Object b, Object c) { log("event " + name + " " + b + " " + c); }
    public static void sleep(long ms) { }
    public static void saveWorkerUpdate(Object w, Object c) { }
    public static void reuserRun(Object t) { }
    public static boolean playerDbAvailable() { return false; }
    public static void vehiclesUpdate(Object db) { }

    static final ClassDesc PROBE = ClassDesc.of("CellLoadProbe");
    static final ClassDesc OBJ = ConstantDescs.CD_Object;
    static final ClassDesc BB = ClassDesc.of("java.nio.ByteBuffer");
    static final Map<String, MethodTypeDesc[]> REDIRECTS = new TreeMap<>();
    static final Map<String, String> TO = new TreeMap<>();
    static void redirect(String key, String to, MethodTypeDesc t) { TO.put(key, to); REDIRECTS.put(key, new MethodTypeDesc[]{t}); }
    static {
        redirect("zombie/iso/IsoChunk.LoadChunk", "loadChunk", MethodTypeDesc.of(ConstantDescs.CD_boolean, OBJ, ConstantDescs.CD_int, ConstantDescs.CD_int, BB));
        redirect("zombie/vehicles/VehiclesDB2.loadChunk", "vehiclesLoadChunk", MethodTypeDesc.of(ConstantDescs.CD_void, OBJ, OBJ));
        redirect("zombie/iso/IsoChunk.loadInWorldStreamerThread", "loadInWorldStreamerThread", MethodTypeDesc.of(ConstantDescs.CD_void, OBJ));
        redirect("zombie/iso/IsoChunk.setCache", "setCache", MethodTypeDesc.of(ConstantDescs.CD_void, OBJ));
        redirect("zombie/iso/IsoChunk.updateBuildings", "updateBuildings", MethodTypeDesc.of(ConstantDescs.CD_void, OBJ));
        redirect("zombie/Lua/LuaEventManager.triggerEvent", "triggerEvent", MethodTypeDesc.of(ConstantDescs.CD_void, ConstantDescs.CD_String, OBJ, OBJ, OBJ));
        redirect("java/lang/Thread.sleep", "sleep", MethodTypeDesc.of(ConstantDescs.CD_void, ConstantDescs.CD_long));
        redirect("zombie/iso/ChunkSaveWorker.Update", "saveWorkerUpdate", MethodTypeDesc.of(ConstantDescs.CD_void, OBJ, OBJ));
        redirect("zombie/iso/WorldReuserThread.run", "reuserRun", MethodTypeDesc.of(ConstantDescs.CD_void, OBJ));
        redirect("zombie/savefile/PlayerDB.isAvailable", "playerDbAvailable", MethodTypeDesc.of(ConstantDescs.CD_boolean));
        redirect("zombie/vehicles/VehiclesDB2.updateWorldStreamer", "vehiclesUpdate", MethodTypeDesc.of(ConstantDescs.CD_void, OBJ));
    }
    static final Set<String> TRANSFORMED = Set.of("zombie.iso.CellLoader", "zombie.iso.IsoCell", "zombie.iso.IsoChunkMap",
        "zombie.iso.WorldStreamer");
    static final List<String> used = new ArrayList<>();

    static byte[] transform(byte[] bytes) {
        ClassFile cf = ClassFile.of();
        return cf.transformClass(cf.parse(bytes), ClassTransform.transformingMethods(MethodTransform.transformingCode((cb, ce) -> {
            if (ce instanceof InvokeInstruction ii) {
                String key = ii.owner().asInternalName() + "." + ii.name().stringValue();
                String to = TO.get(key);
                // overloads (LuaEventManager.triggerEvent): only the one with the redirect's arity
                int arity = ii.typeSymbol().parameterCount() + (ii.opcode() == Opcode.INVOKESTATIC ? 0 : 1);
                if (to != null && arity == REDIRECTS.get(key)[0].parameterCount()) {
                    cb.invokestatic(PROBE, to, REDIRECTS.get(key)[0]);
                    used.add(key);
                    return;
                }
            }
            cb.with(ce);
        })));
    }

    public static void main(String[] a) throws Throwable {
        System.out.print(run(a));
        System.out.flush();
        System.exit(0);
    }

    /** The probe's whole output for the arguments of main (ChunkLoadProbe takes the original's chunk order from it). */
    static String run(String[] a) throws Throwable {
        save = new File(a[0]);
        int xa = Integer.parseInt(a[1]), ya = Integer.parseInt(a[2]), width = Integer.parseInt(a[3]);
        int wx = (int) Math.floor(xa / 8.0F), wy = (int) Math.floor(ya / 8.0F);
        ClassLoader app = CellLoadProbe.class.getClassLoader();
        game = new ClassLoader(app) {
            @Override
            protected Class<?> loadClass(String name, boolean resolve) throws ClassNotFoundException {
                if (name.startsWith("java.") || name.startsWith("javax.") || name.startsWith("jdk.") || name.startsWith("sun.")
                        || name.equals("CellLoadProbe")) return super.loadClass(name, resolve);
                synchronized (getClassLoadingLock(name)) {
                    Class<?> done = findLoadedClass(name);
                    if (done != null) return done;
                    try (InputStream in = app.getResourceAsStream(name.replace('.', '/') + ".class")) {
                        if (in == null) return super.loadClass(name, resolve);
                        byte[] code = in.readAllBytes();
                        if (TRANSFORMED.contains(name)) code = transform(code);
                        return defineClass(name, code, 0, code.length);
                    } catch (java.io.IOException e) {
                        throw new ClassNotFoundException(name, e);
                    }
                }
            }
        };
        // GameClient's static init reaches ServerOptions, which draws from Rand (no draw of the load itself)
        Object rand = get(null, "zombie.core.random.RandStandard", "INSTANCE");
        call(rand, "zombie.core.random.RandStandard", "init", new Class<?>[0]);
        // IsoChunkMap.chunkGridWidth as IsoChunkMap.CalcChunkWidth left it
        set(null, "zombie.iso.IsoChunkMap", "chunkGridWidth", width);
        set(null, "zombie.iso.IsoChunkMap", "chunkWidthInTiles", width * 8);
        set(null, "zombie.iso.IsoChunkMap", "worldXa", xa);
        set(null, "zombie.iso.IsoChunkMap", "worldYa", ya);
        // IsoWorld.instance.metaGrid with the map's bounds (the only thing isValidChunk reads)
        Field uf = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        uf.setAccessible(true);
        sun.misc.Unsafe unsafe = (sun.misc.Unsafe) uf.get(null);
        Object world = unsafe.allocateInstance(game.loadClass("zombie.iso.IsoWorld"));
        Object grid = unsafe.allocateInstance(game.loadClass("zombie.iso.IsoMetaGrid"));
        String[] bounds = {"minX", "minY", "maxX", "maxY"};
        for (int i = 0; i < 4; i++) set(grid, "zombie.iso.IsoMetaGrid", bounds[i], Integer.parseInt(a[4 + i]));
        set(world, "zombie.iso.IsoWorld", "metaGrid", grid);
        set(null, "zombie.iso.IsoWorld", "instance", world);

        Class<?> spr = game.loadClass("zombie.iso.sprite.IsoSpriteManager");
        Object cell = call(null, "zombie.iso.CellLoader", "LoadCellBinaryChunk", new Class<?>[]{spr, int.class, int.class}, null, wx, wy);
        log("cell " + get(cell, "zombie.iso.IsoCell", "width") + " " + get(cell, "zombie.iso.IsoCell", "height")
            + " current=" + (get(world, "zombie.iso.IsoWorld", "currentCell") == cell)
            + " instance=" + (get(null, "zombie.iso.IsoCell", "instance") == cell)
            + " assumedPlayer=" + get(null, "zombie.characters.IsoPlayer", "assumedPlayer"));
        Object[] maps = (Object[]) get(cell, "zombie.iso.IsoCell", "chunkMap");
        String m = "zombie.iso.IsoChunkMap";
        for (Object cm : maps) {
            log("chunkMap " + get(cm, m, "playerId") + " ignore=" + get(cm, m, "ignore") + " world=" + get(cm, m, "worldX")
                + "," + get(cm, m, "worldY") + " tiles=" + get(cm, m, "xMinTiles") + "," + get(cm, m, "xMaxTiles") + ","
                + get(cm, m, "yMinTiles") + "," + get(cm, m, "yMaxTiles") + " swap=" + ((Object[]) get(cm, m, "chunksSwapA")).length);
        }

        // the World Streamer: threadLoop until it is not busy (single player: jobQueue and jobList empty)
        Object streamer = get(null, "zombie.iso.WorldStreamer", "instance");
        Class<?>[] none = new Class<?>[0];
        int loops = 0;
        while ((Boolean) call(streamer, "zombie.iso.WorldStreamer", "isBusy", none)) {
            call(streamer, "zombie.iso.WorldStreamer", "threadLoop", none);
            loops++;
        }
        log("streamer loops " + loops);

        // IsoWorld.init: IsoChunk.loadGridSquare.copyTo(loaded); chunkMap[0].setChunkDirect(chunk, false) for each
        ArrayList<Object> loaded = new ArrayList<>();
        Object queue = get(null, "zombie.iso.IsoChunk", "loadGridSquare");
        call(queue, "zombie.util.CappedConcurrentQueue", "copyTo", new Class<?>[]{java.util.Collection.class}, loaded);
        log("loadGridSquare " + loaded.size());
        for (Object c : loaded) {
            boolean set = (Boolean) call(maps[0], m, "setChunkDirect", new Class<?>[]{game.loadClass("zombie.iso.IsoChunk"), boolean.class}, c, false);
            log("setChunkDirect " + chunk(c) + " " + set + " loaded=" + get(c, "zombie.iso.IsoChunk", "loaded")
                + " refs=" + ((List<?>) get(c, "zombie.iso.IsoChunk", "refs")).size());
        }
        Object[] swap = (Object[]) get(maps[0], m, "chunksSwapA");
        int filled = 0;
        for (int i = 0; i < swap.length; i++) {
            if (swap[i] != null) {
                filled++;
                log("slot " + i % width + " " + i / width + " " + chunk(swap[i]));
            }
        }
        log("slots " + filled + "/" + swap.length);
        Map<?, ?> shared = (Map<?, ?>) get(null, m, "SharedChunks");
        TreeMap<Integer, Object> sorted = new TreeMap<>((Map<Integer, Object>) shared);
        for (var e : sorted.entrySet()) log("shared " + e.getKey() + " " + chunk(e.getValue()));
        log("nextLoadID " + get(null, "zombie.iso.IsoChunk", "nextLoadID"));
        return out.toString();
    }
}
