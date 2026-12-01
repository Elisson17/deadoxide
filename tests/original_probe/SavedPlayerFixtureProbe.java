import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.inventory.InventoryItemFactory;
import zombie.inventory.types.Key;
import zombie.iso.*;
import zombie.iso.objects.*;
import zombie.iso.sprite.IsoSpriteManager;
import zombie.inventory.InventoryItem;
import zombie.characters.skills.PerkFactory;
import java.util.zip.CRC32;
import zombie.network.GameServer;

/** Original v249 records, generated only inside a fresh ServerHarness scratch. */
public final class SavedPlayerFixtureProbe {
    static void write(Path path, ByteBuffer b) throws Exception {
        Files.write(path, Arrays.copyOf(b.array(), b.position()));
        b.clear();
    }
    static void barCheck(boolean b,String what){if(!b)throw new AssertionError(what);}
    static void barChunk(Path path,IsoChunk ch)throws Exception{
        var buf=ch.Save(ByteBuffer.allocate(1024*1024),new CRC32(),false);
        Files.write(path,Arrays.copyOf(buf.array(),buf.position()));
    }
    /** Original class-27 bar health, removal and native chunk reload. */
    static void bars(Path save,java.io.PrintStream out)throws Exception{
        var cell=IsoWorld.instance.currentCell;
        var ch=new IsoChunk(cell);ch.wx=1035;ch.wy=1458;ch.assignLoadID();ch.setMinMaxLevel(0,0);
        var floor=IsoSpriteManager.instance.getSprite("blends_natural_01_0");
        for(int x=0;x<8;x++)for(int y=0;y<8;y++){
            var sq=IsoGridSquare.getNew(cell,null,ch.wx*8+x,ch.wy*8+y,0);
            for(int i=0;i<4;i++)if(sq.lighting[i]==null)sq.lighting[i]=new IsoGridSquare.Lighting();
            ch.setSquare(x,y,0,sq);sq.getObjects().add(new IsoObject(cell,sq,floor));
        }
        var sq=ch.getGridSquare(3,3,0);
        var win=new IsoWindow(cell,sq,IsoSpriteManager.instance.getSprite("fixtures_windows_01_1"),true);
        sq.getObjects().add(win);sq.getSpecialObjects().add(win);
        var actor=new IsoPlayer(cell,new SurvivorDesc(),8283,11667,0);
        var inv=actor.getInventory();
        var torch=InventoryItemFactory.CreateItem("Base.BlowTorch");torch.setCurrentUses(10);inv.AddItem(torch);
        InventoryItem[] bars=new InventoryItem[4];
        for(int i=0;i<4;i++){bars[i]=InventoryItemFactory.CreateItem("Base.MetalBar");bars[i].setID(6200+i);inv.AddItem(bars[i]);}
        bars[3].setCondition(4);actor.setPrimaryHandItem(torch);actor.setSecondaryHandItem(bars[3]);
        var barricade=IsoBarricade.AddBarricadeToObject(win,actor);
        var consumed=inv.RemoveAll("MetalBar",3);
        barCheck(consumed.size()==3&&consumed.get(0)==bars[0]&&consumed.get(1)==bars[1]&&consumed.get(2)==bars[2],"bar order");
        consumed.get(0).setCondition(bars[3].getCondition());barricade.addMetalBar(actor,consumed.get(0));torch.Use();
        barCheck(barricade.getHealth()==2500&&torch.getCurrentUses()==9,"bar health and fuel");
        barChunk(save.resolve("fixture_bars.bin"),ch);
        var reload=new IsoChunk(cell);reload.wx=ch.wx;reload.wy=ch.wy;reload.assignLoadID();
        var load=IsoChunk.class.getDeclaredMethod("LoadFromDiskOrBuffer",ByteBuffer.class);load.setAccessible(true);
        load.invoke(reload,ByteBuffer.wrap(Files.readAllBytes(save.resolve("fixture_bars.bin"))));
        var loaded=(IsoBarricade)reload.getGridSquare(3,3,0).getObjects().get(barricade.getObjectIndex());
        barCheck(loaded.getHealth()==2500&&loaded.getSprite().name.equals(barricade.getSprite().name),"bar reload");
        var returned=barricade.removeMetalBar(null);
        barCheck(returned!=null&&returned.getCondition()==1,"original bar removal condition");
        inv.AddItem(returned);
        for(int i=0;i<2;i++){var extra=InventoryItemFactory.CreateItem("Base.MetalBar");extra.setCondition(returned.getCondition());inv.AddItem(extra);}
        torch.Use();barCheck(torch.getCurrentUses()==8&&!sq.getObjects().contains(barricade),"bar removal");
        barChunk(save.resolve("fixture_bars_removed.bin"),ch);
        out.println("BARS health=2500 sprite="+loaded.getSprite().name+" uses=10/9/8 returned=3 condition=1");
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
            if (args.length > 1 && args[1].equals("bars")) {
                var inv=p.getInventory();
                var torch=InventoryItemFactory.CreateItem("Base.BlowTorch");
                torch.setID(6100);torch.setCurrentUses(10);inv.AddItem(torch);
                p.setPrimaryHandItem(torch);
                for(int i=0;i<4;i++){
                    var bar=InventoryItemFactory.CreateItem("Base.MetalBar");
                    if(!(bar instanceof zombie.inventory.types.HandWeapon))throw new AssertionError("MetalBar class");
                    bar.setID(6101+i);bar.setCondition(i==3?4:8);inv.AddItem(bar);
                    bar.save(b,false);write(save.resolve("fixture_bar"+i+".bin"),b);
                    if(i==3)p.setSecondaryHandItem(bar);
                }
                String[] accessories={"Base.Glasses","Base.NoseStud_Gold","Base.NoseStud_Silver"};
                for(int i=0;i<accessories.length;i++){
                    var item=InventoryItemFactory.CreateItem(accessories[i]);
                    if(!(item instanceof zombie.inventory.types.Clothing))throw new AssertionError(accessories[i]);
                    item.setID(6110+i);inv.AddItem(item);
                    if(i<2)p.setWornItem(item.getBodyLocation(),item);
                    item.save(b,false);write(save.resolve("fixture_"+item.getType()+".bin"),b);
                }
                var ring=(zombie.inventory.types.InventoryContainer)InventoryItemFactory.CreateItem("Base.KeyRing");
                ring.setID(6120);var nested=(Key)InventoryItemFactory.CreateItem("Base.Key1");
                nested.setID(6121);nested.setKeyId(7612);ring.getInventory().AddItem(nested);inv.AddItem(ring);
                p.getXp().AddXP(PerkFactory.Perks.MetalWelding,70.0f,true,false,false);
                p.getXp().addXpMultiplier(PerkFactory.Perks.MetalWelding,3.0f,1,1);
                barCheck(p.getXp().getXP(PerkFactory.Perks.MetalWelding)==70.0f&&p.getPerkLevel(PerkFactory.Perks.MetalWelding)==0,"initial welding XP");
                out.println("BARS player root="+inv.getItems().size()+" worn="+p.getWornItems().size()+" XP=70");
                // Original registration priority and native one-byte
                // construction flag, on the actual authored trace window.
                var grid=IsoWorld.instance.getMetaGrid();
                grid.saveZone(b);write(save.resolve("map_zone.bin"),b);
                var zone=grid.getZoneAt(8286,11642,0);
                barCheck(zone!=null&&!zone.haveCons(),"original authored window zone");
                zone.setHaveConstruction(true);grid.saveZone(b);write(save.resolve("fixture_zone_marked.bin"),b);
                zone.setHaveConstruction(false);
                var before=Files.readAllBytes(save.resolve("map_zone.bin"));
                var after=Files.readAllBytes(save.resolve("fixture_zone_marked.bin"));
                barCheck(before.length==after.length,"native zone lengths");
                int differences=0;for(int i=0;i<before.length;i++)if(before[i]!=after[i]){
                    barCheck(before[i]==0&&after[i]==1,"original zone flag transition");differences++;
                    out.println("CONSTRUCTION offset="+i+" zone="+zone.getName()+" type="+zone.getType());
                }
                barCheck(differences==1,"one native construction flag");
                bars(save,out);
                // A genuine non-stock weapon record must not be silently decoded.
                var modified=(zombie.inventory.types.HandWeapon)InventoryItemFactory.CreateItem("Base.MetalBar");
                modified.setID(6199);modified.setMaxRange(1.3f);modified.save(b,false);
                write(save.resolve("fixture_bar_modified.bin"),b);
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
            if(args.length>3 && args[1].equals("bars")){
                // Original no-multiplier award, including book multiplier expiry.
                p.getXp().AddXP(PerkFactory.Perks.MetalWelding,6.0f,true,false,false);
                barCheck(p.getXp().getXP(PerkFactory.Perks.MetalWelding)==76.0f&&p.getPerkLevel(PerkFactory.Perks.MetalWelding)==1
                    &&p.getXp().getMultiplier(PerkFactory.Perks.MetalWelding)==0.0f,"original welding XP award");
                for(int i=2;i<=3;i++){
                    var q=new IsoPlayer(IsoWorld.instance.currentCell,new SurvivorDesc(),8280,11670,0);
                    var raw=ByteBuffer.wrap(Files.readAllBytes(Path.of(args[i])));q.load(raw,249,false);
                    var inv=q.getInventory();var torch=inv.getItemWithID(6100);
                    barCheck(!raw.hasRemaining()&&torch!=null&&torch==q.getPrimaryHandItem()&&q.getSecondaryHandItem()==null&&torch.getCurrentUses()==(i==2?9:8),"bars hands/fuel");
                    barCheck(inv.getItems().size()==(i==2?7:10),"bars root count");
                    var bar=inv.getItemWithID(6104);
                    barCheck(bar instanceof zombie.inventory.types.HandWeapon&&bar.getCondition()==4&&bar.getContainer()==inv,"preserved fourth bar");
                    for(int id=6101;id<=6103;id++)barCheck(inv.getItemWithID(id)==null,"consumed ID");
                    int returned=0;
                    for(var item:inv.getItems())if(item.getFullType().equals("Base.MetalBar")&&item.getCondition()==1)returned++;
                    barCheck(returned==(i==2?0:3),"returned condition/count");
                    barCheck(q.getWornItems().size()==2&&q.getWornItem(zombie.scripting.objects.ItemBodyLocation.EYES).getID()==6110
                        &&q.getWornItem(zombie.scripting.objects.ItemBodyLocation.NOSE).getID()==6112,"worn references");
                    var ring=(zombie.inventory.types.InventoryContainer)inv.getItemWithID(6120);
                    var nested=(Key)ring.getInventory().getItemWithID(6121);
                    barCheck(ring.getContainer()==inv&&nested.getContainer()==ring.getInventory()&&inv.haveThisKeyId(7612)==nested,"native nested key ownership");
                    barCheck(q.getXp().getXP(PerkFactory.Perks.MetalWelding)==76.0f&&q.getPerkLevel(PerkFactory.Perks.MetalWelding)==1
                        &&q.getXp().getMultiplier(PerkFactory.Perks.MetalWelding)==0.0f,"native welding XP/level/multiplier");
                    out.println("REWRITE BARS uses="+torch.getCurrentUses()+" returned="+returned+" XP=76 level=1 multiplier=0 worn=6110,6112 nested=6121 remainder=0");
                }
            } else if(args.length>2 && args[1].equals("welding")) {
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
