import java.lang.reflect.Constructor;
import java.util.List;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Quaternion;
import zombie.core.PerformanceSettings;
import zombie.core.skinnedmodel.animation.*;
import zombie.core.skinnedmodel.advancedanimation.AnimBoneWeight;
import zombie.core.skinnedmodel.advancedanimation.AnimLayer;
import zombie.core.skinnedmodel.model.SkinningData;

/** Actual Java layered bone masks, deferred counter-rotation and prior-frame blending.
 * Deliberately calls the standard pose stages without character/GUI initialization. */
public final class MaskedPoseProbe {
    static String hex(float f) { return Integer.toHexString(Float.floatToRawIntBits(f)); }
    static AnimBoneWeight binding(String name, float weight, boolean descendants) {
        AnimBoneWeight b = new AnimBoneWeight(name, weight);
        b.includeDescendants = descendants;
        return b;
    }
    static final float[][] WEIGHTS = {
        {0.25f, 0.5f, 0.75f, 0.5f, 0.625f},
        {0.125f, 0.25f, 0.375f, 0.125f, 0.5f},
        {0.5f, 0.75f, 0.875f, 0.625f, 0.25f}
    };
    static final float[] TIMES = {0.125f, 0.625f, 0.875f};
    public static void main(String[] args) throws Exception {
        PerformanceSettings.interpolateAnims = true;
        Constructor<AnimationPlayer> ctor = AnimationPlayer.class.getDeclaredConstructor();
        ctor.setAccessible(true);
        for (int counter : new int[]{-1,1,0}) {
            SkinningData data = BonePoseProbe.skeleton();
            AnimationPlayer player = ctor.newInstance();
            BonePoseProbe.field(player, "skinningData", data);
            AnimatorsBoneTransform[] bones = new AnimatorsBoneTransform[4];
            Matrix4f[] model = new Matrix4f[4];
            for (int i=0;i<4;i++) { bones[i]=AnimatorsBoneTransform.alloc(); model[i]=new Matrix4f(); }
            player.boneTransforms=bones;
            BonePoseProbe.field(player,"modelTransforms",model);
            if (counter >= 0) player.setCounterRotationBone("Bone"+counter);
            AnimLayer root = AnimLayer.alloc(null,null);
            AnimLayer layer1 = AnimLayer.alloc(root,null,null);
            AnimLayer layer2 = AnimLayer.alloc(layer1,null,null);
            AnimLayer[] layers = {root,root,layer1,layer2,layer1};
            AnimationTrack[] tracks = new AnimationTrack[5];
            for (int i=0;i<tracks.length;i++) {
                AnimationTrack t = AnimationTrack.alloc();
                AnimationClip clip = BonePoseProbe.clip(i);
                // Bone1 fixture exercises yaw; Bone0 adds mixed-axis roll/pitch
                // so replacing yaw must preserve the other Euler components.
                if (counter == 0) for (Keyframe k : clip.getKeyframes()) {
                    if (k.bone == 0 && k.time == 0.5f)
                        k.rotation = new Quaternion(0.18257418f,0.36514837f,0.5477226f,0.73029673f);
                }
                t.startClip(clip,true,5f);
                t.setAnimLayer(layers[i]);
                t.priority = i == 4 ? 4 : (i == 0 ? 1 : 0);
                if (i==2) {
                    t.setBoneWeights(List.of(binding("Bone1",0.5f,true),
                        binding("Bone2",0.75f,false),binding("Bone1",0.25f,false)));
                    t.initBoneWeights(data);
                } else if (i==3) {
                    t.setBoneWeights(List.of(binding("Bone0",0.25f,false),
                        binding("Bone2",1f,false),binding("Bone3",0.5f,false)));
                    t.initBoneWeights(data);
                } else if (i==4) {
                    t.setBoneWeights(List.of());
                    t.initBoneWeights(data);
                }
                if (counter >= 0 && (i==1 || i==2)) {
                    t.setDeferredBone(data.getBoneAt(counter), counter==1 ? BoneAxis.Z : BoneAxis.Y);
                    t.setUseDeferredRotation(true);
                }
                player.getMultiTrack().addTrack(t);
                tracks[i]=t;
                StringBuilder mask = new StringBuilder("MASK ").append(counter).append(' ').append(i).append(' ').append(t.getLayerIdx());
                for (int b=0;b<4;b++) mask.append(' ').append(hex(t.getBoneWeight(b)));
                mask.append(' ').append(hex(t.getDeferredBoneWeight()));
                System.out.println(mask);
            }
            for (int frame=0;frame<TIMES.length;frame++) {
                for (int i=0;i<tracks.length;i++) {
                    AnimationTrack t=tracks[i];
                    t.setBlendWeight(WEIGHTS[frame][i]);
                    t.setCurrentTimeValue(TIMES[frame]);
                    // A zero-delta pose evaluation at the explicitly selected time.
                    t.setPreviousTimeValue(TIMES[frame]);
                    t.UpdateKeyframes(0f);
                }
                BonePoseProbe.invoke(player,"updateMultiTrackBoneTransformsInternal",new Class<?>[]{float.class},0f);
                BonePoseProbe.invoke(player,"updateModelTransformsInternal",new Class<?>[]{});
                player.UpdateSkinTransforms();
                Matrix4f[] skin=player.getSkinTransforms(data);
                System.out.println("POSE "+counter+" "+frame+" "+hex(TIMES[frame]));
                for (int b=0;b<4;b++) {
                    System.out.println("weight "+b+" "+hex(bones[b].blendWeight));
                    BonePoseProbe.print("local",b,player.getBoneTransform(b,new Matrix4f()));
                    BonePoseProbe.print("model",b,model[b]);
                    BonePoseProbe.print("skin",b,skin[b]);
                }
            }
        }
    }
}
