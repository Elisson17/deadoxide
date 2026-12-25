import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import zombie.core.physics.Bullet;

/**
 * Private host for the original PZBullet JNI library. Commands arrive in order and only the ones that return something
 * answer, so a whole frame (forces, sub-steps, the read back) is one round trip. All integers are big-endian.
 */
public final class BulletBridgeMain {
    private static final int MAGIC = 0x505a4231; // PZB1
    private static final float[] PHYSICS = new float[8192];

    private static String string(DataInputStream in) throws IOException {
        byte[] bytes = new byte[count(in, 1 << 20)];
        in.readFully(bytes);
        return new String(bytes, StandardCharsets.UTF_8);
    }
    private static int count(DataInputStream in, int limit) throws IOException {
        int n = in.readInt();
        if (n < 0 || n > limit) throw new IOException("invalid count: " + n);
        return n;
    }
    private static float[] floats(DataInputStream in) throws IOException {
        float[] result = new float[count(in, 1 << 22)];
        for (int i = 0; i < result.length; ++i) result[i] = in.readFloat();
        return result;
    }
    private static float f(DataInputStream in) throws IOException { return in.readFloat(); }

    /** WorldSimulation.updateInternal's read: every vehicle of getVehiclePhysics, then the constraint impulses. */
    private static void read(DataOutputStream out) throws IOException {
        int total = Bullet.getVehicleCount();
        for (int offset = 0; offset < total;) {
            int n = Bullet.getVehiclePhysics(offset, PHYSICS);
            if (n <= 0) break;
            offset += n;
            int length = 0;
            // id, position 3, rotation 4, velocity 3, speed, collide, wheel count, then 4 per wheel
            for (int i = 0; i < n; ++i) length += 14 + 4 * (int) PHYSICS[length + 13];
            out.writeInt(n);
            for (int i = 0; i < length; ++i) out.writeFloat(PHYSICS[i]);
        }
        out.writeInt(0);
        byte[] impulses = Bullet.takeImpulses();
        out.writeInt(impulses.length / 16);
        out.write(impulses);
        out.flush();
    }

    private static void answer(DataOutputStream out, int value) throws IOException {
        out.writeInt(value);
        out.flush();
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) throw new IllegalArgumentException("library required");
        DataOutputStream out = new DataOutputStream(new BufferedOutputStream(new FileOutputStream(FileDescriptor.out), 1 << 16));
        System.setOut(System.err);
        System.load(Path.of(args[0]).toAbsolutePath().toString());
        Bullet.initPZBullet();
        DataInputStream in = new DataInputStream(new BufferedInputStream(System.in, 1 << 16));
        answer(out, MAGIC);
        while (true) {
            int op = in.read();
            if (op <= 0) break;
            switch (op) {
                case 1 -> Bullet.initWorld(in.readInt(), in.readInt(), in.readInt(), in.readInt(), in.readInt(), in.readInt(), false);
                case 2 -> Bullet.activateChunkMap(in.readInt(), in.readInt(), in.readInt(), in.readInt());
                case 3 -> Bullet.scrollChunkMap(in.readInt(), in.readInt());
                case 4 -> Bullet.clearPhysicsMeshes();
                case 5 -> Bullet.definePhysicsMesh(in.readInt(), in.readBoolean(), floats(in));
                case 6 -> Bullet.defineVehiclePhysicsMesh(string(in), in.readInt(), floats(in));
                case 7 -> Bullet.defineVehicleScript(string(in), floats(in));
                case 8 -> { // IsoChunkLevel.physicsCheck = true, with what updatePhysicsForLevel would send
                    int wx = in.readInt(), wy = in.readInt(), level = in.readInt();
                    byte[] bytes = new byte[count(in, 4096)];
                    in.readFully(bytes);
                    Bullet.levelChanged(wx, wy, level, bytes);
                }
                case 9 -> Bullet.addVehicle(in.readInt(), f(in), f(in), f(in), f(in), f(in), f(in), f(in), string(in));
                case 10 -> Bullet.removeVehicle(in.readInt());
                case 11 -> Bullet.controlVehicle(in.readInt(), f(in), f(in), f(in));
                case 12 -> Bullet.setVehicleActive(in.readInt(), in.readBoolean());
                case 13 -> Bullet.setVehicleStatic(in.readInt(), in.readBoolean());
                case 14 -> Bullet.applyCentralForceToVehicle(in.readInt(), f(in), f(in), f(in));
                case 15 -> Bullet.applyTorqueToVehicle(in.readInt(), f(in), f(in), f(in));
                case 16 -> Bullet.teleportVehicle(in.readInt(), f(in), f(in), f(in), f(in), f(in), f(in), f(in));
                case 17 -> Bullet.setTireInflation(in.readInt(), in.readInt(), f(in));
                case 18 -> Bullet.setTireRemoved(in.readInt(), in.readInt(), in.readBoolean());
                case 19 -> Bullet.setVehicleParams(in.readInt(), floats(in));
                case 20 -> Bullet.setVehicleMass(in.readInt(), f(in));
                case 21 -> Bullet.setVehicleVelocityMultiplier(in.readInt(), f(in), f(in));
                case 22 -> answer(out, Bullet.addPointConstraint(in.readInt(), in.readInt(), f(in), f(in), f(in), f(in), f(in), f(in)));
                case 23 -> answer(out, Bullet.add6DofConstraint(in.readInt(), in.readInt(), f(in), f(in), f(in), f(in), f(in), f(in),
                    f(in), f(in), f(in), f(in), f(in), f(in), f(in), f(in), f(in), f(in), f(in), f(in)));
                case 24 -> answer(out, Bullet.addRopeConstraint(in.readInt(), in.readInt(), f(in), f(in), f(in), f(in), f(in), f(in), f(in)));
                case 25 -> Bullet.setConstraintERP(in.readInt(), f(in), in.readInt());
                case 26 -> Bullet.removeConstraint(in.readInt());
                case 27 -> Bullet.stepSimulation(0.01F, 0, 0.0F);
                case 28 -> read(out);
                case 29 -> Bullet.setChunkMinMaxLevel(in.readInt(), in.readInt(), in.readInt(), in.readInt());
                case 30 -> Bullet.destroyWorld();
                default -> throw new IOException("unknown command " + op);
            }
        }
    }
}
