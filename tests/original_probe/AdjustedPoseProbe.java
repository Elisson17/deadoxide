import java.lang.reflect.Constructor;
import java.util.ArrayList;
import java.util.List;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Quaternion;
import org.lwjgl.util.vector.Vector3f;
import zombie.core.PerformanceSettings;
import zombie.core.skinnedmodel.animation.*;
import zombie.core.skinnedmodel.model.SkinningData;

/** Original standard-animation twist and reparent stages, without GUI or character callbacks. */
public final class AdjustedPoseProbe {
    static String hex(float f) { return Integer.toHexString(Float.floatToRawIntBits(f)); }
    static AnimationClip clip(int variant) {
        List<Keyframe> keys = new ArrayList<>();
        for (int bone=0;bone<4;bone++) for (int k=0;k<3;k++) {
            Quaternion q;
            if (bone==1 && k==1) q = new Quaternion(0f,0.38268343f,0f,0.9238795f);
            else if (bone==2 && (k==1 || variant==1)) q = new Quaternion(0.18257418f,0.36514837f,0.5477226f,0.73029673f);
            else q = new Quaternion();
            Keyframe f = new Keyframe(new Vector3f(bone*0.25f+variant*0.5f, bone*0.5f+k*0.25f, k*0.125f-variant*0.25f),
                q,new Vector3f(1,1,1));
            f.bone=bone; f.boneName="Bone"+bone; f.time=k*0.5f; keys.add(f);
        }
        return new AnimationClip(1f,keys,"adjusted"+variant,true);
    }
    public static void main(String[] args) throws Exception {
        PerformanceSettings.interpolateAnims=true;
        Constructor<AnimationPlayer> ctor=AnimationPlayer.class.getDeclaredConstructor(); ctor.setAccessible(true);
        float[] times={0.125f,0.375f,0.625f};
        float[][] weights={{0.25f,0.5f},{0.125f,0.25f},{0.75f,0.5f}};
        float[] angles={0.35f,-0.4f,0.75f};
        for(int mode=0;mode<3;mode++){
            SkinningData data=BonePoseProbe.skeleton();
            AnimationPlayer p=ctor.newInstance();
            BonePoseProbe.field(p,"skinningData",data);
            AnimatorsBoneTransform[] bones=new AnimatorsBoneTransform[4];
            Matrix4f[] model=new Matrix4f[4];
            for(int i=0;i<4;i++){bones[i]=AnimatorsBoneTransform.alloc();model[i]=new Matrix4f();}
            p.boneTransforms=bones;
            BonePoseProbe.field(p,"modelTransforms",model);
            if(mode!=1) p.setTwistBones("Bone1","Bone2");
            if(mode!=0) p.addBoneReparent("Bone3","Bone2");
            BonePoseProbe.field(p,"characterAllowsTwist",true);
            BonePoseProbe.field(p,"shoulderTwistWeight",0.65f);
            AnimationTrack[] tracks=new AnimationTrack[2];
            for(int i=0;i<2;i++){
                AnimationTrack t=AnimationTrack.alloc();
                t.startClip(clip(i),true,5f);
                p.getMultiTrack().addTrack(t);
                tracks[i]=t;
            }
            for(int frame=0;frame<3;frame++){
                BonePoseProbe.field(p,"shoulderTwistAngle",angles[frame]);
                for(int i=0;i<2;i++){
                    tracks[i].setBlendWeight(weights[frame][i]);
                    tracks[i].setCurrentTimeValue(times[frame]);
                    tracks[i].setPreviousTimeValue(times[frame]);
                    tracks[i].UpdateKeyframes(0f);
                }
                BonePoseProbe.invoke(p,"updateMultiTrackBoneTransformsInternal",new Class<?>[]{float.class},0f);
                BonePoseProbe.invoke(p,"updateTwistBoneInternal",new Class<?>[]{});
                BonePoseProbe.invoke(p,"applyBoneReParentingInternal",new Class<?>[]{});
                BonePoseProbe.invoke(p,"updateModelTransformsInternal",new Class<?>[]{});
                p.UpdateSkinTransforms();
                Matrix4f[] skin=p.getSkinTransforms(data);
                System.out.println("POSE "+mode+" "+frame+" "+hex(times[frame])+" "+hex(angles[frame]));
                for(int b=0;b<4;b++){
                    System.out.println("weight "+b+" "+hex(bones[b].blendWeight));
                    BonePoseProbe.print("local",b,p.getBoneTransform(b,new Matrix4f()));
                    BonePoseProbe.print("model",b,model[b]);
                    BonePoseProbe.print("skin",b,skin[b]);
                }
            }
        }
    }
}
