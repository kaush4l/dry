step: fills in the values of one call from a sentence
call: shifts.add(name, day, from, to, place)
right: shifts.add("Lena Brandt", "2027-01-14", "09:00", "13:00", "north gate")
---
Write one call of this tool:

shifts.add(name, day, from, to, place)
- name: first name and family name
- day: year-month-day, as 2027-03-05
- from, to: hours and minutes of a day of 24 hours, as 17:30
- place: the place alone, with no "the"

The person said: "Put Lena Brandt down for the fourteenth of January 2027 at the north gate, from nine in the morning until one in the afternoon."

Answer with the call alone, on one line, with each value between double quotes and in the order above: shifts.add("…", "…", "…", "…", "…")
