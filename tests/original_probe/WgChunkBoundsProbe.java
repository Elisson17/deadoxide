import zombie.iso.IsoMetaGrid;

/** The original validity predicate, with no lotheaders loaded. */
public final class WgChunkBoundsProbe {
    public static void main(String[] args) {
        IsoMetaGrid grid = new IsoMetaGrid();
        int[][] bounds = {{-250, -250, 250, 250}, {-2, -1, 3, 4}, {0, 0, 0, 0}};
        int[] positions = {-8001, -8000, -7999, -65, -64, -33, -32, -1, 0, 31, 32, 95,
            96, 127, 128, 159, 160, 8031, 8032, Integer.MIN_VALUE, Integer.MAX_VALUE};
        for (int i = 0; i < bounds.length; i++) {
            grid.minX = bounds[i][0]; grid.minY = bounds[i][1];
            grid.maxX = bounds[i][2]; grid.maxY = bounds[i][3];
            for (int x : positions) for (int y : positions) {
                System.out.println(i + " " + x + " " + y + " " + (grid.isValidChunk(x, y) ? 1 : 0));
            }
        }
    }
}
