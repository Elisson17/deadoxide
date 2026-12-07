import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassTransform;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.constant.ClassDesc;
import java.lang.constant.MethodTypeDesc;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.security.ProtectionDomain;

/** Probe-only dependency isolation: BodyDamage is final. In the original
 * handleLandingImpact bytecode replace its one Update invocation with
 * calculateOverallHealth and instrument its one ReduceGeneralHealth call
 * (the recorder calls the original method). No game files are modified,
 * and all surrounding original damage and random-roll code executes. */
public final class PlayerLandingProbeAgent {
    public static volatile boolean installed;
    public static void premain(String args, Instrumentation instrumentation) {
        instrumentation.addTransformer(new ClassFileTransformer() {
            @Override public byte[] transform(Module module,ClassLoader loader,String name,
                Class<?> redef,ProtectionDomain domain,byte[] bytes) {
                if(!"zombie/characters/IsoGameCharacter".equals(name)) return null;
                ClassFile cf=ClassFile.of();
                int[] count={0,0};
                ClassDesc body=ClassDesc.of("zombie.characters.BodyDamage.BodyDamage");
                byte[] result=cf.transformClass(cf.parse(bytes),ClassTransform.transformingMethodBodies(
                    m->m.methodName().equalsString("handleLandingImpact"),(b,e)->{
                        if(e instanceof InvokeInstruction i&&i.owner().asSymbol().equals(body)){
                            if(i.name().equalsString("Update")&&i.type().equalsString("()V")){
                                b.invokevirtual(body,"calculateOverallHealth",MethodTypeDesc.ofDescriptor("()V"));
                                count[0]++;return;
                            }
                            if(i.name().equalsString("ReduceGeneralHealth")&&i.type().equalsString("(F)V")){
                                b.invokestatic(ClassDesc.of("PlayerLandingProbe"),"reduce",
                                    MethodTypeDesc.ofDescriptor("(Lzombie/characters/BodyDamage/BodyDamage;F)V"));
                                count[1]++;return;
                            }
                        }
                        b.with(e);
                    }));
                installed=count[0]==1&&count[1]==1;
                if(!installed) throw new IllegalStateException("unexpected original landing dependency call sites");
                return result;
            }
        });
    }
}
