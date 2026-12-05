import java.util.List;
import org.lwjgl.util.vector.Matrix4f;
import zombie.core.skinnedmodel.HelperFunctions;
import zombie.core.skinnedmodel.Vector3;
import zombie.core.skinnedmodel.Vector4;
import zombie.core.skinnedmodel.model.UInt4;
import zombie.core.skinnedmodel.model.VertexPositionNormalTangentTextureSkin;

/** Actual Java software vertex deformation, isolated from OpenGL. */
public final class SkinningProbe {
    public static void main(String[] args) {
        Matrix4f a = new Matrix4f(), b = new Matrix4f(), c = new Matrix4f();
        b.m00=0; b.m01=-1; b.m10=1; b.m11=0; b.m03=2; b.m13=-3;
        c.m00=2; c.m11=0.5f; c.m22=-1; c.m23=4;
        for(int k=0;k<20;k++) {
            float[] w = switch(k%5) { case 0 -> new float[]{1,0,0,0}; case 1 -> new float[]{0.25f,0.5f,0.125f,0.125f}; case 2 -> new float[]{0,0,0,0}; case 3 -> new float[]{-0.5f,0.2f,0.4f,0}; default -> new float[]{0.1f,0.2f,0.3f,0.4f}; };
            VertexPositionNormalTangentTextureSkin v = new VertexPositionNormalTangentTextureSkin();
            v.position=new Vector3(k*0.125f,-k*0.25f,1.5f); v.normal=new Vector3(0.5f,0.75f,-0.25f);
            v.blendWeights=new Vector4(w[0],w[1],w[2],w[3]); v.blendIndices=new UInt4(0,1,2,1);
            HelperFunctions.TransformVertices(new VertexPositionNormalTangentTextureSkin[]{v},List.of(a,b,c));
            System.out.print("VERTEX "+k);
            for(float x:new float[]{v.position.x(),v.position.y(),v.position.z(),v.normal.x(),v.normal.y(),v.normal.z()}) System.out.print(" "+Integer.toHexString(Float.floatToRawIntBits(x)));
            System.out.println();
        }
    }
}
