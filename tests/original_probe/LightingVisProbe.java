import java.io.File;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import zombie.ChunkMapFilenames;
import zombie.ZomboidFileSystem;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.core.Core;
import zombie.core.random.RandStandard;
import zombie.iso.IsoCell;
import zombie.iso.IsoChunk;
import zombie.iso.IsoChunkMap;
import zombie.iso.IsoGridSquare;
import zombie.iso.IsoWorld;
import zombie.iso.LightingJNI;
import zombie.network.GameServer;
import zombie.ui.SpeedControls;
import zombie.ui.UIManager;

// Oracle probe (tools/oracle.sh lightingvis): the ORIGINAL native Lighting64.dll, driven headless by the ORIGINAL
// zombie.iso.LightingJNI (no GL: the DLL imports only KERNEL32). World: the chunk window of `chunkload`/`cutaway`
// (same loading code as CutawayProbe). Then, per walk position (tests/cutaway_walk.txt: x y z forwardX forwardY):
//   LightingJNI.stateBeginUpdate / playerSet / stateEndFrame / updateChunk (the ORIGINAL Java feed of every chunk,
//   lightCheck forced true) / chunkLightingDone / stateEndUpdate, then DoLightingUpdateNew on this thread until the
//   state counter moves, then getSquareLighting / getCouldSee / getCanSee / getSeen over the squares around the player.
// Inputs the Java side computes from the live game and the probe fixes: look vector = the forward vector normalised,
// vision cone = degreesToCone(144) (a rested player in daylight), perception distance 3.5, render settings (1,1,1,
// ambient 0.8, night 0, view distance 42), sky light level 0, nothing seen yet.
//   LightingVisProbe <scratch> <save dir> <worldXa> <worldYa> <chunkGridWidth> <minX> <minY> <maxX> <maxY> <walk file>
public class LightingVisProbe {
    static int b(boolean v) { return v ? 1 : 0; }

