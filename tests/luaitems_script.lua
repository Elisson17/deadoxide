-- luaitems: run by the original game and by the port on the same saved player (LuaItemsProbe). Every line goes through
-- emit(); a call that fails prints ERR on both sides (its message is not compared).
local p = getSpecificPlayer(0)
local inv = p:getInventory()

local function name(o)
    if o == nil then return "nil" end
    if instanceof(o, "InventoryItem") then return o:getFullType() .. "#" .. tostring(o:getID() % 1000) end
    if type(o) == "number" then return string.format("%.4f", o) end
    if instanceof(o, "ArrayList") then
        local s = "["
        for i = 0, o:size() - 1 do s = s .. (i > 0 and " " or "") .. name(o:get(i)) end
        return s .. "]"
    end
    return tostring(o)
end
local function try(label, f)
    local ok, v = pcall(f)
    emit(label .. " = " .. (ok and name(v) or "ERR"))
end
local function tree(c, depth)
    for i = 0, c:getItems():size() - 1 do
        local it = c:getItems():get(i)
        emit(string.rep("  ", depth) .. name(it) .. (it:getContainer() == c and "" or " WRONG CONTAINER")
            .. (p:isPrimaryHandItem(it) and " primary" or "") .. (p:isSecondaryHandItem(it) and " secondary" or "")
            .. (p:isEquippedClothing(it) and " worn" or ""))
        if instanceof(it, "InventoryContainer") then tree(it:getInventory(), depth + 1) end
    end
end
local function state(title)
    emit("== " .. title)
    tree(inv, 0)
    emit("weight " .. name(inv:getCapacityWeight()) .. " free " .. name(inv:getFreeCapacity(p)))
end
state("loaded")

local school = inv:getFirstTypeRecurse("Bag_Schoolbag")
local bag = school:getInventory()
local fanny = bag:getFirstType("Bag_FannyPackFront"):getInventory()
local isFood = function(i) return instanceof(i, "Food") end
local isType = function(i, t) return i:getType() == t end
local heavier = function(a, b) return a:getActualWeight() - b:getActualWeight() end

