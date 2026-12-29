--!strict
local zoo = require("@openzt")
local score = require("./scoring")

-- Kept with the zoo.
local saved = zoo.saved({ visits = 0, best = 0 })

zoo.on("month_started", function(_event)
    local total, count = 0, 0
    local worst: zoo.Exhibit? = nil
    local worst_score = math.huge

    for _, exhibit in zoo.exhibits() do
        local exhibit_score = score(exhibit)
        if exhibit_score then
            total += exhibit_score
            count += 1
            if exhibit_score < worst_score then
                worst, worst_score = exhibit, exhibit_score
            end
        end
    end
    if count == 0 then
        return
    end

    local average = total / count
    saved.visits += 1
    zoo.log(`visit {saved.visits}: {count} exhibits, average score {math.floor(average)}`)
    if average > saved.best then
        saved.best = average
        zoo.cash.add(1000)
        zoo.message(zoo.text("inspector-record", { score = math.floor(average) }))
    end
    if worst and worst_score < 40 then
        zoo.message(zoo.text("inspector-warning", { exhibit = worst:name() }), { priority = "high" })
    end
end)
