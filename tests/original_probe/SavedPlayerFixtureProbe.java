import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.inventory.InventoryItemFactory;
import zombie.inventory.types.Key;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;

/** Original v249 records, generated only inside a fresh ServerHarness scratch. */
public final class SavedPlayerFixtureProbe {
    static void write(Path path, ByteBuffer b) throws Exception {
        Files.write(path, Arrays.copyOf(b.array(), b.position()));
        b.clear();
    }
    public static void main(String[] args) throws Exception {
        Path scratch = Path.of(args[0]).toAbsolutePath();
        ServerHarness.run(args[0], out -> {
            Path save = scratch.resolve("Saves/Multiplayer/oracle");
            ByteBuffer b = ByteBuffer.allocate(64 * 1024 * 1024);
            IsoWorld.instance.getMetaGrid().save(b);
            write(save.resolve("map_meta.bin"), b);
            out.println("META " + Files.size(save.resolve("map_meta.bin")));
            GameServer.server = false;
            BodyProbe.load(IsoWorld.instance.currentCell);
            IsoPlayer p = new IsoPlayer(IsoWorld.instance.currentCell, new SurvivorDesc(), 8280, 11670, 0);
            Key k = (Key)InventoryItemFactory.CreateItem("Base.Key1");
            k.setID(1111); k.setKeyId(7341);
            p.getInventory().AddItem(k);
            if (args.length > 1 && args[1].equals("mixed")) {
                var ring = (zombie.inventory.types.InventoryContainer)InventoryItemFactory.CreateItem("Base.KeyRing");
                ring.setID(2222);
                var nested = (Key)InventoryItemFactory.CreateItem("Base.Key1");
                nested.setID(3333); nested.setKeyId(7342);
                ring.getInventory().AddItem(nested);
                p.getInventory().AddItem(ring);
                String[] types = {"Base.Nails", "Base.BookCarpentry1", "Base.TinnedBeans"};
                for (int i=0;i<types.length;i++) {
                    var item=InventoryItemFactory.CreateItem(types[i]);
                    if(item==null) throw new AssertionError(types[i]);
                    item.setID(4444+i); p.getInventory().AddItem(item);
                }
            }
            p.getInventory().save(b);
            write(save.resolve("fixture_inventory.bin"), b);
            out.println("INVENTORY " + Files.size(save.resolve("fixture_inventory.bin")));
            // Measure original normalization independently of the Rust codec.
            var restored = new zombie.inventory.ItemContainer();
            var input = ByteBuffer.wrap(Files.readAllBytes(save.resolve("fixture_inventory.bin")));
            restored.load(input,249);
            if(input.hasRemaining()) throw new AssertionError("inventory remainder " + input.remaining());
            restored.save(b);
            write(save.resolve("fixture_inventory_resaved.bin"),b);
            out.println("RESAVED " + Files.size(save.resolve("fixture_inventory_resaved.bin")));
            p.save(b, false);
            write(save.resolve("fixture_player.bin"), b);
            out.println("PLAYER " + Files.size(save.resolve("fixture_player.bin")));
            try (var conn = java.sql.DriverManager.getConnection("jdbc:sqlite:" + save.resolve("fixture_players.db"))) {
                try(var schema=conn.createStatement()) {
                    schema.executeUpdate("CREATE TABLE localPlayers (id INTEGER PRIMARY KEY NOT NULL,name STRING,wx INTEGER,wy INTEGER,x FLOAT,y FLOAT,z FLOAT,worldversion INTEGER,data BLOB,isDead BOOLEAN)");
                }
                try(var stmt = conn.prepareStatement("INSERT INTO localPlayers(id,name,wx,wy,x,y,z,worldversion,data,isDead) VALUES(?,?,?,?,?,?,?,?,?,?)")) {
                stmt.setInt(1,1); stmt.setString(2,"Fixture Player"); stmt.setInt(3,1035); stmt.setInt(4,1458);
                stmt.setFloat(5,p.getX()); stmt.setFloat(6,p.getY()); stmt.setFloat(7,p.getZ()); stmt.setInt(8,249);
                stmt.setBytes(9,Files.readAllBytes(save.resolve("fixture_player.bin"))); stmt.setBoolean(10,false);
                stmt.executeUpdate();
                }
            }
            out.println("DB ROW 1");
        });
    }
}
