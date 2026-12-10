# zextents: the ORIGINAL IsoChunkMap.calculateZExtentsForChunkMap (and getChunk) over the scripted chunk maps of
# tests/zextents_cases.txt (array widths vs the static chunkGridWidth, both read buffers, an index past the array), then
# IsoCell.setCacheChunk and IsoChunk.updateBuildings (no effect in 42.21.0)
sel zextents && run_case zextents ZExtentsProbe "$HERE/tests/zextents_cases.txt"
