import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import zombie.inventory.InventoryItem;
import zombie.inventory.InventoryItemFactory;
import zombie.inventory.types.HandWeapon;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;

/** Native v249 item frames from the actual game, including mutable combat wear. */
public final class CombatWearFixtureProbe {
    private static byte[] frame(InventoryItem item) throws Exception {
        var b = ByteBuffer.allocate(65536);
        item.saveWithSize(b, false);
        return Arrays.copyOf(b.array(), b.position());
    }

    public static void main(String[] args) throws Exception {
        Path scratch = Path.of(args[0]).toAbsolutePath();
        ServerHarness.run(args[0], out -> {
            Path save = scratch.resolve("Saves/Multiplayer/oracle");
            IsoPlayer player = null;
            if (args.length > 1 && args[1].equals("player")) {
                GameServer.server = false;
                BodyProbe.load(IsoWorld.instance.currentCell);
                player = new IsoPlayer(IsoWorld.instance.currentCell, new SurvivorDesc(), 8280, 11670, 0);
                InventoryItem shirt=InventoryItemFactory.CreateItem("Base.Tshirt_DefaultTEXTURE_TINT");
                shirt.setID(8099);player.getInventory().AddItem(shirt);
                player.setWornItem(zombie.scripting.objects.ItemBodyLocation.TSHIRT,shirt);
            }
            String[] types = {"Pistol", "9mmClip", "Hammer", "HuntingKnife", "Machete", "MeatCleaver", "Crowbar", "Plank"};
            for (int i = 0; i < types.length; i++) {
                String type = types[i];
                InventoryItem item = InventoryItemFactory.CreateItem("Base." + type);
                if (item == null) throw new AssertionError(type);
                item.setID(8100 + i);
                if (type.equals("Pistol")) {
                    HandWeapon gun = (HandWeapon)item;
                    gun.setContainsClip(true); gun.setCurrentAmmoCount(7);
                    gun.setRoundChambered(true); gun.setJammed(true);
                    gun.setCondition(6);
                } else if (type.equals("9mmClip")) {
                    item.setCurrentAmmoCount(11);
                } else {
                    item.setCondition(5);
                    if (item.hasHeadCondition()) item.setHeadCondition(3);
                    if (item.hasSharpness()) item.setSharpness(0.25f);
                    if (item.hasHeadCondition()) item.setTimesHeadRepaired(2);
                }
                byte[] raw = frame(item);
                Files.write(save.resolve("combat_" + type + ".bin"), raw);
                var input = ByteBuffer.wrap(raw);
                InventoryItem restored = InventoryItem.loadItem(input, 249);
                if (restored == null || input.hasRemaining()) throw new AssertionError(type + " native load");
                Files.write(save.resolve("combat_" + type + "_resaved.bin"), frame(restored));
                if (player != null) {
                    player.getInventory().AddItem(item);
                    if (type.equals("Pistol")) player.setPrimaryHandItem(item);
                    if (type.equals("Hammer")) player.setSecondaryHandItem(item);
                }
                out.println(type + " id=" + restored.getID() + " condition=" + restored.getCondition() + " ammo=" + restored.getCurrentAmmoCount()
                    + " head=" + restored.getHeadCondition() + " max=" + restored.getHeadConditionMax() + " repairs=" + restored.getTimesHeadRepaired()
                    + " sharpness=" + restored.getSharpness() + " model=" + restored.getModelIndex());
            }
            if (player != null) {
                var b=ByteBuffer.allocate(65536);
                player.save(b,false);
                Files.write(save.resolve("combat_player.bin"),Arrays.copyOf(b.array(),b.position()));
                if (args.length>2) {
                    var rewritten=new IsoPlayer(IsoWorld.instance.currentCell,new SurvivorDesc(),8280,11670,0);
                    var input=ByteBuffer.wrap(Files.readAllBytes(Path.of(args[2])));rewritten.load(input,249,false);
                    var inv=rewritten.getInventory();
                    HandWeapon pistol=(HandWeapon)inv.getItemWithID(8100);
                    var hammer=inv.getItemWithID(8102);var knife=inv.getItemWithID(8103);
                    if(input.hasRemaining()||pistol.getCurrentAmmoCount()!=6||!pistol.isContainsClip()||!pistol.isRoundChambered()||pistol.isJammed()
                        ||hammer.getHeadCondition()!=2||hammer.getTimesHeadRepaired()!=2||knife.getSharpness()!=0.125f
                        ||rewritten.getPrimaryHandItem()!=pistol||rewritten.getSecondaryHandItem()!=hammer
                        ||rewritten.getWornItems().size()!=1||rewritten.getWornItems().getItemByIndex(0).getID()!=8099)
                        throw new AssertionError("rewritten combat player state");
                    out.println("REWRITE combat player native references and wear OK");
                }
            }
        });
    }
}
