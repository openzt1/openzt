--!strict
local zoo = require("@openzt")

-- How happy the exhibit's animals are, out of 100, with 5 more for each species up to three. nil for an empty one.
local function score(exhibit: zoo.Exhibit): number?
    if #exhibit:animals() == 0 then
        return nil
    end
    local variety = math.min(#exhibit:species(), 3) * 5
    return exhibit:average_happiness() * 100 + variety
end

return score
