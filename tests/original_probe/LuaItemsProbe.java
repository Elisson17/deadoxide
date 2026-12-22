import java.io.PrintStream;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import se.krka.kahlua.luaj.compiler.LuaCompiler;
import zombie.Lua.LuaManager;
import zombie.ZomboidFileSystem;
import zombie.characters.IsoPlayer;
import zombie.inventory.ItemContainer;
import zombie.inventory.types.InventoryContainer;
import zombie.iso.IsoCell;
import zombie.iso.IsoWorld;

/**
 * luaitems: what Lua does to a player's items. The ORIGINAL loads player 1 of PZ_SAVE, gives it bags in bags, food,
 * tools and drainables, saves it back into the scratch copy of players.db and loads that again; then the script
 * args[2] runs on it. pz-dump luaitems loads the same players.db in a Lua session and runs the same script. The output
 * is what the script passes to its global `emit`.
 */
public final class LuaItemsProbe {
    static void fill(ItemContainer c, String... types) {
        for (String type : types)
            if (c.AddItem(type) == null) throw new IllegalStateException("no item " + type);
    }

    static ItemContainer bag(ItemContainer c, String type) {
        return ((InventoryContainer) c.AddItem(type)).getInventory();
    }

    public static void main(String[] args) {
        try {
            run(args);
        } catch (Throwable failure) {
            failure.printStackTrace(System.err);
            System.exit(1);
        }
    }

    static void run(String[] args) throws Exception {
        PrintStream result = System.out;
        System.setOut(System.err);
        zombie.core.Core.soundDisabled = true; // -nosound: the DummyCharacterSoundEmitter
        IsoPlayer player = SavePlayerProbe.load(args);
        // what GameLoadingState does for a world: the hands register entities; the server Lua has AcceptItemFunction
        zombie.entity.GameEntityManager.Init(IsoWorld.getWorldVersion());
        LuaManager.LoadDirBase("server");
        zombie.ZomboidGlobals.Load();
        PlayerInitProbe.seed(42L);
        ItemContainer inv = player.getInventory();
        fill(inv, "Base.Axe", "Base.Hammer", "Base.KitchenKnife", "Base.Apple", "Base.Apple", "Base.Battery");
        ItemContainer school = bag(inv, "Base.Bag_Schoolbag");
        fill(school, "Base.Apple", "Base.Nails", "Base.Nails", "Base.Screwdriver");
        ItemContainer fanny = bag(school, "Base.Bag_FannyPackFront");
        fill(fanny, "Base.Pencil", "Base.Apple", "Base.Battery");
        fill(bag(inv, "Base.Bag_FannyPackFront"), "Base.Pen");
        fill(inv, "Base.Book", "Base.Nails");
        inv.AddItem("Base.KitchenKnife").setBroken(true);
        // for the timed actions: foods in several states, clothes, lights
        fill(inv, "Base.Steak", "Base.Egg", "Base.LemonGrass", "Base.Millipede", "Base.BerryGeneric1", "Base.CigaretteSingle",
            "Base.MayonnaiseFull", "Base.Lighter", "Base.HandTorch", "Base.Hat_BaseballCap", "Base.Shoes_Black",
            "Base.Shirt_FormalWhite", "Base.Glasses", "Base.Glasses_Eyepatch_Left", "Base.BaseballBat", "Base.Orange");
        ((zombie.inventory.types.Food) inv.AddItem("Base.Steak")).setAge(20.0F);
        ((zombie.inventory.types.Food) inv.AddItem("Base.Steak")).setCooked(true);
        zombie.inventory.types.Food burnt = (zombie.inventory.types.Food) inv.AddItem("Base.Steak");
        burnt.setCooked(true);
        burnt.setBurnt(true);
        ((zombie.inventory.types.Food) inv.AddItem("Base.BerryGeneric1")).setPoisonPower(12);

        ByteBuffer bytes = ByteBuffer.allocate(1 << 20);
        player.save(bytes);
        bytes.flip();
        byte[] data = new byte[bytes.remaining()];
        bytes.get(data);
        Path db = Path.of(ZomboidFileSystem.instance.getCurrentSaveDir()).resolve("players.db");
        try (var connection = java.sql.DriverManager.getConnection("jdbc:sqlite:" + db);
             var update = connection.prepareStatement("UPDATE localPlayers SET data=?, worldversion=? WHERE id=1")) {
            update.setBytes(1, data);
            update.setInt(2, IsoWorld.getWorldVersion());
            if (update.executeUpdate() != 1) throw new IllegalStateException("players.db not updated");
        }
        player = new IsoPlayer(IsoCell.getInstance());
        IsoPlayer.setInstance(player);
        IsoPlayer.players[0] = player;
        PlayerInitProbe.seed(1L);
        player.load(ByteBuffer.wrap(data), IsoWorld.getWorldVersion());

        StringBuilder out = new StringBuilder();
        LuaManager.env.rawset("emit", (se.krka.kahlua.vm.JavaFunction) (frame, n) -> {
            out.append(frame.get(0)).append('\n');
            return 0;
        });
        var script = LuaCompiler.loadstring(Files.readString(Path.of(args[2])), "luaitems", LuaManager.env);
        Object[] r = LuaManager.caller.pcall(LuaManager.thread, script);
        if (r[0] != Boolean.TRUE) out.append("ERROR ").append(r[1]).append('\n');
        result.print(out);
        result.flush();
        Runtime.getRuntime().halt(0);
    }
}
