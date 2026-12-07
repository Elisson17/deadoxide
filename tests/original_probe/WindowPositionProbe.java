import java.lang.reflect.*;
import java.util.*;
import zombie.core.random.RandStandard;
import zombie.iso.*;
import zombie.iso.objects.IsoDoor;
import zombie.characters.*;
import zombie.network.ServerMap;
public class WindowPositionProbe {
 static final int[][] DOORS={{8277,11696,3},{8278,11696,2},{8303,11699,2},{8302,11688,2},{8130,11662,2},{8116,11681,2}};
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
  IsoPlayer p=new IsoPlayer(cell,new SurvivorDesc(),8277,11696,0);p.setRole(Roles.getDefaultForUser());
  Method classify=IsoPlayer.class.getDeclaredMethod("doContextWindow",IsoDirections.class,zombie.iso.objects.IsoWindow.class,boolean.class);classify.setAccessible(true);
  Field af=IsoPlayer.class.getDeclaredField("contextualActions");af.setAccessible(true);ArrayList<ContextualAction> actions=(ArrayList<ContextualAction>)af.get(p);
  for(int[] d:DOORS){var sq=cell.getGridSquare(d[0],d[1],0);var w=(zombie.iso.objects.IsoWindow)sq.getObjects().get(d[2]);var other=w.getOppositeSquare();var src=(sq.isSolid()||sq.isSolidTrans()||sq.has(zombie.iso.SpriteDetails.IsoFlagType.bed))?other:sq;var dst=src==sq?other:sq;
   var dir=src==sq?(w.isNorth()?IsoDirections.N:IsoDirections.W):(w.isNorth()?IsoDirections.S:IsoDirections.E);
   p.setX(src.x+.5f);p.setY(src.y+.5f);p.setZ(0);p.setCurrent(src);p.setForwardIsoDirection(dir);p.timePressedContext=.125f;
   out.println("WINDOW "+at(sq)+" #"+d[2]+" "+w.sprite.name+" from="+at(src)+" destination="+at(dst)+" solid="+dst.isSolid()+" solidtrans="+dst.isSolidTrans()+" bed="+dst.has(zombie.iso.SpriteDetails.IsoFlagType.bed)+" locked="+w.isLocked()+" permanent="+w.isPermaLocked()+" barricaded="+w.isBarricaded()+" climbHelper="+zombie.iso.objects.IsoWindow.canClimbThroughHelper(p,sq,other,w.isNorth()));out.flush();
   ContextualAction.releaseAll(actions);boolean result=(Boolean)classify.invoke(p,dir,w,false);out.println("  CONTEXT short="+result+" action="+(actions.isEmpty()?"-":actions.get(0).action.name()));out.flush();ContextualAction.releaseAll(actions);
   // Controlled unlocked success; actual ToggleWindow, no callback substitutes.
   w.setIsLocked(false);w.ToggleWindow(p);out.println("  TOGGLE open="+w.IsOpen()+" locked="+w.isLocked()+" sprite="+w.sprite.name+" canClimbThrough="+w.canClimbThrough(p));var params=zombie.ai.states.ClimbThroughWindowPositioningParams.alloc(); zombie.ai.states.ClimbThroughWindowState.getClimbThroughWindowPositioningParams(p,w,params); out.println("POSITION "+d[0]+","+d[1]+" can="+params.canClimb+" counter="+params.isCounter+" start="+params.startX+","+params.startY+" end="+params.endX+","+params.endY);out.flush();
  }
 });}
}
