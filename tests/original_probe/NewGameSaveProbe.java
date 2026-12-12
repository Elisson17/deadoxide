import java.io.DataOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.file.Files;
import java.nio.ByteBuffer;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import zombie.GameWindow;
import zombie.ZomboidFileSystem;
import zombie.core.Core;
import zombie.world.WorldDictionary;

/** The map_ver.bin part of a new game's original GameWindow.save(boolean), in an isolated scratch save. */
public class NewGameSaveProbe extends SaveProbeBase {
    static void dictionary(File dir, String label, File source, java.io.PrintStream out) throws Exception {
        Class<?> dc = Class.forName("zombie.world.DictionaryData");
        Constructor<?> ctor = dc.getDeclaredConstructor();
        ctor.setAccessible(true);
        Object d = ctor.newInstance();
        Method reset = dc.getDeclaredMethod("reset");
        reset.setAccessible(true);
        reset.invoke(d);
        for (String c : new String[]{"zombie.world.StringDictionary", "zombie.world.ScriptsDictionary"}) {
            Method m = Class.forName(c).getDeclaredMethod("reset");
            m.setAccessible(true);
            m.invoke(null);
        }
        if (source != null) {
            Method load = dc.getDeclaredMethod("loadFromByteBuffer", ByteBuffer.class);
            load.setAccessible(true);
            load.invoke(d, ByteBuffer.wrap(Files.readAllBytes(source.toPath())));
        }
        ByteBuffer bb = ByteBuffer.allocate(5242880);
        Method save = dc.getDeclaredMethod("saveToByteBuffer", ByteBuffer.class);
        save.setAccessible(true);
        save.invoke(d, bb);
        File file = new File(dir, label + "/WorldDictionary.bin");
        file.getParentFile().mkdirs();
        byte[] bytes = java.util.Arrays.copyOf(bb.array(), bb.position());
        Files.write(file.toPath(), bytes);
        out.println("dictionary " + label + " " + bytes.length + " " + java.util.HexFormat.of().formatHex(bytes));
    }

    static void one(File dir, String label, String gameMap) throws Exception {
        File file = new File(dir, label + "/map_ver.bin");
        file.getParentFile().mkdirs();
        try (FileOutputStream fos = new FileOutputStream(file);
             DataOutputStream output = new DataOutputStream(fos)) {
            output.writeInt(249);
            GameWindow.WriteString(output, gameMap);
        }
        byte[] bytes = Files.readAllBytes(file.toPath());
        System.out.println("map_ver " + label + " " + bytes.length + " "
            + java.util.HexFormat.of().formatHex(bytes));
    }

    static void initEmpty(File dir, java.io.PrintStream out) throws Exception {
        File cache = new File(dir, "init-cache");
        cache.mkdirs();
        ZomboidFileSystem.instance.setCacheDir(cache.getAbsolutePath());
        ZomboidFileSystem.instance.init();
        zombie.core.random.RandStandard.INSTANCE.init();
        Core.gameMode = "Sandbox";
        Core.gameSaveWorld = "dictionary-init";
        File save = new File(ZomboidFileSystem.instance.getCurrentSaveDir());
        save.mkdirs();
        WorldDictionary.setIsNewGame(true);
        WorldDictionary.init();
        byte[] bytes = Files.readAllBytes(new File(save, "WorldDictionary.bin").toPath());
        out.println("dictionary init-empty " + bytes.length + " "
            + java.util.HexFormat.of().formatHex(bytes));
        byte[] readable = Files.readAllBytes(new File(save, "WorldDictionaryReadable.lua").toPath());
        out.println("dictionary readable-empty " + readable.length + " "
            + java.util.HexFormat.of().formatHex(readable));
        out.println("dictionary transient-empty " + new File(save, "WorldDictionary.tmp").exists() + " "
            + new File(save, "WorldDictionaryLog.lua").exists());
    }

    public static void main(String[] args) throws Exception {
        File dir = new File(args[0]);
        one(dir, "rosewood", "Muldraugh, KY");
        one(dir, "map-list", "Brandenburg, KY;Echo Creek, KY;Muldraugh, KY");
        one(dir, "empty", "");
        one(dir, "null", null);
        one(dir, "utf16", "Caf\u00e9 \u20ac \ud83d\ude00");
        java.io.PrintStream out = System.out;
        System.setOut(System.err);
        dictionary(dir, "empty", null, out);
        dictionary(dir, "loaded", new File(args[1]), out);
        initEmpty(dir, out);
    }
}
