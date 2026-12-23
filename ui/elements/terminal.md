A terminal's screen: what a program wrote, in letters of one width, with
the cursor. Its id says which terminal; in a component that is a record's,
`{id}`. Pressed, it takes the keyboard: what is typed or pasted goes to the
program, and the wheel goes back through the lines that left the top. It
is as wide as its place. Fixed, it is 24 lines high, wherever it is. As
`fill`, it takes the height its column has left, down to the column's
foot, less what comes after it there. It has a least height: two fifths
of the window's, but never under 6 lines nor over 24. Where nothing is
left for it, it is that high and its column scrolls: in a short window,
in a narrow one (where one column holds the whole page), and inside a
card, which has no height to give. While no terminal has
that id, it says "No terminal is open here." When the program has ended,
the screen stays as it was left and takes no typing. An id that is
`sample`, or begins `sample-`, is a fixed screen with no program, for the
gallery: each such id is a screen of its own.

## data
- id: text

## looks
- fixed
- fill
