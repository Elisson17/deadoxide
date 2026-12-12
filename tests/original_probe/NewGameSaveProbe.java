import java.io.DataOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.file.Files;
import zombie.GameWindow;

/** The map_ver.bin part of a new game's original GameWindow.save(boolean), in an isolated scratch save. */
public class NewGameSaveProbe extends SaveProbeBase {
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

    public static void main(String[] args) throws Exception {
        File dir = new File(args[0]);
        one(dir, "rosewood", "Muldraugh, KY");
        one(dir, "map-list", "Brandenburg, KY;Echo Creek, KY;Muldraugh, KY");
        one(dir, "empty", "");
        one(dir, "null", null);
        one(dir, "utf16", "Caf\u00e9 \u20ac \ud83d\ude00");
    }
}
