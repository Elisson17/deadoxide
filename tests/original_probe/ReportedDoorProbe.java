import java.lang.reflect.*;
import java.util.*;
import zombie.core.random.RandStandard;
import zombie.iso.*;
import zombie.iso.objects.IsoDoor;
import zombie.characters.*;
import zombie.network.ServerMap;
public class ReportedDoorProbe {
 static final int[][] DOORS={{8287,11660,3},{8251,11670,3},{8136,11670,2},{8135,11670,3}};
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
  IsoPlayer p=new IsoPlayer(cell,new SurvivorDesc(),8287,11660,0);p.setRole(Roles.getDefaultForUser());
  Method inside=IsoDoor.class.getDeclaredMethod("canBeOpenFromInside",IsoGameCharacter.class);inside.setAccessible(true);
  Method obstruct=IsoDoor.class.getDeclaredMethod("isDoorObstructed",IsoObject.class);obstruct.setAccessible(true);
  Field trying=IsoDoor.class.getDeclaredField("wasTryingToggleLockedDoor");trying.setAccessible(true);
  for(int[] d:DOORS){var sq=cell.getGridSquare(d[0],d[1],0);IsoDoor door=(IsoDoor)sq.getObjects().get(d[2]);var other=door.getOppositeSquare();
   out.println("DOOR "+at(sq)+" #"+d[2]+" "+door.sprite.name+" north="+door.getNorth()+" open="+door.IsOpen()+" locked="+door.isLocked()+" byKey="+door.isLockedByKey()+" key="+door.getKeyId()+" obstructed="+obstruct.invoke(null,door)+" barricaded="+door.isBarricaded()+" forceLocked="+door.getProperties().has("forceLocked"));
   IsoGridSquare[] sides={sq,other};for(var s:sides){p.setX(s.x+.5f);p.setY(s.y+.5f);p.setZ(0);p.setCurrent(s);out.println("  SIDE "+at(s)+" actorOutside="+p.isOutside()+" roomMatches="+(p.getCurrentSquare().getRoom()==sq.getRoom()||p.getCurrentSquare().getRoom()==other.getRoom())+" canBeOpenFromInside="+inside.invoke(door,p));}
   // Controlled locked, keyless starting state; outside first. No callback stubs.
   Arrays.sort(sides,Comparator.comparing(IsoGridSquare::isOutside).reversed());
   for(var s:sides){if(door.IsOpen())break;p.setX(s.x+.5f);p.setY(s.y+.5f);p.setZ(0);p.setCurrent(s);door.setLockedByKey(false,false);door.setLocked(true);int key=door.checkKeyId();boolean hasKey=p.getInventory().haveThisKeyId(key)!=null;
    out.print("  TOGGLE from="+s.x+","+s.y+" outside="+p.isOutside()+" key="+key+" beforeLocked="+door.isLocked()+" beforeByKey="+door.isLockedByKey()+" hasKey="+hasKey+" roleUnlock="+p.getRole().hasCapability(Capability.CanOpenLockedDoors));
    try{door.ToggleDoorActual(p);out.println(" returned=true open="+door.IsOpen()+" locked="+door.isLocked()+" byKey="+door.isLockedByKey()+" tryingLocked="+trying.getBoolean(door)+" sprite="+door.sprite.name);}catch(Throwable t){out.println(" returned=false error="+t+" open="+door.IsOpen()+" locked="+door.isLocked()+" byKey="+door.isLockedByKey());t.printStackTrace();break;}
   }out.flush();
  }
 });}
}