emit("== searches")
for _, c in ipairs({ inv, bag, fanny }) do
    for _, t in ipairs({ "Apple", "Base.Apple", "Hammer/Axe", "Nails", "KitchenKnife", "Type:Food", "Type:Weapon",
        "Module.Apple", "Nothing", "" }) do
        try("contains " .. t, function() return c:contains(t) end)
        try("contains inv " .. t, function() return c:contains(t, true) end)
        try("containsType " .. t, function() return c:containsType(t) end)
        try("containsTypeRecurse " .. t, function() return c:containsTypeRecurse(t) end)
        try("containsWithModule " .. t, function() return c:containsWithModule(t) end)
        try("getFirstType " .. t, function() return c:getFirstType(t) end)
        try("getFirstTypeRecurse " .. t, function() return c:getFirstTypeRecurse(t) end)
        try("getItemFromType " .. t, function() return c:getItemFromType(t) end)
        try("getItemFromType 3 " .. t, function() return c:getItemFromType(t, true, true) end)
        try("getItemFromType 5 " .. t, function() return c:getItemFromType(t, p, true, false, true) end)
        try("getAllType " .. t, function() return c:getAllType(t) end)
        try("getAllTypeRecurse " .. t, function() return c:getAllTypeRecurse(t) end)
        try("getSomeType " .. t, function() return c:getSomeType(t, 1) end)
        try("getSomeTypeRecurse " .. t, function() return c:getSomeTypeRecurse(t, 2) end)
        try("getSomeTypeRecurse 0 " .. t, function() return c:getSomeTypeRecurse(t, 0) end)
        try("getCountType " .. t, function() return c:getCountType(t) end)
        try("getCountTypeRecurse " .. t, function() return c:getCountTypeRecurse(t) end)
        try("getItemCount " .. t, function() return c:getItemCount(t) end)
        try("getItemCount bags " .. t, function() return c:getItemCount(t, true) end)
        try("getItemCountRecurse " .. t, function() return c:getItemCountRecurse(t) end)
        try("getUsesTypeRecurse " .. t, function() return c:getUsesTypeRecurse(t) end)
        try("getNumberOfItem " .. t, function() return c:getNumberOfItem(t, false, true) end)
        try("FindAndReturn " .. t, function() return c:FindAndReturn(t) end)
        try("FindAndReturn 2 " .. t, function() return c:FindAndReturn(t, 2) end)
        try("FindAll " .. t, function() return c:FindAll(t) end)
        try("getItemsFromType " .. t, function() return c:getItemsFromType(t, true) end)
        try("getItemsFromFullType " .. t, function() return c:getItemsFromFullType(t, true) end)
        try("getBestCondition " .. t, function() return c:getBestConditionRecurse(t) end)
        try("typeEval " .. t, function() return c:getFirstTypeEvalRecurse(t, isFood) end)
        try("typeEvalArg " .. t, function() return c:getAllTypeEvalArgRecurse(t, isType, "Apple") end)
    end
    for _, t in ipairs({ ItemTag.HAMMER, ItemTag.SCREWDRIVER, ItemTag.WRITE, ItemTag.SHARP_KNIFE, ItemTag.KEY_RING }) do
        try("containsTag", function() return c:containsTag(t) end)
        try("containsTagRecurse", function() return c:containsTagRecurse(t) end)
        try("getFirstTagRecurse", function() return c:getFirstTagRecurse(t) end)
        try("getAllTagRecurse", function() return c:getAllTagRecurse(t, ArrayList.new()) end)
        try("getItemFromTag", function() return c:getItemFromTag(t, true, true) end)
        try("getFirstTagEvalRecurse", function() return c:getFirstTagEvalRecurse(t, isFood) end)
        try("getCountTagRecurse", function() return c:getCountTagRecurse(t) end)
    end
    for _, t in ipairs({ "Food", "Weapon", "Container", "Item", "Clothing", "food" }) do
        try("getItemsFromCategory " .. t, function() return c:getItemsFromCategory(t) end)
        try("getFirstCategoryRecurse " .. t, function() return c:getFirstCategoryRecurse(t) end)
        try("getAllCategoryRecurse " .. t, function() return c:getAllCategoryRecurse(t, ArrayList.new()) end)
    end
    try("getAllEval", function() return c:getAllEval(isFood) end)
    try("getAllEvalRecurse", function() return c:getAllEvalRecurse(isFood) end)
    try("getSomeEvalRecurse", function() return c:getSomeEvalRecurse(isFood, 2) end)
    try("getCountEvalRecurse", function() return c:getCountEvalRecurse(isFood) end)
    try("getFirstEvalArgRecurse", function() return c:getFirstEvalArgRecurse(isType, "Pencil") end)
    try("containsEvalArgRecurse", function() return c:containsEvalArgRecurse(isType, "Pencil") end)
    try("eval error", function() return c:getAllEvalRecurse(function(i) return i.nothing.at.all end) end)
    try("eval truthy", function() return c:getAllEvalRecurse(function(i) return 1 end) end)
    try("getBestEvalRecurse", function() return c:getBestEvalRecurse(function() return true end, heavier) end)
    try("getBestTypeEvalRecurse", function() return c:getBestTypeEvalRecurse("Apple", heavier) end)
    try("getBestEvalArgRecurse", function()
        return c:getBestEvalArgRecurse(function() return true end, function(a, b, x) return x end, 1)
    end)
    local list = ArrayList.new()
    try("getAllType into", function() return c:getAllType("Apple", list) end)
    try("getSomeType into", function() return c:getSomeType("Nails", 2, list) end)
    try("list", function() return list end)
    try("getItemCount", function() return c:getItemCount() end)
    try("getContentsWeight", function() return c:getContentsWeight() end)
    try("getCharacter", function() return c:getCharacter() == p end)
    try("isInCharacterInventory", function() return c:isInCharacterInventory(p) end)
    try("isInside", function() return c:isInside(school) end)
    try("getOutermostContainer", function() return c:getOutermostContainer() == inv end)
    try("getEffectiveCapacity", function() return c:getEffectiveCapacity(p) end)
    try("isFull", function() return c:isFull(p) end)
    try("getWorldItem", function() return c:getWorldItem() end)
    try("getSourceGrid", function() return c:getSourceGrid() end)
end
local pencil = fanny:getItems():get(0)
for _, c in ipairs({ inv, bag, fanny }) do
    try("containsID", function() return c:containsID(pencil:getID()) end)
    try("getItemWithID", function() return c:getItemWithID(pencil:getID()) end)
    try("getItemById", function() return c:getItemById(pencil:getID()) end)
    try("getItemWithIDRecursiv", function() return c:getItemWithIDRecursiv(pencil:getID()) end)
    try("getItemById none", function() return c:getItemById(5) end)
    try("contains item", function() return c:contains(pencil) end)
    try("containsRecursive", function() return c:containsRecursive(pencil) end)
    try("haveThisKeyId", function() return c:haveThisKeyId(5) end)
