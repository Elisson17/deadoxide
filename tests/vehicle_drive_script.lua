-- vehicledrive: a car beside the player, its driver, its engine, and the speed while the player holds Forward (W).
-- For the original's window (a mod, after "click to start", or pasted in the debug Lua console): Lua cannot press the
-- key, so hold W yourself from "hold W" until "done". Stand on an open, straight, paved road.
-- Expected, from CarController's forces and two driven wheels (not measured in the original): about 12.6 km/h at 1 s,
-- 25 at 2 s, 37 at 3 s.
local emit = emit or print
local p = getSpecificPlayer(0)
local v = p:getVehicle() or addVehicle("Base.CarNormal", p:getX() + 3, p:getY(), p:getZ())
v:repair()
v:cheatHotwire(true, false)
if not p:getVehicle() then v:enter(0, p) end
v:tryStartEngine()
local first, last, told
local function tick()
    if not v:isEngineRunning() then return end
    if not told then told = true emit("hold W") end
    local speed, now = v:getCurrentSpeedKmHour(), getTimestampMs()
    if not first then
        if speed < 0.5 then return end
        first, last = now, now - 250
    end
    if now - last >= 250 then
        last = now
        emit(string.format("t %.2f s  speed %.2f km/h", (now - first) / 1000, speed))
    end
    if now - first >= 5000 then
        Events.OnTick.Remove(tick)
        emit("done")
    end
end
Events.OnTick.Add(tick)
