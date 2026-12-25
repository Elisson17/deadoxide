package zombie.core.physics;

import java.io.*;
import java.nio.*;
import java.util.HashMap;

/** The native methods of zombie.core.physics.Bullet the vehicles use (our own declarations, no game code). */
public class Bullet {
    /** Constraint impulses reported during a step: id, vehicle A, vehicle B, impulse bits. */
    static final ByteArrayOutputStream IMPULSES = new ByteArrayOutputStream();

    /** The square shapes of the chunk levels whose `physicsCheck` is set, by wx, wy, level: Bullet.updateChunk's command. */
    private static final HashMap<String, byte[]> LEVELS = new HashMap<>();
    private static final ByteBuffer COMMAND = ByteBuffer.allocateDirect(4096).order(ByteOrder.LITTLE_ENDIAN);

    private static native void ToBullet(ByteBuffer b);
    public static void toBullet(byte[] bytes) {
        COMMAND.clear();
        COMMAND.put(bytes);
        ToBullet(COMMAND);
    }
    public static void levelChanged(int wx, int wy, int level, byte[] command) {
        LEVELS.put(wx + "," + wy + "," + level, command);
    }
    /** Called by the library while it steps, for the levels a body is near: true when the level's shapes were sent anew. */
    public static boolean updatePhysicsForLevelIfNeeded(int wx, int wy, int level) {
        byte[] command = LEVELS.remove(wx + "," + wy + "," + level);
        if (command == null) return false;
        if (command.length > 0) toBullet(command);
        return true;
    }
    public static native void initPZBullet();
    public static native void initWorld(int minX, int minY, int maxX, int maxY, int offsetX, int offsetY, boolean server);
    public static native void destroyWorld();
    public static native void activateChunkMap(int player, int wx, int wy, int width);
    public static native void scrollChunkMap(int player, int direction);
    public static native void setChunkMinMaxLevel(int wx, int wy, int min, int max);
    public static native void addVehicle(int id, float x, float y, float z, float qx, float qy, float qz, float qw, String script);
    public static native void removeVehicle(int id);
    public static native void controlVehicle(int id, float engine, float brake, float steering);
    public static native void setVehicleActive(int id, boolean active);
    public static native void applyCentralForceToVehicle(int id, float x, float y, float z);
    public static native void applyTorqueToVehicle(int id, float x, float y, float z);
    public static native void teleportVehicle(int id, float x, float y, float z, float qx, float qy, float qz, float qw);
    public static native void setTireInflation(int id, int wheel, float inflation);
    public static native void setTireRemoved(int id, int wheel, boolean removed);
    public static native void stepSimulation(float step, int maxSubSteps, float fixed);
    public static native int getVehicleCount();
    public static native int getVehiclePhysics(int offset, float[] out);
    public static native int setVehicleParams(int id, float[] params);
    public static native int setVehicleMass(int id, float mass);
    public static native void defineVehicleScript(String name, float[] params);
    public static native void defineVehiclePhysicsMesh(String name, int shape, float[] points);
    public static native void setVehicleVelocityMultiplier(int id, float a, float b);
    public static native int setVehicleStatic(int id, boolean isStatic);
    public static native int addPointConstraint(int a, int b, float x1, float y1, float z1, float x2, float y2, float z2);
    public static native int addRopeConstraint(int a, int b, float x1, float y1, float z1, float x2, float y2, float z2, float length);
    public static native int add6DofConstraint(int a, int b, float ax, float ay, float az, float bx, float by, float bz,
        float llx, float lly, float llz, float lux, float luy, float luz, float alx, float aly, float alz, float aux, float auy, float auz);
    public static native void setConstraintERP(int id, float erp, int axis);
    public static native void removeConstraint(int id);
    public static native void clearPhysicsMeshes();
    public static native void definePhysicsMesh(int id, boolean compound, float[] points);

    /** Called by the library while it steps. */
    public static void onVehicleConstraintImpulse(int id, int a, int b, float impulse) {
        try {
            DataOutputStream out = new DataOutputStream(IMPULSES);
            out.writeInt(id); out.writeInt(a); out.writeInt(b); out.writeFloat(impulse);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }
    public static byte[] takeImpulses() {
        byte[] bytes = IMPULSES.toByteArray();
        IMPULSES.reset();
        return bytes;
    }
}
