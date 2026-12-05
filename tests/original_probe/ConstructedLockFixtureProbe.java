import java.nio.ByteBuffer;
import java.nio.file.*;
import java.util.Arrays;
import java.util.zip.CRC32;
import zombie.iso.*;
import zombie.iso.objects.IsoThumpable;
import zombie.iso.sprite.IsoSpriteManager;
import zombie.inventory.*;
import zombie.inventory.types.Key;
import zombie.network.GameServer;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;

/** Original v249 constructed crate save at a controlled, synthetic floor square. */
public final class ConstructedLockFixtureProbe {
    static final int WX=1035,WY=1458,X=WX*8+3,Y=WY*8+3;
    static void write(Path p, ByteBuffer b)throws Exception{
        Files.createDirectories(p.getParent());
        Files.write(p,Arrays.copyOf(b.array(),b.position()));
    }
    static Key key(String type,int id){
        Key k=(Key)InventoryItemFactory.CreateItem("Base."+type);
        if(k==null)throw new AssertionError(type);
        k.setID(id);return k;
    }
    static void chunk(Path p,IsoChunk ch)throws Exception{
        write(p,ch.Save(ByteBuffer.allocate(1024*1024),new CRC32(),false));
    }
    public static void main(String[] args)throws Exception{
        Path scratch=Path.of(args[0]).toAbsolutePath();
        ServerHarness.run(args[0],out->{
            Path save=scratch.resolve("Saves/Multiplayer/oracle");
            var cell=IsoWorld.instance.currentCell;
            var ch=new IsoChunk(cell);
            ch.wx=WX;ch.wy=WY;ch.assignLoadID();ch.setMinMaxLevel(0,0);
            var floor=IsoSpriteManager.instance.getSprite("blends_natural_01_0");
            for(int x=0;x<8;x++)for(int y=0;y<8;y++){
                var sq=IsoGridSquare.getNew(cell,null,WX*8+x,WY*8+y,0);
                ch.setSquare(x,y,0,sq);
                sq.getObjects().add(new IsoObject(cell,sq,floor));
            }
            var sq=ch.getGridSquare(3,3,0);
            var crate=new IsoThumpable(cell,sq,"carpentry_01_19",false);
            crate.setIsContainer(true);
            crate.setCanBeLockByPadlock(true);
            crate.setIsThumpable(true);
            crate.setBlockAllTheSquare(true);
            crate.setMaxHealth(500);crate.setHealth(500);
            sq.getObjects().add(crate);sq.getSpecialObjects().add(crate);
            var item=key("Key1",41001);item.setKeyId(9876);
            crate.getContainer().AddItem(item);
            ByteBuffer b=ByteBuffer.allocate(1024*1024);
            crate.getContainer().save(b);write(save.resolve("fixture_crate_inventory.bin"),b);
            b.clear();
            Key pad=key("Padlock",41002);pad.setKeyId(7341);pad.setNumberOfKey(2);
            Key code=key("CombinationPadlock",41003);
            Key match=key("KeyPadlock",41004);match.setKeyId(7341);
            for(Key k:new Key[]{pad,code,match}){
                b.clear();k.save(b,false);write(save.resolve("fixture_"+k.getType()+".bin"),b);
                out.printf("ITEM %s id=%d key=%d count=%d bytes=%d%n",k.getFullType(),k.getID(),k.getKeyId(),k.getNumberOfKey(),b.position());
            }
            out.printf("CRATE %d,%d,0 chunk=%d,%d index=%d sprite=%s id=%d capacity=%d%n",X,Y,WX,WY,sq.getObjects().indexOf(crate),crate.getSprite().name,crate.getSprite().getID(),crate.getContainer().capacity);
            out.println("SAME_REACH "+sq.canReachTo(sq));
            chunk(save.resolve("map/"+WX+"/"+WY+".bin"),ch);
            GameServer.server=false;
            // Server squares have only lighting[0]; local save reads all four.
            for(int lx=0;lx<8;lx++)for(int ly=0;ly<8;ly++){
                var s=ch.getGridSquare(lx,ly,0);
                for(int i=0;i<s.lighting.length;i++)if(s.lighting[i]==null)s.lighting[i]=new IsoGridSquare.Lighting();
            }
            crate.setLockedByPadlock(true);crate.setKeyId(7341);
            chunk(save.resolve("fixture_padlocked_chunk.bin"),ch);
            crate.setLockedByPadlock(false);crate.setKeyId(-1);crate.setLockedByCode(321);
            chunk(save.resolve("fixture_code_chunk.bin"),ch);
            out.println("CHUNKS unlocked/keyed/code written");
            BodyProbe.load(cell);
            IsoPlayer p=new IsoPlayer(cell,new SurvivorDesc(),X,Y,0);
            crate.setLockedByCode(0);crate.setLockedByPadlock(true);crate.setKeyId(7341);
            if(crate.getKeyId()!=7341)throw new AssertionError("crate key not assigned");
            out.println("ADMISSION no_key="+crate.isLockedToCharacter(p));
            if(!crate.isLockedToCharacter(p))throw new AssertionError("missing key admitted");
            Key wrong=key("KeyPadlock",41005);wrong.setKeyId(7342);p.getInventory().AddItem(wrong);
            if(!crate.isLockedToCharacter(p))throw new AssertionError("wrong key admitted");
            out.println("ADMISSION wrong_key=true");
            if(p.getInventory().AddItem(match)!=match||match.getContainer()!=p.getInventory()||p.getInventory().haveThisKeyId(7341)!=match)throw new AssertionError("key ownership");
            out.println("ADMISSION matching_key="+crate.isLockedToCharacter(p));
            if(crate.isLockedToCharacter(p))throw new AssertionError("matching key rejected");
            var ring=(zombie.inventory.types.InventoryContainer)InventoryItemFactory.CreateItem("Base.KeyRing");
            ring.setID(41006);p.getInventory().AddItem(ring);ring.getInventory().AddItem(match);
            if(match.getContainer()!=ring.getInventory()||p.getInventory().haveThisKeyId(7341)!=match||crate.isLockedToCharacter(p))throw new AssertionError("nested key rejected");
            out.println("ADMISSION nested_key=false");
            crate.setLockedByPadlock(false);crate.setLockedByCode(321);
            out.println("ADMISSION code_with_key="+crate.isLockedToCharacter(p));
            if(!crate.isLockedToCharacter(p))throw new AssertionError("code admitted with key");
        });
    }
}