end

emit("== room")
for _, c in ipairs({ inv, bag, fanny }) do
    for _, w in ipairs({ 0, 0.5, 3.004, 8, 15, 60 }) do
        try("hasRoomFor " .. w, function() return c:hasRoomFor(p, w) end)
        try("hasRoomFor nobody " .. w, function() return c:hasRoomFor(nil, w) end)
    end
    for i = 0, inv:getItems():size() - 1 do
        local it = inv:getItems():get(i)
        try("hasRoomFor " .. name(it), function() return c:hasRoomFor(p, it) end)
        try("isItemAllowed " .. name(it), function() return c:isItemAllowed(it) end)
    end
    try("isItemAllowed nil", function() return c:isItemAllowed(nil) end)
end
local ring = inv:getFirstTypeRecurse("KeyRing"):getInventory()
try("ring apple", function() return ring:isItemAllowed(inv:getFirstType("Apple")) end)
try("ring room", function() return ring:hasRoomFor(p, inv:getFirstType("Apple")) end)
local rack = ItemContainer.new("clothingrack", nil, nil)
try("rack axe", function() return rack:isItemAllowed(inv:getFirstType("Axe")) end)
try("rack belt", function() return rack:isItemAllowed(inv:getFirstType("Belt2")) end)
try("rack room", function() return rack:hasRoomFor(p, inv:getFirstType("Belt2")) end)

emit("== item state")
local getters = { "getEatType", "getPourType", "getDigType", "getFabricType", "getAttachmentType", "getEquipSound",
    "getUnequipSound", "getEatTime", "isTwoHandWeapon", "isRequiresEquippedBothHands", "isDisappearOnUse",
    "isKeepOnDeplete", "getMaxAmmo", "getModule", "IsInventoryContainer", "IsDrainable", "IsWeapon", "IsClothing",
    "isHumanCorpse", "getCondition", "getConditionMax", "getCurrentAmmoCount", "getHaveBeenRepaired",
    "getRemoteControlID", "isInfected", "getWetCooldown", "getItemCapacity", "getR", "getG", "getB", "isActivated",
    "getKeyId", "getJobType", "getJobDelta", "isEquipped", "isInPlayerInventory", "isCooked", "isBurnt",
    "getOffAge", "getOffAgeMax", "getBodyLocation", "canBeEquipped", "isFavorite" }
local own = {
    Food = { "getHungChange", "getBaseHunger", "getHungerChange", "getThirstChange", "getThirstChangeUnmodified",
        "getEnduranceChange", "getEnduranceChangeUnmodified", "getStressChange", "getStressChangeUnmodified",
        "getBoredomChange", "getBoredomChangeUnmodified", "getUnhappyChange", "getUnhappyChangeUnmodified",
        "getFatigueChange", "getPainReduction", "getFluReduction", "getPoisonPower", "getCalories",
        "getCarbohydrates", "getLipids", "getProteins", "isFrozen", "isRotten", "isFresh", "getHeat", "getAge",
        "getFoodType", "getHerbalistType" },
    HandWeapon = { "isRanged", "haveChamber", "isRoundChambered", "isContainsClip", "isJammed", "getMinDamage",
        "getMagazineType", "getSwingSound", "getSubCategory" },
    DrainableComboItem = { "getReplaceOnDeplete", "getReplaceOnDepleteFullType" },
    Clothing = { "isWorn" },
}
local function all(c)
    for i = 0, c:getItems():size() - 1 do
        local it = c:getItems():get(i)
        for _, m in ipairs(getters) do try(m .. " " .. name(it), function() return it[m](it) end) end
        emit("user " .. tostring(it:getUser() == p) .. tostring(it:getUser() == nil))
        for _, class in ipairs({ "Food", "HandWeapon", "DrainableComboItem", "Clothing" }) do
            local list = own[class]
            if instanceof(it, class) then
                for _, m in ipairs(list) do try(m .. " " .. name(it), function() return it[m](it) end) end
            end
        end
        if instanceof(it, "InventoryContainer") then all(it:getInventory()) end
    end
end
all(inv)
for _, class in ipairs({ "InventoryItem", "GameEntity", "IsoObject", "Food", "Literature", "IsoPlayer", "IsoGameCharacter",
    "IsoMovingObject", "Nothing" }) do
    try("instanceof " .. class, function()
        return tostring(instanceof(inv:getFirstType("Apple"), class)) .. tostring(instanceof(p, class))
            .. tostring(instanceof(inv:getItems(), class))
    end)
