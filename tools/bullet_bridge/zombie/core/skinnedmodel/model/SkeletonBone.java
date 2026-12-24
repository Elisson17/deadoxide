package zombie.core.skinnedmodel.model;

/** The bone names the library asks for at start, for ragdolls, which this host does not run (our own class). */
public class SkeletonBone {
    public static String getBoneName(int ordinal) { return "bone" + ordinal; }
    public static int getBoneOrdinal(String name) { return Integer.parseInt(name.substring(4)); }
}
