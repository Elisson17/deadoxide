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
            if (args.length > 1 && args[1].equals("welding")) {
                var torch=InventoryItemFactory.CreateItem("Base.BlowTorch");
                var sheet=InventoryItemFactory.CreateItem("Base.SheetMetal");
                var glasses=InventoryItemFactory.CreateItem("Base.Glasses_Aviators");
                var spare=InventoryItemFactory.CreateItem("Base.Glasses");
                if(torch==null||sheet==null||glasses==null||spare==null)throw new AssertionError("welding fixture items");
                torch.setID(5551);sheet.setID(5552);glasses.setID(5553);spare.setID(5554);
                torch.setCurrentUses(10);sheet.setCondition(5);
                p.getInventory().AddItem(torch);p.getInventory().AddItem(sheet);p.getInventory().AddItem(glasses);p.getInventory().AddItem(spare);
                p.setPrimaryHandItem(torch);p.setSecondaryHandItem(sheet);
                p.setWornItem(zombie.scripting.objects.ItemBodyLocation.EYES,glasses);
                for (var item : new zombie.inventory.InventoryItem[]{torch,sheet,glasses,spare}) {
                    item.save(b,false);write(save.resolve("fixture_"+item.getType()+".bin"),b);
                }
                out.println("WELDING fixture torch="+torch.getCurrentUses()+" sheet="+sheet.getCondition()+" worn="+p.getWornItems().size());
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
            if (args.length > 1 && args[1].equals("refs")) {
                var shirt=InventoryItemFactory.CreateItem("Base.Tshirt_DefaultTEXTURE_TINT");
                if(shirt==null)throw new AssertionError("shirt fixture");
                shirt.setID(7777);p.getInventory().AddItem(shirt);
                // Deliberately put the opaque clothing group before the admitted key.
                // Rust emits admitted groups first, so both reference indexes must move.
                p.getInventory().Remove(k);p.getInventory().AddItem(k);
                p.setWornItem(zombie.scripting.objects.ItemBodyLocation.TSHIRT,shirt);
                p.setPrimaryHandItem(k);
                p.save(b,false);write(save.resolve("fixture_player_refs.bin"),b);
                var q=new IsoPlayer(IsoWorld.instance.currentCell,new SurvivorDesc(),8280,11670,0);
                var raw=ByteBuffer.wrap(Files.readAllBytes(save.resolve("fixture_player_refs.bin")));
                q.load(raw,249,false);
                if(raw.hasRemaining()||q.getPrimaryHandItem()==null||q.getPrimaryHandItem().getID()!=1111||q.getWornItems().size()!=1)throw new AssertionError("reference roundtrip");
                out.println("REFS primary="+q.getPrimaryHandItem().getID()+" worn="+q.getWornItems().size());
            }
            if(args.length>2 && args[1].equals("welding")) {
                var q=new IsoPlayer(IsoWorld.instance.currentCell,new SurvivorDesc(),8280,11670,0);
                var raw=ByteBuffer.wrap(Files.readAllBytes(Path.of(args[2])));q.load(raw,249,false);
                var torch=q.getInventory().getItemWithID(5551);
                if(raw.hasRemaining()||torch==null||q.getPrimaryHandItem()!=torch||torch.getCurrentUses()!=9||q.getSecondaryHandItem()!=null
                    ||q.getWornItems().size()!=1||q.getWornItems().getItemByIndex(0).getID()!=5554||q.getInventory().getItemWithID(5552)!=null)
                    throw new AssertionError("welding rewritten state");
                out.println("REWRITE WELDING torch=9 secondary=none worn=5554 consumed=5552 remainder=0");
            } else if(args.length>3 && args[1].equals("hands")){
                for(int i=2;i<=3;i++){
                    var q=new IsoPlayer(IsoWorld.instance.currentCell,new SurvivorDesc(),8280,11670,0);
                    var raw=ByteBuffer.wrap(Files.readAllBytes(Path.of(args[i])));q.load(raw,249,false);
                    var nails=q.getInventory().getItemWithID(4444);
                    if(raw.hasRemaining()||nails==null||!nails.getFullType().equals("Base.Nails")||q.getSecondaryHandItem()!=null||q.getPrimaryHandItem()!=(i==2?nails:null))throw new AssertionError("native hand roundtrip "+i);
                    out.println("REWRITE HAND "+(i==2?"held=4444":"cleared")+" remainder=0");
                }
            } else if(args.length>2 && args[1].equals("refs")){
                var q=new IsoPlayer(IsoWorld.instance.currentCell,new SurvivorDesc(),8280,11670,0);
                var raw=ByteBuffer.wrap(Files.readAllBytes(Path.of(args[2])));q.load(raw,249,false);
                if(raw.hasRemaining()||q.getPrimaryHandItem()==null||q.getPrimaryHandItem().getID()!=1111||q.getWornItems().size()!=1||q.getWornItems().getItemByIndex(0).getID()!=7777)throw new AssertionError("remapped reference roundtrip");
                out.println("REWRITE REFS primary=1111 worn=7777 remainder=0");
            } else if(args.length>2){
                var q=new IsoPlayer(IsoWorld.instance.currentCell,new SurvivorDesc(),8280,11670,0);
                var raw=ByteBuffer.wrap(Files.readAllBytes(Path.of(args[2])));q.load(raw,249,false);
                if(raw.hasRemaining())throw new AssertionError("rewritten player remainder "+raw.remaining());
                out.println("REWRITE pos="+q.getX()+","+q.getY()+","+q.getZ()+" items="+q.getInventory().getItems().size()+" remainder="+raw.remaining());
                if(q.getX()!=8283.5f||q.getY()!=11667.5f||q.getZ()!=0f)throw new AssertionError("rewritten position");
                var inv=q.getInventory();
                if(inv.getItems().size()!=4)throw new AssertionError("rewritten root count");
                var ring=(zombie.inventory.types.InventoryContainer)inv.getItemWithID(2222);
                if(ring==null||ring.getContainer()!=inv||ring.getInventory().getItems().size()!=2)throw new AssertionError("rewritten ring");
                for(int id:new int[]{1111,3333}){
                    var nested=(Key)ring.getInventory().getItemWithID(id);
                    int keyId=id==1111?7349:7342;
                    if(nested==null||nested.getContainer()!=ring.getInventory()||nested.getKeyId()!=keyId||inv.haveThisKeyId(keyId)!=nested)throw new AssertionError("nested "+id);
                    out.println("REWRITE nested="+id+" key="+nested.getKeyId());
                }
                for(int id:new int[]{4444,4445,4446}){
                    var item=inv.getItemWithID(id);
                    if(item==null||item.getContainer()!=inv)throw new AssertionError("root item "+id);
                    out.println("REWRITE root="+id+" type="+item.getFullType());
                }
                for(var stat:zombie.characters.CharacterStat.ORDERED_STATS){
                    float actual=q.getStats().get(stat),expected=p.getStats().get(stat);
                    if(Float.floatToIntBits(actual)!=Float.floatToIntBits(expected))throw new AssertionError("stat mismatch "+stat+" "+actual+" "+expected);
                    out.println("REWRITE stat="+stat+" bits="+Integer.toHexString(Float.floatToIntBits(actual)));
                }
            }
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