end
do
    local it = inv:getFirstType("Apple")
    it:setJobType("Eat")
    it:setJobDelta(0.25)
    it:setFavorite(true)
    it:setHungChange(-0.1)
    it:setThirstChange(-0.05)
    it:setCalories(33)
    it:setCarbohydrates(2)
    it:setLipids(3)
    it:setProteins(4)
    it:setPoisonPower(7)
    it:setInfected(true)
    it:setHaveBeenRepaired(2)
    it:setCurrentAmmoCount(3)
    it:setItemCapacity(5)
    it:setRemoteControlID(9)
    for _, m in ipairs({ "getJobType", "getJobDelta", "isFavorite", "getHungChange", "getHungerChange",
        "getThirstChange", "getCalories", "getCarbohydrates", "getLipids", "getProteins", "getPoisonPower",
        "isInfected", "getHaveBeenRepaired", "getCurrentAmmoCount", "getItemCapacity", "getRemoteControlID",
        "getUnequippedWeight" }) do
        try("changed " .. m, function() return it[m](it) end)
    end
    local h = inv:getFirstType("Hammer")
    h:setRoundChambered(true)
    h:setContainsClip(true)
    h:setJammed(true)
    for _, m in ipairs({ "isRoundChambered", "isContainsClip", "isJammed" }) do
        try("changed " .. m, function() return h[m](h) end)
    end
end

emit("== worn")
local function worn()
    local w = p:getWornItems()
    for i = 0, w:size() - 1 do emit("  " .. name(w:get(i):getItem()) .. " " .. tostring(w:get(i):getLocation())) end
    emit("weight " .. name(inv:getCapacityWeight()))
end
worn()
for _, l in ipairs({ ItemBodyLocation.BELT, ItemBodyLocation.HAT, ItemBodyLocation.SHOES }) do
    try("getWornItem", function() return p:getWornItem(l) end)
end
local belt, shoes, socks = inv:getFirstType("Belt2"), inv:getFirstType("Shoes_Random"), inv:getFirstType("Socks_Long")
try("remove belt", function() p:removeWornItem(belt) return p:getWornItem(ItemBodyLocation.BELT) end)
try("remove again", function() p:removeWornItem(belt) return p:isEquippedClothing(belt) end)
try("remove shoes", function() p:removeWornItem(shoes, false) return shoes:isWorn() end)
worn()
try("wear belt", function() p:setWornItem(ItemBodyLocation.BELT, belt) return belt:isWorn() end)
try("wear shoes", function() p:setWornItem(shoes:getBodyLocation(), shoes) return shoes:isWorn() end)
worn()
try("belt twice", function() p:setWornItem(ItemBodyLocation.BELT, belt) return belt:isEquipped() end)
try("socks as shoes", function() p:setWornItem(ItemBodyLocation.SHOES, socks) return shoes:isWorn() end)
worn()
try("socks back", function() p:setWornItem(ItemBodyLocation.SOCKS, socks) return socks:isWorn() end)
try("dress for a jacket", function() p:setWornItem(ItemBodyLocation.JACKET, inv:getFirstType("Dress_long_Straps")) return nil end)
try("fanny on", function()
    local f = inv:getFirstType("Bag_FannyPackFront")
    p:setWornItem(f:canBeEquipped(), f)
    return p:getWornItem(f:canBeEquipped())
end)
worn()
try("fanny off", function() local f = inv:getFirstType("Bag_FannyPackFront") p:removeWornItem(f) return f:isEquipped() end)
p:setWornItem(ItemBodyLocation.SHOES, shoes)
worn()

emit("== uses")
for i = 0, inv:getItems():size() - 1 do
    local it = inv:getItems():get(i)
    for _, m in ipairs({ "getCurrentUses", "getUses", "getMaxUses", "getCurrentUsesFloat", "getActualWeight" }) do
        try(m .. " " .. name(it), function() return it[m](it) end)
    end
end
for _, t in ipairs({ "Apple", "Battery", "Nails", "Hammer" }) do
    local it = fanny:getFirstType(t) or inv:getFirstType(t)
    for _, n in ipairs({ 3, 1, 0, -2 }) do
        try("set " .. t .. " " .. n, function() it:setCurrentUses(n) return it:getCurrentUses() end)
        try("float", function() return it:getCurrentUsesFloat() end)
        try("weight", function() return it:getUnequippedWeight() end)
    end
    it:setCurrentUses(1)
end

