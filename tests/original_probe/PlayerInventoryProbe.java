import java.io.PrintStream;
import java.util.Map;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.characters.Moodles.Moodle;
import zombie.inventory.InventoryItem;
import zombie.inventory.InventoryItemFactory;
import zombie.inventory.ItemContainer;
import zombie.iso.IsoCell;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;
import zombie.scripting.objects.CharacterTrait;
import zombie.scripting.objects.MoodleType;

/** Ordinary local player's main inventory and parentless container operations, with explicit IDs. */
public final class PlayerInventoryProbe {
    static String f(float value) { return Integer.toHexString(Float.floatToRawIntBits(value)); }
    static int b(boolean value) { return value ? 1 : 0; }

    static InventoryItem item(String type, int id, float weight) {
        InventoryItem item = InventoryItemFactory.CreateItem(type);
        if (item == null) throw new IllegalStateException("Missing item script: " + type);
        item.id = id;
        weight(item, weight);
        return item;
    }

    static void weight(InventoryItem item, float value) {
        item.setActualWeight(value);
        item.setWeight(value);
        item.setCustomWeight(true);
    }

    static final class Fixture {
        final PrintStream out;
        final IsoPlayer player;
        final Moodle heavy;
        final ItemContainer main, box, floor;
        final InventoryItem a, b, c;

        Fixture(PrintStream out, IsoPlayer player) throws Exception {
            this.out = out;
            this.player = player;
            main = player.getInventory();
            if (main.getParent() != player || !main.isEmpty()) {
                throw new IllegalStateException("Expected empty character-owned main inventory");
            }
            heavy = (Moodle) ((Map<?, ?>) BodyProbe.g(player.getMoodles(), "moodles")).get(MoodleType.HEAVY_LOAD);
            box = new ItemContainer("crate", null, null);
            box.setCapacity(5);
            floor = new ItemContainer("floor", null, null);
            floor.setCapacity(10);
            // Same ID but different object/type/weight distinguishes duplicate handling from identity.
            a = item("Base.Bandage", 101, 3.125f);
            b = item("Base.BandageDirty", 101, 2.5f);
            c = item("Base.BookAiming1", 103, 6.25f);
            for (InventoryItem item : new InventoryItem[]{a, b, c}) {
                out.println("ITEM " + alias(item) + " " + item.id + " " + item.getFullType() + " " +
                    item.getCategory() + " " + f(item.getUnequippedWeight()));
            }
        }

        String alias(InventoryItem item) {
            if (item == null) return "-";
            if (item == a) return "a";
            if (item == b) return "b";
            if (item == c) return "c";
            throw new IllegalStateException("Unexpected item: " + item.getFullType());
        }

        String owner(ItemContainer container) {
            if (container == null) return "-";
            if (container == main) return "M";
            if (container == box) return "B";
            if (container == floor) return "F";
            throw new IllegalStateException("Unexpected container");
        }

        String items(ItemContainer container) {
            if (container.isEmpty()) return "-";
            StringBuilder s = new StringBuilder();
            for (InventoryItem item : container.getItems()) {
                if (s.length() != 0) s.append(',');
                s.append(alias(item));
            }
            return s.toString();
        }

        int heavyLevel() {
            heavy.Update();
            return player.getMoodles().getMoodleLevel(MoodleType.HEAVY_LOAD);
        }

        void state(String label) {
            out.println("STATE " + label + " " + player.getMaxWeight() + " " + f(player.getInventoryWeight()) + " " +
                heavyLevel() + " " + items(main) + " " + items(box) + " " + items(floor) + " " +
                owner(a.getContainer()) + " " + owner(b.getContainer()) + " " + owner(c.getContainer()));
        }

        void add(String label, ItemContainer dest, InventoryItem item) {
            InventoryItem result = dest.AddItem(item);
            out.println("ADD " + label + " " + owner(dest) + " " + alias(item) + " " + alias(result));
            state(label);
        }

        void check(String label, ItemContainer dest, InventoryItem item) {
            out.println("CHECK " + label + " " + owner(dest) + " " + alias(item) + " " + dest.getCapacity() + " " +
                dest.getEffectiveCapacity(player) + " " + f(dest.getMaxWeight()) + " " + f(dest.getContentsWeight()) + " " +
                f(dest.getCapacityWeight()) + " " + f(dest.getAvailableWeightCapacity()) + " " +
                f(dest.getFreeCapacity(player)) + " " + b(dest.isFull(player)) + " " + b(dest.isItemAllowed(item)) + " " +
                b(dest.hasRoomFor(player, item)) + " " + b(dest.hasRoomFor(player, item.getUnequippedWeight())) + " " +
                b(dest.contains(item)) + " " + b(dest.containsID(item.id)) + " " + b(dest.isRemoveItemAllowed(item)));
        }

        void run() {
            state("initial");
            check("initial", main, a);
            check("initial", box, a);
            add("box_a", box, a);
            add("take_a", main, a); // Implicit removal from the previous container.
            add("box_b", box, b);
            check("duplicate", main, b);
            add("duplicate", main, b); // Returns a and leaves b in box.
            main.Remove(b); // Identity mismatch: b's owner is unchanged.
            state("remove_alias");
            add("repeat", main, a);
            add("take_c", main, c);
            check("overweight", main, b);
            check("too_big", box, c);
            box.setOnlyAcceptCategory("lItErAtUrE");
            check("category_reject", box, b);
            check("category_accept", box, c);
            // AddItem(InventoryItem) is a primitive and deliberately does not perform either check.
            add("unchecked_big", box, c);
            check("overfull", box, a);
            add("to_floor", floor, a);
            add("take_b", main, b);
            check("after_transfer", main, a);
            box.Remove(c);
            state("remove_c");
            box.setOnlyAcceptCategory(null);
            add("box_a_again", box, a);
            for (int n = 0; n < 4; n++) {
                player.getCharacterTraits().set(CharacterTrait.ORGANIZED, (n & 1) != 0);
                player.getCharacterTraits().set(CharacterTrait.DISORGANIZED, (n & 2) != 0);
                String label = "traits" + n;
                check(label, main, c);
                check(label, box, b);
                check(label, floor, c);
            }
            player.getCharacterTraits().set(CharacterTrait.ORGANIZED, false);
            player.getCharacterTraits().set(CharacterTrait.DISORGANIZED, false);
            main.Remove(b);
            box.Remove(a);
            state("empty");

            // The main inventory's capacity is independent of character maxWeight; exercise both.
            main.AddItem(a);
            float[] weights = {7.99f, 8f, 8.01f, 9.99f, 10f, 10.01f, 11.99f, 12f, 12.01f,
                13.99f, 14f, 14.01f, 49.994f, 49.995f, 49.996f, 50f, 50.01f, 60f};
            for (int n = 0; n < weights.length; n++) {
                weight(a, weights[n]);
                out.println("WEIGHT " + n + " " + f(a.getActualWeight()) + " " + player.getMaxWeight() + " " +
                    f(player.getInventoryWeight()) + " " + heavyLevel() + " " + main.getCapacity() + " " +
                    f(main.getFreeCapacity(player)) + " " + f(main.getAvailableWeightCapacity()) + " " +
                    b(main.isFull(player)) + " " + b(main.hasRoomFor(player, 0f)));
            }
        }
    }

    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell = IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            IsoPlayer player = new IsoPlayer(cell, new SurvivorDesc(), 8280, 11670, 0);
            GameServer.server = false;
            player.setCurrent(null);
            new Fixture(out, player).run();
        });
    }
}
