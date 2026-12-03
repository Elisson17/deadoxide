import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.Objects;
import zombie.inventory.InventoryItem;
import zombie.inventory.InventoryItemFactory;
import zombie.inventory.types.HandWeapon;

/** Native Build 42.21 v249 frames from stock detachable-magazine semiautomatics. */
public final class SemiautoFrameFixtureProbe {
    private static byte[] frame(InventoryItem item) throws Exception {
        var b=ByteBuffer.allocate(65536);
        item.saveWithSize(b,false);
        return Arrays.copyOf(b.array(),b.position());
    }

    // These fresh stock items have no attributes or visuals. Their base
    // header contains condition, wetCooldown, currentAmmoCount and initialization.
    private static int weaponFlags(byte[] raw) {
        var b=ByteBuffer.wrap(raw);
        if (b.getInt()!=b.remaining()) throw new AssertionError("frame size");
        b.getShort();b.get();b.getInt();
        int header=Byte.toUnsignedInt(b.get());
        if (header!=0x44) throw new AssertionError("unexpected stock header "+header);
        b.get();
        int bits=b.getInt();
        if (bits!=0x02022000) throw new AssertionError("unexpected stock base bits "+Integer.toHexString(bits));
        b.getFloat(); // original wetCooldown
        b.getInt(); // original currentAmmoCount
        return b.getInt();
    }

    public static void main(String[] args) throws Exception {
        Path scratch=Path.of(args[0]).toAbsolutePath();
        ServerHarness.run(args[0],out -> {
            Path save=scratch.resolve("Saves/Multiplayer/oracle");
            String[] guns={"Pistol","Pistol2","Pistol3","AssaultRifle2","JS14_Rifle","TrapperCarbine"};
            String[] clips={"9mmClip","45Clip","44Clip","M14Clip","JS14_Clip"};
            int[] capacities={15,7,8,20,20,7};
            String[] magazines={"9mmClip","45Clip","44Clip","M14Clip","JS14_Clip","45Clip"};
            for(int i=0;i<guns.length;i++) {
                String type=guns[i];
                var gun=(HandWeapon)InventoryItemFactory.CreateItem("Base."+type);
                String mode=i<3?null:"Single";
                if(gun==null||gun.getMaxAmmo()!=capacities[i]||!gun.getMagazineType().equals("Base."+magazines[i])
                    ||!Objects.equals(gun.getFireMode(),mode)) throw new AssertionError(type+" original script");
                gun.setID(9400+i);gun.setCondition(6);gun.setCurrentAmmoCount(4);
                gun.setContainsClip(true);gun.setRoundChambered(true);gun.setJammed(true);
                byte[] raw=frame(gun);int flags=weaponFlags(raw);
                if((flags&0x380000)!=0x380000||((flags&2048)!=0)!=(mode!=null)) throw new AssertionError(type+" weapon flags");
                Files.write(save.resolve("semiauto_"+type+".bin"),raw);
                var input=ByteBuffer.wrap(raw);var loaded=(HandWeapon)InventoryItem.loadItem(input,249);
                if(loaded==null||input.hasRemaining()||loaded.getID()!=9400+i||loaded.getCondition()!=6||loaded.getCurrentAmmoCount()!=4
                    ||!loaded.isContainsClip()||!loaded.isRoundChambered()||!loaded.isJammed()||!Objects.equals(loaded.getFireMode(),mode))
                    throw new AssertionError(type+" native reload");
                byte[] canonical=frame(loaded);Files.write(save.resolve("semiauto_"+type+"_resaved.bin"),canonical);
                out.printf("GUN %s max=%d ammo=%d mode=%s flags=%08x raw=%d resaved=%d%n",type,loaded.getMaxAmmo(),loaded.getCurrentAmmoCount(),loaded.getFireMode(),flags,raw.length,canonical.length);
            }
            for(int i=0;i<clips.length;i++) {
                String type=clips[i];
                InventoryItem mag=InventoryItemFactory.CreateItem("Base."+type);
                if(mag==null||mag.getMaxAmmo()!=capacities[i]) throw new AssertionError(type+" original script");
                mag.setID(9500+i);mag.setCurrentAmmoCount(5);
                byte[] raw=frame(mag);Files.write(save.resolve("semiauto_"+type+".bin"),raw);
                var input=ByteBuffer.wrap(raw);var loaded=InventoryItem.loadItem(input,249);
                if(loaded==null||input.hasRemaining()||loaded.getID()!=9500+i||loaded.getCurrentAmmoCount()!=5)throw new AssertionError(type+" native reload");
                byte[] canonical=frame(loaded);Files.write(save.resolve("semiauto_"+type+"_resaved.bin"),canonical);
                out.printf("CLIP %s max=%d ammo=%d raw=%d resaved=%d%n",type,loaded.getMaxAmmo(),loaded.getCurrentAmmoCount(),raw.length,canonical.length);
            }
        });
    }
}
