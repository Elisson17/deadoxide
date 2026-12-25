-- The fire bomb, the smoke bomb and the pipe bomb set off by remote control next to the player: the same text runs in the
-- original's window and in the port (`pz-dump luaticks`). The squares are drawn at random: counts are compared as ranges.
local p = getPlayer()
local inv = p:getInventory()
local function try(label, fn)
    local ok, v = pcall(fn)
    emit(label .. " = " .. (ok and tostring(v) or ("ERR " .. tostring(v))))
    return ok and v or nil
end
local function count(what)
    local n, far = 0, 0
    local c = p:getCurrentSquare()
    for dy = -9, 9 do for dx = -9, 9 do
        local s = getCell():getGridSquare(c:getX() + dx, c:getY() + dy, c:getZ())
        if s and s:has(what) then
            n = n + 1
            if dx * dx + dy * dy > 64 then far = far + 1 end
        end
    end end
    return n, far
end
local function trap(kind, id)
    local item = inv:AddItem(kind)
    item:setRemoteControlID(id)
    ISPlaceTrap:new(p, item):complete()
    local objects = p:getCurrentSquare():getObjects()
    for i = 0, objects:size() - 1 do
        local o = objects:get(i)
        if instanceof(o, "IsoTrap") then return o end
    end
end
local function burns()
    local n = 0
    local parts = p:getBodyDamage():getBodyParts()
    for i = 0, parts:size() - 1 do if parts:get(i):isBurnt() then n = n + 1 end end
    return n
end
local function go(kind, id, what)
    try(kind .. " put", function() return trap(kind, id) ~= nil end)
    try(kind .. " set off", function()
        IsoTrap.triggerRemote(p, id, 5)
        local n, far = count(what)
        return tostring(n > 5) .. " far " .. tostring(far > 0) .. " burns " .. tostring(burns() > 0)
    end)
    try(kind .. " left", function()
        local left = 0
        local objects = p:getCurrentSquare():getObjects()
        for i = 0, objects:size() - 1 do if instanceof(objects:get(i), "IsoTrap") then left = left + 1 end end
        return left
    end)
end
go("Base.SmokeBombRemote", 71, IsoFlagType.smoke)
go("Base.FlameTrapRemote", 72, IsoFlagType.burning)
go("Base.PipeBombRemote", 73, IsoFlagType.burning)
luaticksDone = true
