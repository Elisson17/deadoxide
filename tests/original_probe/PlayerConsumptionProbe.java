import java.io.PrintStream;
import java.util.Map;
import zombie.characters.CharacterStat;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.characters.BodyDamage.BodyDamage;
import zombie.characters.BodyDamage.Nutrition;
import zombie.characters.Moodles.Moodle;
import zombie.inventory.InventoryItem;
import zombie.inventory.InventoryItemFactory;
import zombie.inventory.types.Food;
import zombie.iso.IsoCell;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;
import zombie.scripting.objects.MoodleType;

/** The original Eat path for ordinary fresh, safe foods in a local player's main inventory. */
public final class PlayerConsumptionProbe {
    static final CharacterStat[] STATS = {
        CharacterStat.HUNGER, CharacterStat.THIRST, CharacterStat.ENDURANCE,
        CharacterStat.STRESS, CharacterStat.FATIGUE, CharacterStat.BOREDOM,
        CharacterStat.UNHAPPINESS, CharacterStat.FOOD_SICKNESS, CharacterStat.POISON,
        CharacterStat.PAIN
    };
    // Only the discarded object can have NaN fields (Eat sets hunger to zero,
    // then virtual Use computes 0/0). The NaN payload/sign is not a Java contract.
    static String f(float v) { return Float.isNaN(v) ? "nan" : Integer.toHexString(Float.floatToRawIntBits(v)); }
    static String fields(float... values) {
        StringBuilder s = new StringBuilder();
        for (float v : values) s.append(" ").append(f(v));
        return s.toString();
    }

    static void state(PrintStream out, IsoPlayer p, Food food, String label) {
        StringBuilder stats = new StringBuilder();
        for (CharacterStat stat : STATS) stats.append(" ").append(f(p.getStats().get(stat)));
        Nutrition n = p.getNutrition();
        BodyDamage body = p.getBodyDamage();
        out.println("STATE " + label + stats + fields(n.getCalories(), n.getCarbohydrates(),
            n.getProteins(), n.getLipids(), body.getHealthFromFoodTimer(), body.getPainReduction(),
            body.getColdReduction()));
        String owner = food.getContainer() == p.getInventory() ? "main" :
            food.getContainer() == null ? "-" : "other";
        out.println("ITEM " + label + " " + owner + " " + p.getInventory().getItems().size() + " " +
            food.getCurrentUses() + " " + food.getMaxUses() +
            fields(food.getCurrentUsesFloat(), food.getBaseHunger(), food.getHungChange(),
                food.getHungerChange(), food.getThirstChangeUnmodified(), food.getEnduranceChangeUnmodified(),
                food.getStressChangeUnmodified(), food.getFatigueChange(), food.getBoredomChangeUnmodified(),
                food.getUnhappyChangeUnmodified(), food.getCalories(), food.getCarbohydrates(),
                food.getProteins(), food.getLipids(), food.getWeight(), food.getActualWeight(),
                food.getPainReduction()) + " " + food.getFluReduction() + " " +
                food.getFoodSicknessChange() + " " + food.getPoisonPower() + " " +
                (food.isCustomWeight() ? 1 : 0));
    }

