import java.lang.reflect.*;
import java.util.*;
import zombie.core.random.RandStandard;
import zombie.iso.*;
import zombie.iso.objects.IsoDoor;
import zombie.characters.*;
import zombie.network.ServerMap;
public class MovedBinPlayerProbe {
 static final int[][] DOORS={{8268,11658,0},{8312,11683,0},{8166,11663,0},{8272,11702,0}};
 static String at(IsoGridSquare s){return s==null?"null":s.x+","+s.y+","+s.z+" room="+s.getRoomID()+" roomPresent="+(s.getRoom()!=null)+" exterior="+s.isOutside();}
 public static void main(String[] args)throws Exception{ServerHarness.run(args[0],out->{
  IsoMetaGrid g=new IsoMetaGrid();g.Create();Field mg=IsoWorld.class.getDeclaredField("metaGrid");mg.setAccessible(true);mg.set(IsoWorld.instance,g);
  Field rf=zombie.core.random.RandAbstract.class.getDeclaredField("rand");rf.setAccessible(true);
  Method gp=IsoChunk.class.getDeclaredMethod("getFromPool");gp.setAccessible(true);
  IsoCell cell=IsoWorld.instance.currentCell;ServerMap m=ServerMap.instance;Field wf=ServerMap.class.getDeclaredField("width");wf.setAccessible(true);int width=wf.getInt(m);
  Map<String,ServerMap.ServerCell> cells=new HashMap<>();ArrayList<IsoChunk> chunks=new ArrayList<>();Set<String> seen=new HashSet<>();
  for(int[] d:DOORS)for(int wx=d[0]/8-1;wx<=d[0]/8+1;wx++)for(int wy=d[1]/8-1;wy<=d[1]/8+1;wy++){
   if(!seen.add(wx+","+wy))continue;int cx=wx/8,cy=wy/8;String k=cx+","+cy;ServerMap.ServerCell sc=cells.get(k);
   if(sc==null){sc=new ServerMap.ServerCell();sc.wx=cx;sc.wy=cy;cells.put(k,sc);m.cellMap[(cy-m.getMinY())*width+cx-m.getMinX()]=sc; m.loadedCells.add(sc);}
   rf.set(RandStandard.INSTANCE,new Random(12345L));IsoChunk ch=(IsoChunk)gp.invoke(null);ch.wx=wx;ch.wy=wy;CellLoader.LoadCellBinaryChunk(cell,wx,wy,ch);sc.chunks[wx%8][wy%8]=ch;chunks.add(ch);
  }
  for(IsoChunk ch:chunks){ch.loadInWorldStreamerThread();ch.loaded=true;} for(var sc:cells.values())sc.isLoaded=true;
  for(IsoChunk ch:chunks)for(int z=ch.getMinLevel();z<=ch.getMaxLevel();z++)for(int x=0;x<8;x++)for(int y=0;y<8;y++){var sq=ch.getGridSquare(x,y,z);if(sq!=null)sq.RecalcAllWithNeighbours(true);}
  Method special=IsoGridSquare.class.getDeclaredMethod("getSpecialSolid");special.setAccessible(true);
  int[][] paths={{8268,11659,8267,11659},{8268,11659,8267,11659}};
  for(int i=0;i<paths.length;i++){int[] d=paths[i];var dst=cell.getGridSquare(d[0],d[1],0);var src=cell.getGridSquare(d[2],d[3],0);if(dst==null||src==null)throw new IllegalStateException("missing fixture");
   IsoObject bin=null;for(int j=0;j<dst.getObjects().size();j++){IsoObject o=dst.getObjects().get(j);if(o.sprite!=null&&"trashcontainers_01_16".equals(o.sprite.name))bin=o;}
   if(bin==null)throw new IllegalStateException("missing bin");
   bin.setMovedThumpable(i==1);
   IsoObject solid=(IsoObject)special.invoke(dst), hit=src.testCollideSpecialObjects(dst);
   out.println("DETAIL "+i+" binIndex="+dst.getObjects().indexOf(bin)+" solidIndex="+dst.getObjects().indexOf(solid)+" hitIndex="+dst.getObjects().indexOf(hit)+" window="+dst.isAdjacentToWindow()+" hoppable="+dst.isAdjacentToHoppable());
   IsoPlayer p=new IsoPlayer(cell,new SurvivorDesc(),d[2],d[3],0);p.setRole(Roles.getDefaultForUser());p.setX(d[2]+.5f);p.setY(d[3]+.5f);p.setZ(0);p.setCurrent(src);
   float vx=Integer.signum(d[0]-d[2])*.07f,vy=Integer.signum(d[1]-d[3])*.07f;
   out.println("BIN "+i+" "+at(dst)+" class="+bin.getClass().getSimpleName()+" solid="+dst.isSolid()+" solidTrans="+dst.isSolidTrans()+" moved="+bin.isMovedThumpable()+" special="+(special.invoke(dst)!=null)+" sourceCollide="+src.testCollideAdjacent(p,d[0]-d[2],d[1]-d[3],0)+" playerCollidable="+p.isCollidable()+" noclip="+p.isNoClip()+" onFloor="+p.isOnFloor());
   out.flush();boolean entered=false;
   for(int j=0;j<20;j++){p.setLastX(p.getX());p.setLastY(p.getY());p.setNextX(p.getX()+vx);p.setNextY(p.getY()+vy);var v=zombie.pathfind.PolygonalMap2.instance.resolveCollision(p,p.getNextX(),p.getNextY(),new org.joml.Vector2f());boolean poly=v.x!=p.getNextX()||v.y!=p.getNextY();
    try{p.postupdate();}catch(Throwable t){out.println("ERROR tick="+j+" "+t);out.flush();throw t;}
    var c=p.getCurrentSquare();entered|=c==dst;out.println("M "+Integer.toHexString(Float.floatToIntBits(p.getX()))+" "+Integer.toHexString(Float.floatToIntBits(p.getY()))+" "+Integer.toHexString(Float.floatToIntBits(p.getZ()))+" "+(c==null?"null":c.x+","+c.y+","+c.z)+" "+(p.isCollidedN()?"N":"-")+(p.isCollidedS()?"S":"-")+(p.isCollidedW()?"W":"-")+(p.isCollidedE()?"E":"-")+" poly="+poly);out.flush();
   }out.println("RESULT "+i+" entered="+entered);out.flush();
  }
 });}
}
