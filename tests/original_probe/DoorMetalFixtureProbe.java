import java.nio.ByteBuffer;
import java.nio.file.*;
import java.util.Arrays;
import java.util.zip.CRC32;
import zombie.iso.*;
import zombie.iso.objects.*;
import zombie.iso.objects.interfaces.BarricadeAble;
import zombie.iso.sprite.IsoSpriteManager;
import zombie.inventory.*;
import zombie.inventory.types.*;
import zombie.characters.*;
import zombie.characters.skills.PerkFactory;
import zombie.network.GameServer;

/** Original v249 closed-edge controls for ordinary and constructed doors.
 * Uses only original constructors, item factory, barricade and save methods.
 * The floor layout is a private controlled fixture, not an authored building. */
public final class DoorMetalFixtureProbe {
    static final int WX=1035,WY=1458;
    static void check(boolean b,String what){if(!b)throw new AssertionError(what);}
    static void write(Path p,ByteBuffer b)throws Exception{
        Files.createDirectories(p.getParent());Files.write(p,Arrays.copyOf(b.array(),b.position()));b.clear();
    }
    static void chunk(Path p,IsoChunk ch)throws Exception{
        write(p,ch.Save(ByteBuffer.allocate(4*1024*1024),new CRC32(),false));
    }
    static InventoryItem add(IsoPlayer p,String ty,int id,int condition){
        var i=InventoryItemFactory.CreateItem("Base."+ty);check(i!=null,ty);i.setID(id);
        if(condition>=0)i.setCondition(condition);
        p.getInventory().AddItem(i);return i;
    }
    static void at(IsoPlayer p,IsoGridSquare s){
        p.setX(s.x+.5f);p.setY(s.y+.5f);p.setZ(s.z);p.setCurrent(s);
    }
    static void verifyPlayer(Path file,boolean removed,java.io.PrintStream out)throws Exception{
        var q=new IsoPlayer(IsoWorld.instance.currentCell,new SurvivorDesc(),8283,11667,0);
        var raw=ByteBuffer.wrap(Files.readAllBytes(file));q.load(raw,249,false);
        var inv=q.getInventory();var tool=inv.getItemWithID(7100);
        check(!raw.hasRemaining()&&tool!=null&&q.getPrimaryHandItem()==tool&&q.getSecondaryHandItem()==null,"native hands");
        check(tool.getCurrentUses()==(removed?6:8),"native fuel");
        check(inv.getItemWithID(7101)==null&&inv.getItemWithID(7102)==null&&inv.getItemWithID(7103)==null&&inv.getItemWithID(7104)==null,"consumed IDs");
        check(inv.getItemWithIDRecursiv(7105)!=null&&inv.getItemWithIDRecursiv(7105).getCondition()==8,"remaining fourth bar");
        if(inv.getItemWithID(7130)!=null){
            var outer=(InventoryContainer)inv.getItemWithID(7130);
            var inner=(InventoryContainer)outer.getInventory().getItemWithID(7131);
            check(inner!=null&&outer.getInventory().id==8130&&inner.getInventory().id==8131,"nested container identities");
            check(inner.getInventory().getItems().size()==1&&inner.getInventory().getItemWithID(7105)!=null,"untouched fourth bar ownership");
            check(outer.getInventory().getItems().size()==1,"outer bag retained only inner bag");
            out.println("NESTED native bag IDs 7130/7131 container IDs 8130/8131 untouched 7105");
        }
        check(inv.haveThisKeyId(7612)!=null&&inv.haveThisKeyId(7612).getID()==7121,"nested key");
        check(q.getWornItems().size()==2&&q.getWornItem(zombie.scripting.objects.ItemBodyLocation.EYES).getID()==7110
            &&q.getWornItem(zombie.scripting.objects.ItemBodyLocation.NOSE).getID()==7111,"worn IDs");
        int bars=0,sheets=0;
        for(var i:inv.getItems()){
            if(i.getFullType().equals("Base.MetalBar")&&i.getCondition()==1)bars++;
            if(i.getFullType().equals("Base.SheetMetal")&&i.getCondition()==5)sheets++;
        }
        check(bars==(removed?3:0)&&sheets==(removed?1:0),"returned items");
        check(q.getXp().getXP(PerkFactory.Perks.MetalWelding)==82f&&q.getPerkLevel(PerkFactory.Perks.MetalWelding)==1,"native welding XP");
        out.printf("REWRITE DOORS removed=%s fuel=%d bars=%d sheets=%d xp=82 worn=7110,7111 nested=7121 remainder=%d%n",removed,tool.getCurrentUses(),bars,sheets,raw.remaining());
    }
    static void verifyChunk(Path file,boolean removed,java.io.PrintStream out)throws Exception{
        var cell=IsoWorld.instance.currentCell;
        var ch=new IsoChunk(cell);ch.wx=WX;ch.wy=WY;ch.assignLoadID();
        var load=IsoChunk.class.getDeclaredMethod("LoadFromDiskOrBuffer",ByteBuffer.class);load.setAccessible(true);
        var raw=ByteBuffer.wrap(Files.readAllBytes(file));load.invoke(ch,raw);
        var sq=ch.getGridSquare(3,3,0);var cs=ch.getGridSquare(5,5,0);
        var ord=(IsoDoor)sq.getObjects().get(1);var built=(IsoThumpable)cs.getObjects().get(1);
        var denied=(IsoThumpable)ch.getGridSquare(5,1,0).getObjects().get(1);
        check(!ord.IsOpen()&&!built.IsOpen()&&ord.getNorth()&&!built.getNorth(),"native door state");
        check(ord.getKeyId()==7301&&built.isBarricadeAllowed()&&!denied.isBarricadeAllowed(),"native key/class flags");
        check(built.getHealth()==300&&built.getMaxHealth()==300,"native constructed health");
        check(sq.getObjects().size()==(removed?2:3)&&cs.getObjects().size()==(removed?2:3),"native object indices");
        if(!removed){
            var sheet=(IsoBarricade)sq.getObjects().get(2);var bars=(IsoBarricade)cs.getObjects().get(2);
            check(sheet.isMetal()&&sheet.getHealth()==2500&&sheet.getDir()==IsoDirections.N&&sheet.getSprite().name.equals("constructedobjects_01_27"),"native sheet");
            check(bars.isMetalBar()&&bars.getHealth()==2500&&bars.getDir()==IsoDirections.W&&bars.getSprite().name.equals("constructedobjects_01_55"),"native bars");
        }
        check(!raw.hasRemaining(),"native chunk trailing bytes: "+raw.remaining());
        out.printf("REWRITE CHUNK removed=%s length=%d remainder=%d doors=closed key=7301 thumpable=300 allowed=true denied=false%n",removed,raw.limit(),raw.remaining());
    }
    public static void main(String[] args)throws Exception{
        Path scratch=Path.of(args[0]).toAbsolutePath();
        ServerHarness.run(args[0],out->{
            Path save=scratch.resolve("Saves/Multiplayer/oracle");
            ByteBuffer b=ByteBuffer.allocate(64*1024*1024);
            var grid=IsoWorld.instance.getMetaGrid();grid.save(b);write(save.resolve("map_meta.bin"),b);
            grid.saveZone(b);write(save.resolve("map_zone.bin"),b);
            var cell=IsoWorld.instance.currentCell;
            GameServer.server=false;BodyProbe.load(cell);
            if(args.length==5){verifyPlayer(Path.of(args[1]),false,out);verifyPlayer(Path.of(args[2]),true,out);verifyChunk(Path.of(args[3]),false,out);verifyChunk(Path.of(args[4]),true,out);return;}
            var ch=new IsoChunk(cell);ch.wx=WX;ch.wy=WY;ch.assignLoadID();ch.setMinMaxLevel(0,0);
            var floor=IsoSpriteManager.instance.getSprite("blends_natural_01_0");
            for(int x=0;x<8;x++)for(int y=0;y<8;y++){
                var sq=IsoGridSquare.getNew(cell,null,WX*8+x,WY*8+y,0);
                for(int i=0;i<4;i++)if(sq.lighting[i]==null)sq.lighting[i]=new IsoGridSquare.Lighting();
                ch.setSquare(x,y,0,sq);sq.getObjects().add(new IsoObject(cell,sq,floor));
            }
            var sq=ch.getGridSquare(3,3,0);
            var ordinary=new IsoDoor(cell,sq,IsoSpriteManager.instance.getSprite("fixtures_doors_02_17"),true);
            ordinary.setLocked(false);ordinary.setLockedByKey(false,false);ordinary.setKeyId(7301);
            sq.getObjects().add(ordinary);sq.getSpecialObjects().add(ordinary);
            var cs=ch.getGridSquare(5,5,0);
            var built=new IsoThumpable(cell,cs,"carpentry_01_48","carpentry_01_50",false,null);
            built.setIsDoor(true);built.setCanBarricade(true);built.setIsThumpable(true);built.setMaxHealth(300);built.setHealth(300);
            cs.getObjects().add(built);cs.getSpecialObjects().add(built);
            var ns=ch.getGridSquare(5,1,0);
            var denied=new IsoThumpable(cell,ns,"carpentry_01_48","carpentry_01_50",false,null);
            denied.setIsDoor(true);denied.setCanBarricade(false);
            ns.getObjects().add(denied);ns.getSpecialObjects().add(denied);
            var actor=new IsoPlayer(cell,new SurvivorDesc(),8281,11665,0);
            var map=cell.getChunkMap(0);map.setInitialPos(WX,WY);map.ignore=false;
            IsoPlayer.numPlayers=1;ch.refs.add(map);check(map.setChunkDirect(ch,false),"attach private fixture chunk");
            for(int x=0;x<8;x++)for(int y=0;y<8;y++)ch.getGridSquare(x,y,0).RecalcAllWithNeighbours(true);
            check(ordinary.isBarricadeAllowed()&&built.isBarricadeAllowed()&&!denied.isBarricadeAllowed(),"original class admission");
            check(ordinary.getOppositeSquare()==ch.getGridSquare(3,2,0)&&built.getOppositeSquare()==ch.getGridSquare(4,5,0),"original opposite square");
            var tool=add(actor,"BlowTorch",7100,-1);tool.setCurrentUses(10);
            var sheet=add(actor,"SheetMetal",7101,5);
            InventoryItem[] bars={add(actor,"MetalBar",7102,4),add(actor,"MetalBar",7103,8),add(actor,"MetalBar",7104,8),add(actor,"MetalBar",7105,8)};
            var glasses=add(actor,"Glasses",7110,-1);var nose=add(actor,"NoseStud_Gold",7111,-1);
            actor.setWornItem(glasses.getBodyLocation(),glasses);actor.setWornItem(nose.getBodyLocation(),nose);
            var ring=(InventoryContainer)add(actor,"KeyRing",7120,-1);
            var nested=(Key)InventoryItemFactory.CreateItem("Base.Key1");nested.setID(7121);nested.setKeyId(7612);ring.getInventory().AddItem(nested);
            boolean bagged=args.length==2&&args[1].equals("nested");
            InventoryContainer outer=null,inner=null;
            if(bagged){
                outer=(InventoryContainer)add(actor,"Garbagebag",7130,-1);
                inner=(InventoryContainer)add(actor,"Plasticbag",7131,-1);
                outer.getInventory().id=8130;inner.getInventory().id=8131;
                actor.getInventory().Remove(inner);outer.getInventory().AddItem(inner);
                actor.getInventory().Remove(tool);outer.getInventory().AddItem(tool);
                actor.getInventory().Remove(sheet);outer.getInventory().AddItem(sheet);
                for(var bar:bars){actor.getInventory().Remove(bar);inner.getInventory().AddItem(bar);}
                check(actor.getInventory().getItemWithID(7100)==null&&actor.getInventory().getItemWithIDRecursiv(7100)==tool,"nested torch");
                check(inner.getInventory().getItemWithID(7105)==bars[3],"second depth ownership");
                Files.writeString(save.resolve("fixture_nested.txt"),"7130 7131 8130 8131");
            }
            actor.getXp().AddXP(PerkFactory.Perks.MetalWelding,70f,true,false,false);
            actor.getXp().addXpMultiplier(PerkFactory.Perks.MetalWelding,3f,1,1);
            at(actor,ch.getGridSquare(1,1,0));
            check(actor.getPrimaryHandItem()==null&&actor.getSecondaryHandItem()==null,"initial hands empty");
            actor.save(b,false);write(save.resolve("fixture_player.bin"),b);
            try(var conn=java.sql.DriverManager.getConnection("jdbc:sqlite:"+save.resolve("fixture_players.db"))){
                try(var q=conn.createStatement()){q.executeUpdate("CREATE TABLE localPlayers (id INTEGER PRIMARY KEY NOT NULL,name STRING,wx INTEGER,wy INTEGER,x FLOAT,y FLOAT,z FLOAT,worldversion INTEGER,data BLOB,isDead BOOLEAN)");}
                try(var q=conn.prepareStatement("INSERT INTO localPlayers VALUES(?,?,?,?,?,?,?,?,?,?)")){
                    q.setInt(1,1);q.setString(2,"Door Metal Player");q.setInt(3,WX);q.setInt(4,WY);q.setFloat(5,actor.getX());q.setFloat(6,actor.getY());q.setFloat(7,actor.getZ());q.setInt(8,249);q.setBytes(9,Files.readAllBytes(save.resolve("fixture_player.bin")));q.setBoolean(10,false);q.executeUpdate();
                }
            }
            // Initialize the original non-GL weather mask holders (the headless
            // server skips their constructor loop in WeatherFxMask.init).
            var maskField=zombie.iso.weather.fx.WeatherFxMask.class.getDeclaredField("playerMasks");
            maskField.setAccessible(true);
            var masks=(zombie.iso.weather.fx.WeatherFxMask.PlayerFxMask[])maskField.get(null);
            for(int i=0;i<masks.length;i++)if(masks[i]==null)masks[i]=new zombie.iso.weather.fx.WeatherFxMask.PlayerFxMask();
            // Actual original toggle produces the initial open leaf.
            at(actor,sq);ordinary.ToggleDoorActual(actor);check(ordinary.IsOpen(),"open original ordinary door");
            chunk(save.resolve("map/"+WX+"/"+WY+".bin"),ch);
            ordinary.ToggleDoorActual(actor);check(!ordinary.IsOpen(),"close original ordinary door");
            if(bagged){
                outer.getInventory().Remove(tool);actor.getInventory().AddItem(tool);
                outer.getInventory().Remove(sheet);actor.getInventory().AddItem(sheet);
            }
            actor.setPrimaryHandItem(tool);actor.setSecondaryHandItem(sheet);
            var sb=IsoBarricade.AddBarricadeToObject(ordinary,actor);
            check(sb!=null&&sb.getObjectIndex()==ordinary.getObjectIndex()+1,"owner-side order");
            var consumed=actor.getInventory().RemoveAll("SheetMetal",1);check(consumed.get(0)==sheet,"sheet identity");
            sb.addMetal(actor,sheet);tool.Use();actor.setSecondaryHandItem(null);
            actor.getXp().AddXP(PerkFactory.Perks.MetalWelding,6f,true,false,false);
            if(bagged){for(int i=0;i<3;i++){inner.getInventory().Remove(bars[i]);actor.getInventory().AddItem(bars[i]);}}
            at(actor,cs);actor.setSecondaryHandItem(bars[0]);
            var bb=IsoBarricade.AddBarricadeToObject(built,actor);
            var consumedBars=actor.getInventory().RemoveAll("MetalBar",3);check(consumedBars.get(0)==bars[0]&&consumedBars.get(1)==bars[1]&&consumedBars.get(2)==bars[2],"bar IDs");
            bb.addMetalBar(actor,bars[0]);tool.Use();actor.setSecondaryHandItem(null);
            actor.getXp().AddXP(PerkFactory.Perks.MetalWelding,6f,true,false,false);
            check(sb.getHealth()==2500&&bb.getHealth()==2500&&tool.getCurrentUses()==8,"metal health/fuel");
            out.printf("DOOR SHEET health=%d sprite=%s index=%d%n",sb.getHealth(),sb.getSprite().name,sb.getObjectIndex());
            out.printf("THUMPABLE BARS health=%d sprite=%s index=%d%n",bb.getHealth(),bb.getSprite().name,bb.getObjectIndex());
            for(var door:new BarricadeAble[]{ordinary,built}){var z=grid.getZoneAt(door.getSquare().x,door.getSquare().y,0);check(z!=null,"zone");z.setHaveConstruction(true);}
            grid.saveZone(b);write(save.resolve("fixture_zone_marked.bin"),b);
            chunk(save.resolve("fixture_doors_installed.bin"),ch);
            var rs=sb.removeMetal(null);check(rs.getCondition()==5,"sheet removal condition");actor.getInventory().AddItem(rs);tool.Use();
            var rb=bb.removeMetalBar(null);check(rb.getCondition()==1,"bar removal condition");actor.getInventory().AddItem(rb);
            for(int i=0;i<2;i++){var item=InventoryItemFactory.CreateItem("Base.MetalBar");item.setCondition(rb.getCondition());actor.getInventory().AddItem(item);}
            tool.Use();check(tool.getCurrentUses()==6&&!ordinary.isBarricaded()&&!built.isBarricaded(),"removal");
            chunk(save.resolve("fixture_doors_removed.bin"),ch);
            out.println("DOOR METAL original admission, open/close, owner-side order, installation/removal, fuel 10/8/6, XP 70/82, returned 5/1");
        });
    }
}
