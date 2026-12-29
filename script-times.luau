-- Script times: writes how long each Luau script takes to mods\vise.log, every 10 s.
-- For measuring only. It changes nothing in the game; delete it from mods\scripts afterwards.
-- "avg" and "max" are VISE's own figures; "sampled" is the mean of the last tick, read 4 times a second.

local SAMPLE_S = 0.25
local REPORT_S = 10

local since_sample, since_report, samples = 0, 0, 0
local sums = {}
local failed = false

local function step(dt)
    since_sample += dt
    since_report += dt
    if since_sample < SAMPLE_S then return end
    since_sample = 0

    local snap = vise.perf.stats()
    local scripts = snap.scripts or {}
    samples += 1
    for _, s in ipairs(scripts) do
        local name = tostring(s.name or "?")
        sums[name] = (sums[name] or 0) + (s.last_ms or 0)
    end

    if since_report < REPORT_S then return end
    local rows = {}
    for _, s in ipairs(scripts) do
        local name = tostring(s.name or "?")
        table.insert(rows, { name = name, avg = s.avg_ms or 0, max = s.max_ms or 0, sampled = (sums[name] or 0) / samples })
    end
    table.sort(rows, function(a, b) return a.sampled > b.sampled end)
    vise.log(string.format("SCRIPT-TIMES all: avg %.2f ms, max %.2f ms, %d samples", snap.total_avg_ms or 0, snap.total_max_ms or 0, samples))
    for _, r in ipairs(rows) do
        vise.log(string.format("SCRIPT-TIMES   %s: sampled %.2f ms, avg %.2f ms, max %.2f ms", r.name, r.sampled, r.avg, r.max))
    end
    since_report, samples, sums = 0, 0, {}
end

vise.on_tick(function(dt)
    if failed then return end
    local ok, err = pcall(step, dt or 0)
    if not ok then
        failed = true
        vise.log("SCRIPT-TIMES stopped: " .. tostring(err))
    end
end)

vise.log("SCRIPT-TIMES loaded")