    static void scenario(PrintStream out, IsoPlayer p, String name, int mode, float... portions) {
        // Independent player stats, but reuse the real Java inventory and constructors.
        p.getInventory().clear();
        float[] values = { .8f, .7f, .6f, .4f, .5f, 45f, 55f, 4f, 3f, 2f };
        if (mode == 1) { values[0] = .01f; values[1] = .01f; values[5] = 1f; values[6] = 1f; }
        if (mode == 2) { values[0] = 0f; values[1] = 1f; values[4] = .01f; }
        for (int i = 0; i < STATS.length; i++) p.getStats().set(STATS[i], values[i]);
        Nutrition n = p.getNutrition();
        n.setCalories(mode == 1 ? 3699f : 100f);
        n.setCarbohydrates(mode == 1 ? 999f : -20f);
        n.setProteins(mode == 1 ? 999f : 5f);
        n.setLipids(mode == 1 ? 999f : 10f);
        BodyDamage body = p.getBodyDamage();
        body.setHealthFromFoodTimer(mode == 2 ? 10999f : 0f);
        body.setPainReduction(.25f);
        body.setColdReduction(.5f);

        InventoryItem item = InventoryItemFactory.CreateItem("Base." + name);
        if (!(item instanceof Food food)) throw new IllegalStateException("not Food: " + name);
        if (food.isRotten() || food.isCooked() || food.isBurnt() || food.isTainted() ||
            food.isAlcoholic() || food.getPoisonPower() != 0 || food.getOnEat() != null ||
            food.isbDangerousUncooked() || food.getFoodSicknessChange() != 0)
            throw new IllegalStateException("unsupported ordinary Food fixture: " + name);
        // The actual shelf-stable ordinary foods have no negative thirst change.
        // Explicit controlled value fixtures cover both negative-thirst branches
        // without extending the supported scope to spoilage or replacement items.
        if (mode == 3) food.setThirstChange(-.2f);
        if (mode == 4 || mode == 5) {
            food.setBaseHunger(0f);
            food.setHungChange(0f);
            food.setThirstChange(mode == 4 ? -.2f : -.025f);
        }
        if (p.getInventory().AddItem(food) != food) throw new IllegalStateException("failed insert");
        out.println("CASE " + name + " " + mode + " " + portions.length);
        state(out, p, food, "before");
        for (int i = 0; i < portions.length; i++) {
            float portion = portions[i];
            if (food.getContainer() != p.getInventory()) throw new IllegalStateException("already eaten");
            boolean success = p.Eat(food, portion);
            out.println("EAT " + i + " " + f(portion) + " " + (success ? 1 : 0));
            state(out, p, food, "after" + i);
        }
    }

    static void foodEaten(PrintStream out, IsoPlayer p) throws Exception {
        Moodle moodle = (Moodle)((Map<?, ?>)BodyProbe.g(p.getMoodles(), "moodles")).get(MoodleType.FOOD_EATEN);
        BodyDamage body = p.getBodyDamage();
        out.println("FOOD_STANDARD " + body.getStandardHealthFromFoodTime());
        for (float threshold : new float[]{0f, 1600f, 3200f, 4800f, 4800f, 3200f, 1600f, 0f}) {
            for (float timer : new float[]{threshold, Math.nextUp(threshold)}) {
                body.setHealthFromFoodTimer(timer);
                boolean changed = moodle.Update();
                out.println("FOOD_MOODLE " + f(body.getHealthFromFoodTimer()) + " " + moodle.getLevel() + " " + (changed ? 1 : 0));
            }
        }
        body.setHealthFromFoodTimer(0f);
        boolean changed = moodle.Update();
        out.println("FOOD_MOODLE " + f(body.getHealthFromFoodTimer()) + " " + moodle.getLevel() + " " + (changed ? 1 : 0));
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
            for (String name : new String[]{"Chocolate", "Crackers", "BeefJerky", "GranolaBar",
                "Cereal", "PeanutButter", "ChocolateCoveredCoffeeBeans"}) {
                scenario(out, p, name, 0, 1f);
                scenario(out, p, name, 0, .5f);
                scenario(out, p, name, 0, .25f);
            }
            scenario(out, p, "Chocolate", 0, .25f, .25f, .5f);
            scenario(out, p, "Crackers", 0, .25f, .25f, .25f);
            scenario(out, p, "Cereal", 1, 1f);
            scenario(out, p, "ChocolateCoveredCoffeeBeans", 2, .5f);
            scenario(out, p, "Chocolate", 2, 1f);
            for (int mode : new int[]{3, 4}) {
                scenario(out, p, "Chocolate", mode, 1f);
                scenario(out, p, "Chocolate", mode, .5f);
                scenario(out, p, "Chocolate", mode, .25f);
            }
            scenario(out, p, "Chocolate", 5, .5f, .25f);
            for (float portion : new float[]{.1f, .3f, .95f, 1f / 3f}) {
                scenario(out, p, "Chocolate", 0, portion);
                scenario(out, p, "Chocolate", 4, portion);
            }
            scenario(out, p, "Chocolate", 0, .1f, .3f, 1f / 3f, .95f);
            foodEaten(out, p);
        });
    }
}