    public static void main(String[] a) throws Throwable {
        File save = new File(a[1]);
        int xa = Integer.parseInt(a[2]), ya = Integer.parseInt(a[3]), width = Integer.parseInt(a[4]);
        List<CutawayProbe.Pos> walk = CutawayProbe.readWalk(a[a.length - 1]);
        String[] cl = Arrays.copyOfRange(a, 1, 9);
        List<int[]> jobs = new ArrayList<>();
        for (String line : CellLoadProbe.run(cl).split("\n")) {
            String[] w = line.split(" ");
            if (w[0].equals("LoadChunk")) jobs.add(new int[]{Integer.parseInt(w[1]), Integer.parseInt(w[2]), 0});
            if (w[0].equals("loadInWorldStreamerThread")) {
                int[] last = jobs.get(jobs.size() - 1);
                if (last[0] != Integer.parseInt(w[1]) || last[1] != Integer.parseInt(w[2])) throw new IllegalStateException(line);
                last[2] = 1;
            }
        }
        ServerHarness.run(a[0], new File[0], out -> {
            ChunkSaveProbe.setUp(save);
            File copy = new File(ZomboidFileSystem.instance.getGameModeCacheDir(), "cutaway");
            for (int[] j : jobs) {
                File src = new File(save, "map" + File.separator + j[0] + File.separator + j[1] + ".bin");
                if (!src.exists()) continue;
                File dst = new File(copy, "map" + File.separator + j[0] + File.separator + j[1] + ".bin");
                dst.getParentFile().mkdirs();
                Files.copy(src.toPath(), dst.toPath(), StandardCopyOption.REPLACE_EXISTING);
            }
            Core.gameSaveWorld = "cutaway";
            ChunkMapFilenames.instance = new ChunkMapFilenames();
            Field rf = zombie.core.random.RandAbstract.class.getDeclaredField("rand");
            rf.setAccessible(true);
            rf.set(RandStandard.INSTANCE, new java.util.Random(12345L));
            var gp = IsoChunk.class.getDeclaredMethod("getFromPool");
            gp.setAccessible(true);
            List<IsoChunk> placed = new ArrayList<>();
            ChunkSaveProbe.onStreamerThread(() -> {
                for (int[] j : jobs) {
                    IsoChunk ch = (IsoChunk) gp.invoke(null);
                    GameServer.server = false;
                    boolean loaded;
                    try {
                        loaded = ch.LoadChunk(j[0], j[1], null);
                        if (loaded && j[2] == 1) ch.loadInWorldStreamerThread();
                    } finally {
                        GameServer.server = true;
                    }
                    if (loaded && j[2] == 1) placed.add(ch);
                }
            });
            IsoCell cell = IsoWorld.instance.currentCell;
            IsoPlayer p = new IsoPlayer(cell, new SurvivorDesc(), xa, ya, 0);
            UIManager.speedControls = new SpeedControls();
            GameServer.server = false;
            IsoPlayer.setInstance(p);
            IsoPlayer.players[0] = p;
            p.setCurrent(null);
            p.dirtyRecalcGridStack = false;
            CutawayProbe.ss(IsoChunkMap.class, "chunkGridWidth", width);
            CutawayProbe.ss(IsoChunkMap.class, "chunkWidthInTiles", width * 8);
            IsoChunkMap cm = cell.chunkMap[0];
            cm.ignore = false;
            int wx0 = (int) Math.floor(xa / 8.0F), wy0 = (int) Math.floor(ya / 8.0F);
            cm.setInitialPos(wx0, wy0);
            IsoChunk[] swap = new IsoChunk[width * width];
            CutawayProbe.s(cm, "chunksSwapA", swap);
            CutawayProbe.s(cm, "chunksSwapB", new IsoChunk[width * width]);
            CutawayProbe.s(cm, "readBufferA", true);
            for (IsoChunk c : placed) {
                int x = c.wx - wx0 + width / 2, y = c.wy - wy0 + width / 2;
                if (x < 0 || y < 0 || x >= width || y >= width) continue;
                swap[width * y + x] = c;
                c.loaded = true;
            }
            for (IsoChunk c : placed) for (int z = c.getMinLevel(); z <= c.getMaxLevel(); z++) for (IsoGridSquare sq : c.getSquaresForLevel(z))
                if (sq != null) sq.doGridNav(IsoGridSquare.cellGetSquare);
            Method adj = IsoChunk.class.getDeclaredMethod("checkAdjacentChunks");
            adj.setAccessible(true);
            for (IsoChunk c : placed) adj.invoke(c);
            for (int i = 0; i < 4; i++) cell.playerWindowPeekingRoomId[i] = -1L;

            // the native library through the original class
            LightingJNI.init();
            out.println("H\t" + b(LightingJNI.init) + "\t" + placed.size() + "\t" + wx0 + "\t" + wy0);
            int radius = Integer.parseInt(System.getenv().getOrDefault("LIGHTVIS_RADIUS", "12"));
            long nanos = 1_000_000_000L;
            for (CutawayProbe.Pos pos : walk) {
                p.setX(pos.x());
                p.setY(pos.y());
                p.setZ(pos.z());
                p.getForwardDirection().set(pos.fx(), pos.fy());
                IsoGridSquare sq = cell.getGridSquare((int) Math.floor(pos.x()), (int) Math.floor(pos.y()), (int) Math.floor(pos.z()));
                p.setCurrent(sq);
                float len = (float) Math.sqrt(pos.fx() * pos.fx() + pos.fy() * pos.fy());
                float lx = len == 0.0F ? 0.0F : pos.fx() / len, ly = len == 0.0F ? 0.0F : pos.fy() / len;
                for (int pass = 0; pass < 3; pass++) {
                    LightingJNI.stateBeginUpdate(0, cm.getWorldXMin(), cm.getWorldYMin(), width, width);
                    try {
                        LightingJNI.playerSet(pos.x(), pos.y(), pos.z() + 32.0F, lx, ly, false, false, false, false, 0.0F, 3.5F, (144.0F - 180.0F) / 180.0F);
                        LightingJNI.stateEndFrame(1.0F, 1.0F, 1.0F, 0.8F, 0.0F, 42.0F, 42.0F, pass == 0, pass == 0 ? 100.0F : 0.0F, 0);
                        if (pass == 0) {
                            for (IsoChunk c : placed) {
                                if (!c.loaded) continue;
                                Arrays.fill(c.lightCheck, true);
                                for (int z = c.getMinLevel(); z <= c.getMaxLevel(); z++) Arrays.fill(c.getLevelData(z).lightCheck, true);
                                LightingJNI.updateChunk(0, c);
                                c.lightCheck[0] = false;
                                c.lightingNeverDone[0] = !LightingJNI.chunkLightingDone(c.wx, c.wy);
                            }
                        }
                    } finally {
                        LightingJNI.stateEndUpdate();
                    }
                    int ctr = LightingJNI.stateUpdateCounter(0);
                    int tries = 0;
                    while (tries < 200) {
                        LightingJNI.DoLightingUpdateNew(nanos += 33_000_000L, pass == 0);
                        Thread.sleep(2);
                        tries++;
                    }
                    out.println("U\t" + pos.name() + "\t" + pass + "\t" + ctr + "\t" + LightingJNI.stateUpdateCounter(0));
                }
                out.println("P\t" + pos.name() + "\t" + pos.x() + "\t" + pos.y() + "\t" + pos.z() + "\t" + pos.fx() + "\t" + pos.fy());
                int[] arr = new int[64];
                int px = (int) Math.floor(pos.x()), py = (int) Math.floor(pos.y());
                for (int z = 0; z <= 3; z++) for (int y = py - radius; y <= py + radius; y++) for (int x = px - radius; x <= px + radius; x++) {
                    if (cell.getGridSquare(x, y, z) == null) continue;
                    boolean ok = LightingJNI.getSquareLighting(0, x, y, z + 32, arr);
                    if (!ok) continue;
                    out.println("Q\t" + x + "\t" + y + "\t" + z + "\t" + (arr[0] & 7) + "\t" + b(LightingJNI.getSeen(0, x, y, z + 32)) + b(LightingJNI.getCanSee(0, x, y, z + 32)) + b(LightingJNI.getCouldSee(0, x, y, z + 32))
                        + "\t" + b(LightingJNI.getSquareDirty(0, x, y, z + 32)));
                    if (System.getenv("LIGHTVIS_FULL") != null) out.println("A\t" + Arrays.toString(arr));
                }
            }
        }, true);
    }
}
