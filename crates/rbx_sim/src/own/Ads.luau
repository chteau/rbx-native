-- `rbxnative.Ads`: ads on phones, in a game exported with them. Everywhere
-- else there never is one to show, so a game needs no other way of asking.
-- When an ad may come is the engine's to decide: this asks and hears.

local Signal = import("Signal")

local Ads = {
	-- { rewarded, interstitial, choices, report, done = { id, shown, earned } }:
	-- what the engine last said, nil without ads.
	now = nil,
}

local public = {}
Ads.api = public

local sayChanged, sayClosed
-- `(kind, available)`: one is there to show now, or no longer.
public.AvailableChanged, sayChanged = Signal.new()
-- `(kind, shown, earned)`: the game goes on.
public.Closed, sayClosed = Signal.new()

local PARTS = { Rewarded = "rewarded", Interstitial = "interstitial" }

local waiting = {} -- number -> { thread, kind }
-- Not from 1: what became of the ad in the world before is still told.
local last = math.random(1, 2 ^ 30)

-- Whether there is an ad to show now: "Rewarded", if you don't say, or
-- "Interstitial".
function public:IsAvailable(kind)
	local part = PARTS[kind or "Rewarded"]
	if not part then
		error(`there are no {tostring(kind)} ads: say "Rewarded" or "Interstitial"`, 2)
	end
	return Ads.now ~= nil and Ads.now[part] == true
end

local function show(kind)
	if not public:IsAvailable(kind) then
		return false, false
	end
	last += 1
	waiting[last] = { thread = coroutine.running(), kind = kind }
	host.request("ShowAd", { kind = kind, id = last })
	return coroutine.yield()
end

-- Shows an ad the player asked for, and waits for its end. Gives whether they
-- watched it whole: only then is there something to give them.
function public:ShowRewarded()
	local _, earned = show("Rewarded")
	return earned
end

-- Shows an ad between two rounds, if one may come now. Gives whether one did.
function public:ShowInterstitial()
	local shown = show("Interstitial")
	return shown
end

table.freeze(public)

function Ads.update(now)
	local before = Ads.now or {}
	Ads.now = now
	for kind, part in PARTS do
		local is = now ~= nil and now[part] == true
		if (before[part] == true) ~= is then
			sayChanged(kind, is)
		end
	end
	local done = now and now.done
	local one = done and waiting[done.id]
	if one then
		waiting[done.id] = nil
		sayClosed(one.kind, done.shown, done.earned)
		task.spawn(one.thread, done.shown, done.earned)
	end
end

return Ads
