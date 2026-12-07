import java.lang.reflect.Constructor;
import java.util.Map;
import jassimp.Jassimp;
import org.lwjgl.util.vector.Matrix4f;
import zombie.core.PerformanceSettings;
import zombie.core.skinnedmodel.animation.*;
import zombie.core.skinnedmodel.model.SkinningData;
import zombie.core.skinnedmodel.model.jassimp.JAssImpImporter;
import zombie.core.skinnedmodel.model.jassimp.ProcessedAiScene;
import zombie.core.skinnedmodel.model.jassimp.ProcessedAiSceneParams;

/** Real Human skeleton and the three Bob locomotion assets used by ModelManager.create.
 * Standalone: use native game assimp, original scene processing and original pose methods;
 * deliberately excludes twist/reparent/character callbacks, as does SkeletonPose.
 */
public final class HumanPoseProbe {
    static final String HUMAN = "media/models_X/Skinned/MaleBody.x";

    static String hex(float f) { return Integer.toHexString(Float.floatToRawIntBits(f)); }

    @SuppressWarnings("unchecked")
    static AnimationClip clip(SkinningData skin, String name) throws Exception {
        String rel = "media/anims_X/Bob/" + name + ".x";
        ProcessedAiSceneParams p = ProcessedAiSceneParams.create();
        p.scene = Jassimp.importFile(rel, ProcessedSceneProbe.flags("anim"));
        p.mode = JAssImpImporter.LoadMode.AnimationOnly;
        p.skinnedTo = skin;
        Object sk = ProcessedSceneProbe.get(ProcessedAiScene.process(p), "skeleton");
        Map<String, AnimationClip> clips = (Map<String, AnimationClip>) ProcessedSceneProbe.get(sk, "clips");
        if (clips.size() != 1) throw new IllegalStateException(rel + ": expected exactly one clip");
        AnimationClip c = clips.values().iterator().next();
        if (!name.equals(c.name)) throw new IllegalStateException(rel + ": unexpected clip name " + c.name);
        return c;
    }

    static void print(String type, int bone, Matrix4f m) {
        StringBuilder s = new StringBuilder(type).append(' ').append(bone);
        for (float f : new float[]{m.m00,m.m01,m.m02,m.m03,m.m10,m.m11,m.m12,m.m13,m.m20,m.m21,m.m22,m.m23,m.m30,m.m31,m.m32,m.m33})
            s.append(' ').append(hex(f));
        ProcessedSceneProbe.out.println(s);
    }

    public static void main(String[] args) throws Exception {
        System.setOut(System.err);
        JAssImpImporter.Init();
        PerformanceSettings.interpolateAnims = true;
        SkinningData data = ProcessedSceneProbe.skinOf(HUMAN);
        int n = data.numBones();
        ProcessedSceneProbe.out.println("HUMAN " + HUMAN + " bones=" + n);
        Constructor<AnimationPlayer> ctor = AnimationPlayer.class.getDeclaredConstructor();
        ctor.setAccessible(true);
        for (String name : new String[]{"Bob_Idle","Bob_Walk","Bob_Run"}) {
            AnimationClip c = clip(data, name);
            for (float fraction : new float[]{0f,0.25f,0.625f}) {
                float time = c.getDuration() * fraction;
                AnimationPlayer player = ctor.newInstance();
                BonePoseProbe.field(player,"skinningData",data);
                AnimatorsBoneTransform[] bones = new AnimatorsBoneTransform[n];
                Matrix4f[] model = new Matrix4f[n];
                for (int i=0;i<n;i++) { bones[i]=AnimatorsBoneTransform.alloc(); model[i]=new Matrix4f(); }
                player.boneTransforms=bones;
                BonePoseProbe.field(player,"modelTransforms",model);
                AnimationTrack t=AnimationTrack.alloc();
                t.startClip(c,true,5f);
                t.setBlendWeight(1f);
                t.setCurrentTimeValue(time);
                t.UpdateKeyframes(0f);
                player.getMultiTrack().addTrack(t);
                BonePoseProbe.invoke(player,"updateMultiTrackBoneTransformsInternal",new Class<?>[]{float.class},0f);
                BonePoseProbe.invoke(player,"updateModelTransformsInternal",new Class<?>[]{});
                Matrix4f[] skin=player.getSkinTransforms(data);
                ProcessedSceneProbe.out.println("POSE " + name + " " + hex(c.getDuration()) + " " + hex(fraction)
                    + " " + hex(time) + " frames=" + c.getKeyframes().length);
                for (int i=0;i<n;i++) {
                    print("local",i,player.getBoneTransform(i,new Matrix4f()));
                    print("model",i,model[i]);
                    print("skin",i,skin[i]);
                }
            }
        }
        ProcessedSceneProbe.out.flush();
    }
}
