import java.nio.ByteBuffer;
import java.nio.file.*;
import java.util.Arrays;
import java.util.zip.CRC32;
import zombie.iso.*;
import zombie.iso.objects.*;
import zombie.iso.sprite.IsoSpriteManager;
import zombie.inventory.*;
import zombie.inventory.types.DrainableComboItem;
import zombie.network.GameServer;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;

public final class MetalBarricadeFixtureProbe {
    static void check(boolean b,String what){if(!b)throw new AssertionError(what);}
    static void chunk(Path p,IsoChunk ch)throws Exception{
        var b=ch.Save(ByteBuffer.allocate(1024*1024),new CRC32(),false);
        Files.write(p,Arrays.copyOf(b.array(),b.position()));
    }
    public static void main(String[] args)throws Exception{
        Path scratch=Path.of(args[0]).toAbsolutePath();
        ServerHarness.run(args[0],out->{
            Path save=scratch.resolve("Saves/Multiplayer/oracle");
            var cell=IsoWorld.instance.currentCell;
            var ch=new IsoChunk(cell);
            ch.wx=1035;ch.wy=1458;ch.assignLoadID();ch.setMinMaxLevel(0,0);
            var floor=IsoSpriteManager.instance.getSprite("blends_natural_01_0");
            GameServer.server=false;
            for(int x=0;x<8;x++)for(int y=0;y<8;y++){
                var sq=IsoGridSquare.getNew(cell,null,ch.wx*8+x,ch.wy*8+y,0);
                for(int i=0;i<4;i++)if(sq.lighting[i]==null)sq.lighting[i]=new IsoGridSquare.Lighting();
                ch.setSquare(x,y,0,sq);sq.getObjects().add(new IsoObject(cell,sq,floor));
            }
            var sq=ch.getGridSquare(3,3,0);
            var win=new IsoWindow(cell,sq,IsoSpriteManager.instance.getSprite("fixtures_windows_01_1"),true);
            sq.getObjects().add(win);sq.getSpecialObjects().add(win);
            BodyProbe.load(cell);
            var p=new IsoPlayer(cell,new SurvivorDesc(),8283,11667,0);
            var inv=p.getInventory();
            var torch=(DrainableComboItem)InventoryItemFactory.CreateItem("Base.BlowTorch");
            var first=InventoryItemFactory.CreateItem("Base.SheetMetal");
            var material=InventoryItemFactory.CreateItem("Base.SheetMetal");
            torch.setID(42001);first.setID(42002);material.setID(42003);
            inv.AddItem(torch);inv.AddItem(first);inv.AddItem(material);
            material.setCondition(material.getConditionMax()/2);
            p.setPrimaryHandItem(torch);p.setSecondaryHandItem(material);
            int uses=torch.getCurrentUses();
            out.printf("ITEM torch=%s uses=%d sheet=%s condition=%d/%d strength=%s%n",torch.getClass().getSimpleName(),uses,material.getClass().getSimpleName(),material.getCondition(),material.getConditionMax(),p.getMetalBarricadeStrengthMod());
            chunk(save.resolve("fixture_before.bin"),ch);
            var b=IsoBarricade.AddBarricadeToObject(win,p);
            check(b!=null,"barricade creation");
            var consumed=inv.RemoveAll("SheetMetal",1);
            check(consumed.size()==1&&consumed.get(0)==first&&material.getContainer()==inv,"original RemoveAll order");
            first.setCondition(material.getCondition());b.addMetal(p,first);torch.Use();
            check(torch.getCurrentUses()==uses-1,"torch use");
            check(b.isMetal()&&b.getObjectIndex()==win.getObjectIndex()+1,"metal object order");
            int health=b.getHealth();
            out.printf("ADD health=%d sprite=%s index=%d torch=%d consumed=%d remaining=%d%n",health,b.getSprite().name,b.getObjectIndex(),torch.getCurrentUses(),first.getID(),material.getID());
            check(IsoBarricade.AddBarricadeToObject(win,p)==b,"existing side");
            b.addMetal(p,material);check(b.getHealth()==health,"duplicate add no change");
            chunk(save.resolve("fixture_sheet.bin"),ch);
            var reload=new IsoChunk(cell);reload.wx=ch.wx;reload.wy=ch.wy;reload.assignLoadID();
            var load=IsoChunk.class.getDeclaredMethod("LoadFromDiskOrBuffer",ByteBuffer.class);load.setAccessible(true);
            load.invoke(reload,ByteBuffer.wrap(Files.readAllBytes(save.resolve("fixture_sheet.bin"))));
            var loaded=(IsoBarricade)reload.getGridSquare(3,3,0).getObjects().get(b.getObjectIndex());
            check(loaded.isMetal()&&loaded.getHealth()==health&&loaded.getSprite().name.equals(b.getSprite().name),"native reload");
            out.println("RELOAD health="+loaded.getHealth()+" sprite="+loaded.getSprite().name);
            var returned=b.removeMetal(null);check(returned!=null,"remove sheet");
            inv.AddItem(returned);torch.Use();
            check(torch.getCurrentUses()==uses-2&&!sq.getObjects().contains(b),"remove result");
            out.printf("REMOVE type=%s condition=%d/%d torch=%d%n",returned.getFullType(),returned.getCondition(),returned.getConditionMax(),torch.getCurrentUses());
            chunk(save.resolve("fixture_removed.bin"),ch);
        });
    }
}
