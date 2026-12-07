import java.io.PrintStream;
import java.lang.reflect.Method;
import zombie.GameTime;
import zombie.SandboxOptions;
import zombie.ZomboidGlobals;
import zombie.characters.CharacterStat;
import zombie.characters.IsoGameCharacter;
import zombie.characters.IsoPlayer;
import zombie.characters.SurvivorDesc;
import zombie.characters.BodyDamage.Thermoregulator;
import zombie.iso.IsoCell;
import zombie.iso.IsoWorld;
import zombie.network.GameServer;
import zombie.scripting.objects.CharacterTrait;
import zombie.scripting.objects.MoodleType;

/** Original awake local-player needs, without drinking, sleeping or combat. */
public final class PlayerNeedsProbe {
    static String f(float v) { return Integer.toHexString(Float.floatToRawIntBits(v)); }
    static String d(double v) { return Long.toHexString(Double.doubleToRawLongBits(v)); }
    static int b(boolean v) { return v ? 1 : 0; }

    static void cases(PrintStream out, IsoPlayer p) throws Exception {
        Method thirst = IsoGameCharacter.class.getDeclaredMethod("updateThirst");
        Method awake = IsoGameCharacter.class.getDeclaredMethod("updateStats_Awake");
        thirst.setAccessible(true);
        awake.setAccessible(true);
        CharacterTrait[] traits = {CharacterTrait.HEARTY_APPETITE, CharacterTrait.LIGHT_EATER,
            CharacterTrait.HIGH_THIRST, CharacterTrait.LOW_THIRST,
            CharacterTrait.NEEDS_LESS_SLEEP, CharacterTrait.NEEDS_MORE_SLEEP};
        Thermoregulator thermo = p.getBodyDamage().getThermoregulator();
        out.println("GLOBALS " + d(ZomboidGlobals.thirstIncrease) + " " +
            d(ZomboidGlobals.fatigueIncrease) + " " + d(ZomboidGlobals.hungerIncrease) + " " +
            d(ZomboidGlobals.hungerIncreaseWhenWellFed) + " " + d(ZomboidGlobals.hungerIncreaseWhenExercise));
        for (int n = 0; n < 94; n++) {
            int movement = 0, fed = 0, mask = 0, decrease = 3, endMoodle = 0;
            float multiplier = 1f, mpd = 30f, endurance = .5f;
            float hunger = .4f, hydration = .2f, fatigue = .3f;
            double fluids = 1.0, thermalFatigue = 1.0;
            boolean hasThermo = true;
            if (n < 20) { movement = n / 5; fed = n % 5; }
            else if (n < 44) {
                movement = (n - 20) / 8 == 0 ? 0 : (n - 20) / 8 == 1 ? 3 : 2;
                mask = new int[]{1,2,4,8,16,32,63,3}[(n - 20) % 8];
                if (n >= 36) fed = 2;
            } else if (n < 54) { decrease = (n - 44) % 5 + 1; movement = n < 49 ? 0 : 3; }
            else if (n < 62) endurance = new float[]{0f,.2f,.6999999f,.7f,.7000001f,.9f,1f,.3f}[n - 54];
            else if (n < 70) {
                mpd = new float[]{15f,30f,60f,90f,120f,240f,1440f,17f}[n - 62];
                multiplier = n % 2 == 0 ? .5f : 3.25f;
                movement = 3;
            } else if (n < 78) {
                fluids = new double[]{1.25,4.75,2.125,1.03125,1.7,3.6,1.0,1.5}[n - 70];
                thermalFatigue = new double[]{1.5,3.25,1.125,1.03125,1.9,2.8,3.0,1.0}[n - 70];
                movement = n % 4;
                mask = 21;
            } else if (n < 83) {
                movement = 3; endMoodle = n - 78; fed = 1;
            } else if (n < 89) {
                hunger = hydration = fatigue = new float[]{0f,.00001f,.5f,.99999f,1f,.9999f}[n - 83];
                movement = 3; multiplier = 30f;
            } else if (n == 89) { hasThermo = false; movement = 3; mask = 42; }
            else if (n == 90) { movement = 3; mask = 63; fed = 4; decrease = 1; fluids = 4.75; thermalFatigue = 3.25; mpd = 15f; multiplier = 3.25f; }
            else if (n == 91) { movement = 2; mask = 1; fed = 4; }
            else if (n == 92) { movement = 0; mask = 1; fed = 4; }
            else if (n == 93) { movement = 3; mask = 1; fed = 4; }

            boolean rawRunning = (movement & 2) != 0;
            boolean moving = (movement & 1) != 0;
            for (CharacterTrait trait : traits) p.getCharacterTraits().set(trait, false);
            for (int i = 0; i < traits.length; i++) if ((mask & (1 << i)) != 0) p.getCharacterTraits().set(traits[i], true);
            PlayerEnduranceProbe.moodle(p, MoodleType.FOOD_EATEN, fed);
            PlayerEnduranceProbe.moodle(p, MoodleType.ENDURANCE, endMoodle);
            p.setRunning(rawRunning);
            BodyProbe.setField(p, "isPlayerMoving", moving);
            p.getStats().set(CharacterStat.ENDURANCE, endurance);
            p.getStats().set(CharacterStat.HUNGER, hunger);
            p.getStats().set(CharacterStat.THIRST, hydration);
            p.getStats().set(CharacterStat.FATIGUE, fatigue);
            SandboxOptions.instance.statsDecrease.setValue(decrease);
            GameTime.instance.setMultiplier(multiplier);
            BodyProbe.setField(GameTime.instance, "minutesPerDay", mpd);
            BodyProbe.setField(p.getBodyDamage(), "thermoregulator", hasThermo ? thermo : null);
            BodyProbe.setField(thermo, "fluidsMultiplier", fluids);
            BodyProbe.setField(thermo, "fatigueMultiplier", thermalFatigue);
            String input = "NEEDS " + n + " " + b(rawRunning) + " " + b(p.isPlayerMoving()) + " " +
                b(p.IsRunning()) + " " + fed + " " + mask + " " + decrease + " " + endMoodle + " " +
                f(GameTime.instance.getMultiplier()) + " " + f(GameTime.instance.getDeltaMinutesPerDay()) + " " +
                f(p.getStats().get(CharacterStat.ENDURANCE)) + " " +
                f(p.getStats().get(CharacterStat.HUNGER)) + " " +
                f(p.getStats().get(CharacterStat.THIRST)) + " " +
                f(p.getStats().get(CharacterStat.FATIGUE)) + " " +
                b(hasThermo) + " " + d(p.getThirstMultiplier()) + " " + d(p.getFatiqueMultiplier());
            thirst.invoke(p);
            awake.invoke(p);
            out.println(input + " " + f(p.getStats().get(CharacterStat.HUNGER)) + " " +
                f(p.getStats().get(CharacterStat.THIRST)) + " " + f(p.getStats().get(CharacterStat.FATIGUE)));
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
            p.setSitOnGround(false);
            p.setSittingOnFurniture(false);
            p.setIsResting(false);
            p.setGhostMode(false);
            if (p.getWaterSource(p.getInventory().getItems()) != null)
                throw new IllegalStateException("awake needs fixture unexpectedly contains water");
            cases(out, p);
        });
    }
}
