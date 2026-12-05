import java.nio.ByteBuffer;
import java.util.HexFormat;
import zombie.inventory.InventoryItem;
import zombie.inventory.InventoryItemFactory;
import zombie.inventory.ItemContainer;
import zombie.inventory.types.Key;
import zombie.inventory.types.InventoryContainer;
import zombie.entity.components.attributes.Attribute;
import zombie.network.GameServer;

/** Real 42.21 key components, item framing, and keyring compression. */
public class KeyInventoryProbe {
    static Key key(String type, int id, int identity) {
        Key k = (Key)InventoryItemFactory.CreateItem(type);
        if (k == null) throw new AssertionError(type);
        k.setID(id);
        k.setKeyId(identity);
        return k;
    }
    static String bytes(ByteBuffer b) {
        return HexFormat.of().formatHex(b.array(), 0, b.position());
    }
    static String save(InventoryItem item) throws Exception {
        ByteBuffer b = ByteBuffer.allocate(65536);
        item.save(b, false);
        return bytes(b);
    }
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            GameServer.server = false;
            InventoryProbe.swapRand(17L);
            Key a = key("Base.Key1", 1111, 7341);
            out.println("KEY1 " + save(a));
            a.getAttributes().set(Attribute.OriginX, 8287);
            a.getAttributes().set(Attribute.OriginY, 11660);
            a.getAttributes().set(Attribute.OriginZ, -1);
            out.println("KEY1_ORIGIN " + save(a));
            ByteBuffer b = ByteBuffer.allocate(65536);
            a.saveWithSize(b, false);
            b.flip();
            InventoryItem restored = InventoryItem.loadItem(b, 249);
            if (!(restored instanceof Key k) || k.getKeyId() != 7341 || k.getAttributes().get(Attribute.OriginX) != 8287 || b.hasRemaining()) throw new AssertionError("native key restore");
            out.println("KEY1_RESTORED " + save(restored));
            Key c = key("Base.Key1", 2222, 7341);
            Key d = key("Base.Key1", 3333, 7341);
            ItemContainer ring = ((InventoryContainer)InventoryItemFactory.CreateItem("Base.KeyRing")).getInventory();
            ring.AddItem(c); ring.AddItem(d);
            b.clear(); ring.save(b);
            out.println("KEYRING_CONTENTS " + bytes(b));
            out.println("KEYRING_MATCH " + ring.haveThisKeyId(7341).getID() + " wrong=" + (ring.haveThisKeyId(7342) == null));
        });
    }
}
