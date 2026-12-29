-- What players can always say to each other, and why they report someone.
-- They travel as their number here: only ever add to the end.
return table.freeze({
	say = {
		"Hi!", "Follow me", "Wait for me", "Good job!", "Thank you!", "Sorry!", "Yes", "No", "Help!", "Let's go!",
		"Good game", "I have to go",
	},
	reasons = { "Bad language", "Being mean", "Cheating", "Something else" },
})
