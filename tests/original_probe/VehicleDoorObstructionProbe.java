import java.io.*;
import java.nio.*;
import java.nio.file.*;
import org.joml.Quaternionf;
import zombie.iso.IsoWorld;
import zombie.core.physics.WorldSimulation;
import zombie.pathfind.VehiclePoly;
import zombie.vehicles.BaseVehicle;
import zombie.vehicles.PolyPolyIntersect;

public class VehicleDoorObstructionProbe {
    static void poly(PrintStream out,String tag,VehiclePoly p){
        out.printf("%s %08x %08x %08x %08x %08x %08x %08x %08x%n",tag,
            Float.floatToIntBits(p.x1),Float.floatToIntBits(p.y1),
            Float.floatToIntBits(p.x2),Float.floatToIntBits(p.y2),
            Float.floatToIntBits(p.x3),Float.floatToIntBits(p.y3),
            Float.floatToIntBits(p.x4),Float.floatToIntBits(p.y4));
    }
    public static void main(String[] args)throws Exception{
        ServerHarness.run(args[0],out->{
            BaseVehicle v=new BaseVehicle(IsoWorld.instance.currentCell);
            v.setScript("Base.CarNormal");
            if(!v.getScript().getFullName().equals("Base.CarNormal"))throw new IllegalStateException("wrong vehicle script");
            float x=8335.25f,y=11551.75f;
            v.setX(x);v.setY(y);v.setZ(0);
            var ws=WorldSimulation.instance;
            out.printf("OFFSET %s %s%n",ws.offsetX,ws.offsetY);
            out.printf("SCRIPT %s %s %s %s %s%n",v.getScript().getFullName(),v.getScript().getExtents(),v.getScript().getCenterOfMassOffset(),v.getScript().getShadowExtents(),v.getScript().getShadowOffset());
            var shadowField=BaseVehicle.class.getDeclaredField("shadowCoord");shadowField.setAccessible(true);
            var init=BaseVehicle.class.getDeclaredMethod("initShadowPoly");init.setAccessible(true);
            float[][] angles={{0,0,0},{0,0.72f,0},{-0.36f,0.72f,0.24f},{0.36f,2.8f,-0.24f}};
            for(int i=0;i<angles.length;i++){
                float[] a=angles[i];
                v.jniTransform.origin.set(x-ws.offsetX,0.4f,y-ws.offsetY);
                v.jniTransform.setRotation(new Quaternionf().rotationXYZ(a[0],a[1],a[2]));
                ByteBuffer bb=ByteBuffer.allocate(1024*1024);
                v.save(bb,false);
                byte[] data=new byte[bb.position()];bb.flip();bb.get(data);
                Files.write(Path.of(args[1],"vehicle-"+i+".bin"),data);
                // Use the rotation actually serialized, not the pre-save pose.
                v.jniTransform.setRotation(v.savedRot);
                out.printf("POSE %d %s %s %s %s %s %s %s%n",i,x,y,v.getZ(),v.savedRot.x,v.savedRot.y,v.savedRot.z,v.savedRot.w);
                VehiclePoly body=new VehiclePoly().init(v,0);
                init.invoke(v);
                VehiclePoly shadow=(VehiclePoly)shadowField.get(v);
                poly(out,"BODY",body);poly(out,"SHADOW",shadow);
                for(int sy=11547;sy<=11556;sy++)for(int sx=8330;sx<=8340;sx++){
                    VehiclePoly sq=new VehiclePoly();
                    sq.x1=sq.x4=sx;sq.x2=sq.x3=sx+1;
                    sq.y1=sq.y2=sy;sq.y3=sq.y4=sy+1;
                    out.printf("Q %d %d %d %d %d%n",i,sx,sy,PolyPolyIntersect.intersects(sq,body)?1:0,PolyPolyIntersect.intersects(sq,shadow)?1:0);
                }
                out.flush();
            }
        });
    }
}
