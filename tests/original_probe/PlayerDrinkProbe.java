import java.io.PrintStream;
import java.util.Random;
import zombie.core.Core;
import zombie.core.random.Rand;
import zombie.core.random.RandAbstract;
import zombie.core.random.RandStandard;
import zombie.characters.CharacterStat;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.characters.BodyDamage.BodyDamage;
import zombie.characters.BodyDamage.Nutrition;
import zombie.entity.components.fluids.Fluid;
import zombie.entity.components.fluids.FluidConsume;
import zombie.entity.components.fluids.FluidContainer;
import zombie.entity.components.fluids.SealedFluidProperties;
import zombie.inventory.InventoryItem;
import zombie.inventory.InventoryItemFactory;
import zombie.iso.IsoCell;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;

/** Actual pure Water FluidContainer/FluidConsume and local-player DrinkFluid. */
public final class PlayerDrinkProbe {
    static final CharacterStat[] STATS = {
        CharacterStat.THIRST, CharacterStat.HUNGER, CharacterStat.ENDURANCE,
        CharacterStat.STRESS, CharacterStat.FATIGUE, CharacterStat.BOREDOM,
        CharacterStat.UNHAPPINESS, CharacterStat.FOOD_SICKNESS,
        CharacterStat.POISON, CharacterStat.PAIN, CharacterStat.INTOXICATION
    };
    static String f(float value) { return Integer.toHexString(Float.floatToRawIntBits(value)); }
    static int b(boolean value) { return value ? 1 : 0; }
    static String fields(float... values) {
        StringBuilder s = new StringBuilder();
        for (float v : values) s.append(" ").append(f(v));
        return s.toString();
    }
    static String props(SealedFluidProperties p) {
        return fields(p.getThirstChange(), p.getHungerChange(), p.getEnduranceChange(),
            p.getStressChange(), p.getFatigueChange(), p.getUnhappyChange(),
            p.getCalories(), p.getCarbohydrates(), p.getProteins(), p.getLipids(),
            p.getAlcohol(), p.getPoison(), p.getPainReduction(), p.getFluReduction()) +
            " " + p.getFoodSicknessChange();
    }
    static void state(PrintStream out, IsoPlayer p, InventoryItem item, String label) {
        FluidContainer c = item.getFluidContainer();
        StringBuilder stats = new StringBuilder();
        for (CharacterStat stat : STATS) stats.append(" ").append(f(p.getStats().get(stat)));
        Nutrition n = p.getNutrition();
        BodyDamage body = p.getBodyDamage();
        out.println("PLAYER " + label + stats + fields(n.getCalories(), n.getCarbohydrates(),
            n.getProteins(), n.getLipids(), body.getHealthFromFoodTimer(), body.getPainReduction(),
            body.getColdReduction()));
        out.println("WATER " + label + fields(c.getCapacity(), c.getAmount(),
            c.getSpecificFluidAmount(Fluid.Water), c.getFreeCapacity(), c.getFilledRatio(),
            c.getRatioForFluid(Fluid.Water)) + " " + b(c.isEmpty()) + " " + b(c.isFull()) +
            " " + b(c.isPrimaryFluid(Fluid.Water)) + " " + b(c.isTainted()) + props(c.getProperties()));
        out.println("ITEM " + label + " " + item.getFullType() + " " +
            b(item.getContainer() == p.getInventory()) + " " + p.getInventory().getItems().size() +
            fields(item.getWeight(), item.getActualWeight(), item.getContentsWeight(),
                item.getUnequippedWeight(), p.getInventoryWeight()));
    }
    static InventoryItem fixture(PrintStream out, IsoPlayer p, String name, int mode, float amount) {
        p.getInventory().clear();
        float[] stats = { .8f, .65f, .6f, .4f, .5f, 45f, 55f, 4f, 3f, 2f, 1f };
        if (mode == 1) stats[0] = .01f;
        if (mode == 2) stats[0] = 1f;
        for (int i = 0; i < STATS.length; i++) p.getStats().set(STATS[i], stats[i]);
        Nutrition n = p.getNutrition();
        n.setCalories(123.5f);
        n.setCarbohydrates(-20.25f);
        n.setProteins(5.125f);
        n.setLipids(10.5f);
        BodyDamage body = p.getBodyDamage();
        body.setHealthFromFoodTimer(mode == 2 ? 11000.75f : 123.75f);
        body.setPainReduction(.25f);
        body.setColdReduction(.5f);

        InventoryItem item = InventoryItemFactory.CreateItem("Base." + name);
        if (item == null || item.getFluidContainer() == null)
            throw new IllegalStateException("missing component for " + name);
        if (p.getInventory().AddItem(item) != item) throw new IllegalStateException("failed insert");
        FluidContainer c = item.getFluidContainer();
        // amount < 0 denotes untouched deterministic script factory contents.
        if (amount >= 0f) {
            c.Empty();
            c.addFluid(Fluid.Water, amount);
        }
        if (!c.isEmpty() && (!c.isPrimaryFluid(Fluid.Water) || c.isTainted() ||
            c.getRatioForFluid(Fluid.Water) != 1f))
            throw new IllegalStateException("not pure water: " + name);
        state(out, p, item, "before");
        return item;
    }
    static void drink(PrintStream out, IsoPlayer p, String name, int mode, float amount, float... portions) {
        out.println("CASE drink " + name + " " + mode + " " + f(amount) + " " + portions.length);
        InventoryItem item = fixture(out, p, name, mode, amount);
        for (int i = 0; i < portions.length; i++) {
            if (item.getFluidContainer().isEmpty()) throw new IllegalStateException("empty before drink");
            boolean ok = p.DrinkFluid(item, portions[i]);
            out.println("DRINK " + i + " " + f(portions[i]) + " " + b(ok));
            state(out, p, item, "after" + i);
        }
    }
    static void remove(PrintStream out, IsoPlayer p, float amount, float... requests) {
        out.println("CASE remove WaterBottle 0 " + f(amount) + " " + requests.length);
        InventoryItem item = fixture(out, p, "WaterBottle", 0, amount);
        for (int i = 0; i < requests.length; i++) {
            FluidConsume c = item.getFluidContainer().removeFluid(requests[i], true);
            out.println("CONSUME " + i + " " + f(requests[i]) + " " + f(c.getAmount()) +
                " " + c.getPoisonEffect().getLevel() + props(c));
            c.release();
            state(out, p, item, "after" + i);
        }
    }
    static void seed(long seed) throws Exception {
        BodyProbe.set(RandStandard.INSTANCE, RandAbstract.class, "rand", new Random(seed));
        BodyProbe.set(RandStandard.INSTANCE, RandAbstract.class, "id", 0);
    }
    static int draws() throws Exception {
        return (Integer)BodyProbe.g(RandStandard.INSTANCE, "id");
    }
    static void factory(PrintStream out) throws Exception {
        for (String name : new String[]{"WaterBottle", "WaterBottleEmpty", "Sportsbottle", "Canteen", "CanteenMilitaryFull"}) {
            for (long s : new long[]{0, 1, 42, 12345, 987654321}) {
                seed(s);
                InventoryItem item = InventoryItemFactory.CreateItem("Base." + name);
                FluidContainer c = item.getFluidContainer();
                out.println("FACTORY " + name + " " + s + " " + draws() + " " + item.id + " " + item.getModelIndex() + " " +
                    (c.getPrimaryFluid() == null ? "-" : c.getPrimaryFluid().getFluidTypeString()) +
                    fields(c.getCapacity(), c.getAmount(), c.getPrimaryFluidAmount(), c.getProperties().getThirstChange()) + " " + Rand.Next(1000000));
            }
        }
    }
    static void auto(PrintStream out, IsoPlayer p, String label, boolean carbonated, float a, float b, float thirst) throws Exception {
        p.getInventory().clear();
        seed(0);
        InventoryItem first = InventoryItemFactory.CreateItem("Base.WaterBottle");
        if (carbonated) {
            if (first.getFluidContainer().getPrimaryFluid() != Fluid.CarbonatedWater || a != 1f)
                throw new IllegalStateException("expected seeded full carbonated bottle");
        } else {
            first.getFluidContainer().Empty();
            first.getFluidContainer().addFluid(Fluid.Water, a);
        }
        InventoryItem second = InventoryItemFactory.CreateItem("Base.WaterBottle");
        second.getFluidContainer().Empty();
        second.getFluidContainer().addFluid(Fluid.Water, b);
        p.getInventory().AddItem(first);
        p.getInventory().AddItem(second);
        p.getStats().set(CharacterStat.THIRST, thirst);
        p.getBodyDamage().setHealthFromFoodTimer(123.75f);
        Core.getInstance().setOptionAutoDrink(true);
        p.setAsleep(false);
        int before = draws();
        p.autoDrink();
        out.println("AUTO " + label + fields(p.getStats().get(CharacterStat.THIRST), first.getFluidContainer().getAmount(),
            second.getFluidContainer().getAmount(), p.getBodyDamage().getHealthFromFoodTimer()) + " " + (draws() - before));
        // A snapped-full removal can leave a negative raw amount. The same
        // bottle remains the first water source; the next bottle is untouched.
        if (label.equals("snap")) {
            p.getBodyDamage().setHealthFromFoodTimer(123.75f);
            before = draws();
            p.autoDrink();
            out.println("AUTO residue" + fields(p.getStats().get(CharacterStat.THIRST), first.getFluidContainer().getAmount(),
                second.getFluidContainer().getAmount(), p.getBodyDamage().getHealthFromFoodTimer()) + " " + (draws() - before));
        }
    }
    public static void main(String[] args) throws Exception {
        ServerHarness.run(args[0], out -> {
            IsoCell cell = IsoWorld.instance.currentCell;
            BodyProbe.load(cell);
            IsoPlayer p = new IsoPlayer(cell, new SurvivorDesc(), 8280, 11670, 0);
            GameServer.server = false;
            IsoPlayer.setInstance(p);
            p.setCurrent(null);
            p.setAsleep(false);
            p.setGhostMode(false);
            out.println("WATER_PROPERTIES" + props(Fluid.Water.getProperties()));
            for (float portion : new float[]{1f, .5f, .25f, .1f, .3f, .95f, 1f/3f}) {
                drink(out, p, "WaterBottle", 0, 1f, portion);
                drink(out, p, "CanteenMilitaryFull", 0, -1f, portion);
            }
            drink(out, p, "WaterBottle", 0, .7f, .1f, .3f, 1f/3f, 1f);
            drink(out, p, "WaterBottle", 1, .8f, .25f);
            drink(out, p, "WaterBottle", 2, .8f, 1f);
            drink(out, p, "WaterBottle", 0, 2f, .5f);
            for (float amount : new float[]{.9989f, .999f, .9995f, .99995f}) {
                drink(out, p, "WaterBottle", 0, amount, .5f);
                drink(out, p, "WaterBottle", 0, amount, 1f);
            }
            // Direct removeFluid tests: clamping and strict epsilon cleanup.
            remove(out, p, 0f, 0f, .2f); // explicitly empty: initial bottle fluid is randomized
            remove(out, p, .5f, -1f, 0f, .2f, 2f, .2f);
            remove(out, p, .0001f, 0f, .00000001f);
            remove(out, p, .00010001f, .000000001f);
            remove(out, p, .00009999f, .000000001f);
            remove(out, p, .9995f, .5f, 1f);
            factory(out);
            auto(out, p, "exact_threshold", false, .5f, .8f, .1f);
            auto(out, p, "above_threshold", false, .5f, .8f, Math.nextUp(.1f));
            auto(out, p, "tiny_first", false, .0001f, .8f, .4f);
            auto(out, p, "small_first", false, .11999f, .8f, .4f);
            auto(out, p, "empty_first", false, 0f, .8f, .4f);
            auto(out, p, "carbonated_first", true, 1f, .8f, .4f);
            auto(out, p, "carbonated_full", true, 1f, .8f, .8f);
            auto(out, p, "snap", false, .9995f, .8f, .8f);
        });
    }
}