emit("== hands")
local events = {}
local onP = function(c, i) emit("OnEquipPrimary " .. tostring(c == p) .. " " .. name(i)) end
local onS = function(c, i) emit("OnEquipSecondary " .. tostring(c == p) .. " " .. name(i)) end
Events.OnEquipPrimary.Add(onP)
Events.OnEquipSecondary.Add(onS)
local axe = inv:getFirstType("Axe")
local hammer = inv:getFirstType("Hammer")
p:setPrimaryHandItem(axe)
p:setPrimaryHandItem(axe)
p:setSecondaryHandItem(axe)
state("axe in both hands")
p:setSecondaryHandItem(hammer)
try("removeFromHands other", function() return p:removeFromHands(school) end)
try("removeFromHands hammer", function() return p:removeFromHands(hammer) end)
state("axe in one hand")
p:setSecondaryHandItem(school)
for _, w in ipairs({ axe, hammer, pencil }) do
    try("held bag room", function() return bag:hasRoomFor(p, w) end)
end

emit("== moves")
local apple = inv:getFirstType("Apple")
local innerApple = bag:getFirstType("Apple")
try("add apple to bag", function() return bag:AddItem(apple) end)
state("apple in the bag")
try("add again", function() return bag:AddItem(apple) end)
state("same")
try("axe to the inner bag", function() return fanny:AddItem(axe) end)
state("axe out of the hand")
try("bag into itself", function() return bag:AddItem(school) end)
try("bag into its inner bag", function() return fanny:AddItem(school) end)
try("inner bag out", function() return inv:AddItem(fanny:getContainingItem()) end)
state("inner bag out")
try("pencil still there", function() return pencil:getContainer() == fanny end)
try("pencil outermost", function() return fanny:getOutermostContainer() == inv end)
try("remove school", function() inv:Remove(school) return school:getContainer() end)
state("school out")
try("its outermost", function() return bag:getOutermostContainer() == bag end)
try("its character", function() return bag:getCharacter() end)
try("its items", function() return bag:getItems() end)
try("apple out of the loose bag", function() return inv:AddItem(innerApple) end)
try("loose bag's items", function() return bag:getItems() end)
try("school into fanny", function() return fanny:AddItem(school) end)
state("school in fanny")
try("Remove of another container's", function() inv:Remove(pencil) return pencil:getContainer() == fanny end)
try("DoRemoveItem", function() fanny:DoRemoveItem(pencil) return pencil:getContainer() end)
try("Remove type", function() inv:Remove("Apple") return inv:getItemCount("Apple") end)
try("Remove item type", function() return inv:Remove(ItemType.LITERATURE) end)
try("RemoveOneOf", function() return inv:RemoveOneOf("Base.Nails", true) end)
try("RemoveOneOf", function() return inv:RemoveOneOf("Nails", true) end)
try("RemoveOneOf not inside", function() return inv:RemoveOneOf("Nails", false) end)
try("RemoveOneOf none", function() return inv:RemoveOneOf("Nothing", true) end)
state("some removed")
try("RemoveAll", function() return bag:RemoveAll("Apple") end)
try("RemoveAll 1", function() return bag:RemoveAll("Base.Screwdriver", 1) end)
try("removeItemWithID", function() return inv:removeItemWithID(hammer:getID()) end)
try("removeItemWithIDRecurse", function() return inv:removeItemWithIDRecurse(axe:getID()) end)
try("removeItemWithIDRecurse again", function() return inv:removeItemWithIDRecurse(axe:getID()) end)
state("by id")
local floor = ItemContainer.new("floor", nil, nil)
try("pencil to the floor list", function() return floor:AddItem(pencil) end)
try("floor", function() return floor:getItems() end)
try("pencil's container", function() return pencil:getContainer() == floor end)
try("floor room", function() return floor:hasRoomFor(p, 49) end)
try("bag to the floor list", function() return floor:AddItem(fanny:getContainingItem()) end)
try("floor weight", function() return floor:getCapacityWeight() end)
try("fanny out", function() return fanny:getOutermostContainer() == floor end)
state("fanny on the floor")
try("pencil back", function() return inv:AddItem(pencil) end)
try("floor", function() return floor:getItems() end)
floor:clear()
try("fanny's container after clear", function() return fanny:getContainingItem():getContainer() == floor end)
try("fanny back", function() return inv:AddItem(fanny:getContainingItem()) end)
local both = ArrayList.new()
both:add(axe)
both:add(hammer)
try("AddItems", function() return inv:AddItems(both) end)
state("back")
fanny:removeAllItems()
state("fanny emptied")
Events.OnEquipPrimary.Remove(onP)
Events.OnEquipSecondary.Remove(onS)
