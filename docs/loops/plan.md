# Loops on a canvas: what is settled

2026-12-23. The design is `design.md` beside this, its faults are
`critic.md`. Where they differ, the faults win; where this file says something,
this file wins. The owner's words stand at the top of `design.md`.

1. **The super agent only makes, guides and judges.** It makes sub-agents and
   teams, sets what is done when, nudges, sends back, stops, and looks back. It
   has no file, command or screen, and a test holds that.
2. **The person is asked for no shape, team, model or place.** The page shows
   what was chosen.
3. **A shape of work is a file** with its numbers and words behind keys. Which
   shape it is, code reads from the form: a measure means round by round; two
   parts that do not need each other mean side by side; else once. The super
   agent cannot name a shape wrongly.
4. **Alone, work is in the main folder.** As soon as two may be at work, each
   works in its own copy of the same kept state, and only code writes main, by
   joining one part at a time. A join is written down before it is done and is
   finished or put back after the app was closed. Nothing is written over in
   silence and nothing half is taken in. After it the whole is tried.
5. **A copy stays on the kind of machine its main is on.** Nothing made in the
   sandbox comes onto this computer by a join. Own machines come later.
6. **Servers, ports, output and stop belong to the folder**, not the machine.
7. **One change of the app at a time**, the Chat page included.
8. **No more questions to the person than without parts or rounds.** A yes for
   the quest holds for its folder and the copies code made of it.
9. **Round by round**: the measure's files are kept in the app's records and
   written anew for each run; a round is better only beyond the spread and a
   least gain; the third time without gain ends it with the best, and it is told
   that the number was not reached. There is no limit of rounds that get better.
10. **Requests wait in line** for each model server: what the person just said
    first, then the super agent, then the items in turn. How many at once is a
    number per server.
11. **The box at the top always gives a new quest.** An opened loop has its own
    box at its foot, which also sends a part back. The person's words are
    kept to the letter by code and reach every open item before it closes.
    Sending back works after the end too.
12. **The canvas says only what is so.** Only who is answered now, or runs a
    command, is drawn as at work. A round without a number has no height. Tiles
    stay in their places; what needs the person is a strip at the top. Facts of
    the moment are seen by every window, with their time.

| step | what | state |
|---|---|---|
| 0 | what two at once would break today: 6 and 7 | built: runs and ports by folder ([runs.mjs](../../unkernel/runs.mjs), [programs.rs](../../crates/agent/src/computer/programs.rs)); one change of the app at a time ([turn.rs](../../crates/app/src/desk/turn.rs)). Since step 4 each wish of a quest says which item it is for, and one that waits holds up no other |
| 1 | the canvas, over what is there; the line for the model | built: the line ([line.rs](../../crates/engine/src/inference/line.rs)), what goes on at this moment ([now.rs](../../crates/app/src/quests/now.rs)), a quest's short name, the page ([super-agent.md](../../ui/pages/super-agent.md), [shown.rs](../../crates/app/src/quests/shown.rs), [signs.rs](../../crates/app/src/tasks/signs.rs)). Forks and copies came with step 4; own machines are in no record yet. Since 2026-12-24 it is a map ([super-agent.md](../super-agent.md), 8): a place for each task and each of its parts, with lines between them ([map.md](../../ui/elements/map.md), [map.rs](../../crates/app/src/tasks/map.rs)), and what is open beside it, in short or in its details ([opened.rs](../../crates/app/src/quests/opened.rs), [steps.rs](../../crates/app/src/quests/steps.rs)). How a turn ended is written and read in one place ([how.rs](../../crates/chat/src/quest/how.rs)), so its sign and its words, in the app's language, are what the engine meant. From seven on a place has only its signs, in one line |
| 2 | guiding and sending back | built: words said meanwhile, sending back, leaving out ([heard.rs](../../crates/chat/src/job/heard.rs)), sub-agents for one quest ([who.rs](../../crates/chat/src/job/who.rs)), the super agent's moment for new words ([lead.rs](../../crates/chat/src/quest/lead.rs)), the box and Send back ([ask.rs](../../crates/app/src/quests/ask.rs), [loop-say.md](../../ui/components/loop-say.md)). Three tries with the model on this Mac: the words reached all work each time. A page and two text files came out without cents. One of them, sent back after its end for another reason, was changed from 5 to 5.00, since its "done when" said so. An item's "done when" stays as it was first written; what was said since, or sent back with it, now stands after it, on the page, in the two sentences and in the letter of who makes and who tries it, and counts first. Of 4's structure (parts side by side, a change of the app that names its key) nothing is checked yet |
| 3 | shapes, round by round | built: the two shapes as files ([once.md](../../crates/chat/shipped/shapes/once.md), [round-by-round.md](../../crates/chat/shipped/shapes/round-by-round.md)), read from the form's `measure:`; the rules ([job/rounds.rs](../../crates/chat/src/job/rounds.rs)); copies, measuring and taking in ([quest/rounds.rs](../../crates/chat/src/quest/rounds.rs), [desk.rs](../../crates/chat/src/desk.rs)); a sign for a round of more than one change ([watch.rs](../../crates/chat/src/quest/watch.rs)); the bars ([signs.rs](../../crates/app/src/tasks/signs.rs), [loop-tile.md](../../ui/components/loop-tile.md)). Tries with the model on this Mac, the middle of five runs: a report, 25 ms wanted, 706 → 17 ms in one round. Primes, as fast as it gets, stopped and gone on after round 2: 319 ms before, then 46.4 (kept), 22.7 (kept), 25.7, 27.4, 23.2 (put aside), ended with round 2, 32 min, output the same for 165 numbers. Before there was the sign, the model did many changes in one round and measured for itself. Left: a number wanted that is said anew later is not followed by the code; other work on the computer makes times worse than they are; a quest forgotten before its end leaves its copies |
| 4 | side by side, copies and joins | built: the shape ([side-by-side.md](../../crates/chat/shipped/shapes/side-by-side.md)), the rules of a part ([job/parts.rs](../../crates/chat/src/job/parts.rs)), several at work in one quest, copies, joins and what two changed ([quest/parts.rs](../../crates/chat/src/quest/parts.rs), [desk.rs](../../crates/chat/src/desk.rs)), the parts' places and where they meet ([map.rs](../../crates/app/src/tasks/map.rs)). Tries with the model on this Mac, a site of three pages, one try each. The super agent gives a small site as one item unless it is asked for more: 10 min. Asked for a builder for each page, one after another in the folder: 15 min. The same in copies, two at once at this one server, which the app does by itself only for a server elsewhere: 26 min, and 24 after the parts were told to write no README of the whole. All were made and found right. In copies two asked the one server at once, which made each slower, and each time both had changed one file (README and DESIGN, then style.css), which a third had to join: 6 to 8 min of it. So here parts did not help, and the app goes in turn at this server. Left to itself it had all three made and found right after 14 min (other work ran on the computer), and took 10 more, as the last look had them tried again and the model wrote its calls wrongly. Before each was told what the others make, the first made all three pages. After two reviews: a file may become a folder, `.git` is never joined, what is left out is told, a long comparison comes whole, a stop finishes a join and ends what runs in the sandbox. The commands were run in the small Linux of the sandbox too. Left: two who add to one shared file always need a third, also where their lines do not touch; what a server elsewhere gains is not measured |
