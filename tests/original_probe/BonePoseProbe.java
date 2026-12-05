import java.lang.reflect.*;
import java.util.*;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Quaternion;
import org.lwjgl.util.vector.Vector3f;
import zombie.core.skinnedmodel.animation.*;
import zombie.core.skinnedmodel.model.SkinningData;

// Isolated first-frame standard pose calculation on the actual animation classes.
// Synthetic hierarchy/keys avoid a graphics context and asset-loader effects.
public final class BonePoseProbe {
    static void field(AnimationPlayer player, String name, Object value) throws Exception {
        Field f = AnimationPlayer.class.getDeclaredField(name);
        f.setAccessible(true); f.set(player, value);
    }
    static void invoke(AnimationPlayer player, String name, Class<?>[] types, Object... args) throws Exception {
        Method m = AnimationPlayer.class.getDeclaredMethod(name, types);
        m.setAccessible(true); m.invoke(player, args);
    }
    static SkinningData skeleton() {
        List<Matrix4f> identity = new ArrayList<>(), offsets = new ArrayList<>();
        HashMap<String,Integer> names = new HashMap<>();
        for (int i=0; i<4; i++) {
            identity.add(new Matrix4f());
            Matrix4f m = new Matrix4f(); m.m30 = -i; m.m31 = i*0.5f;
            offsets.add(m); names.put("Bone"+i,i);
        }
        return new SkinningData(new HashMap<>(), identity, identity, offsets, List.of(-1,0,1,0), names);
    }
    static AnimationClip clip(int variant) {
        List<Keyframe> keys = new ArrayList<>();
        for (int bone=0; bone<3; bone++) for (int k=0; k<3; k++) {
            Quaternion q = k == 1 && bone == 1 ? new Quaternion(0,0,0.70710677f,0.70710677f) : new Quaternion();
            Keyframe f = new Keyframe(new Vector3f(bone+k+variant, bone-k*0.5f, variant*0.25f), q, new Vector3f(1,1,1));
            f.bone=bone; f.boneName="Bone"+bone; f.time=k*0.5f; keys.add(f);
        }
        return new AnimationClip(1f,keys,"synthetic"+variant,true);
    }
    static void print(String type, int bone, Matrix4f m) {
        System.out.print(type+" "+bone);
        for (float v : new float[]{m.m00,m.m01,m.m02,m.m03,m.m10,m.m11,m.m12,m.m13,m.m20,m.m21,m.m22,m.m23,m.m30,m.m31,m.m32,m.m33})
            System.out.print(" "+Integer.toHexString(Float.floatToRawIntBits(v)));
        System.out.println();
    }
    public static void main(String[] args) throws Exception {
        for (float time : new float[]{0f,0.125f,0.25f,0.5f,0.75f,0.999f}) for (boolean blend : new boolean[]{false,true}) {
            SkinningData data=skeleton();
            Constructor<AnimationPlayer> ctor=AnimationPlayer.class.getDeclaredConstructor(); ctor.setAccessible(true);
            AnimationPlayer p=ctor.newInstance();
            field(p,"skinningData",data);
            AnimatorsBoneTransform[] bones=new AnimatorsBoneTransform[4]; Matrix4f[] model=new Matrix4f[4];
            for(int i=0;i<4;i++){bones[i]=AnimatorsBoneTransform.alloc(); model[i]=new Matrix4f();}
            p.boneTransforms=bones; field(p,"modelTransforms",model);
            for(int v=0;v<(blend?2:1);v++){
                AnimationTrack t=AnimationTrack.alloc(); t.startClip(clip(v),true,5f);
                t.setBlendWeight(blend?(v==0?0.25f:0.5f):1f);
                t.setCurrentTimeValue(time); t.UpdateKeyframes(0f); p.getMultiTrack().addTrack(t);
            }
            invoke(p,"updateMultiTrackBoneTransformsInternal",new Class<?>[]{float.class},0f);
            invoke(p,"updateModelTransformsInternal",new Class<?>[]{});
            Matrix4f[] skin=p.getSkinTransforms(data);
            System.out.println("POSE "+Integer.toHexString(Float.floatToRawIntBits(time))+" "+(blend?1:0));
            for(int i=0;i<4;i++){
                print("local",i,p.getBoneTransform(i,new Matrix4f())); print("model",i,model[i]); print("skin",i,skin[i]);
            }
        }
    }
}
