One place on a `map`: a box around what it holds, which is opened with a press or
with Enter. `spoken` is all of it in one sentence, for whoever cannot see it.
`state` is `working` where somebody is at work in it at this moment, `needs-you`
where the person is asked, and nothing else. `open` holds any words while it is
the one that is open.

A part stands inside the place it is a part of: that one has a `key`, and the
part names it with `within`. `joins` holds any words for the one where all parts
come together again. The look `top` is the one the lines come from.

## data
- spoken: text
- key: text, optional
- within: text, optional
- joins: text, optional
- state: text, optional
- open: text, optional
- call: tool

## looks
- plain
- top

## holds
- elements
