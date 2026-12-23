A train goes by a land that never ends, in a lane along the bottom of the
window. The colours follow the clock: dawn, day, dusk and night. Click the
engine for steam, a tree for birds, the sun or the moon for the next time of
day, a cloud to stop or set off. Leave it alone and it waits for you.

## place
- height: 80
- cell: 2
- ground: 7

## times
- dawn: 5
- day: 7.5
- dusk: 17.5
- night: 20

## colours
- high: #6FB1E4
- middle: #93C8EC
- low: #C3E1F3
- sun: #FFD866
- star: #C3E1F3
- cloud: #FFFFFF
- shade: #D3E1EE
- peak: #8FA5C6
- peak-light: #B7C7DE
- hill: #79AE72
- hill-light: #95C684
- pine: #3B8258
- pine-dark: #28633F
- leaf: #5FA75C
- leaf-dark: #43853F
- wood: #7A5236
- wall: #F3E4CB
- roof: #B95A43
- window: #CFE6F5
- grass: #6FBF5F
- earth: #8A6547
- stone: #6E4E36
- rail: #C9D2DC
- ink: #1D1A24
- red: #C0392B
- iron: #3D4250
- brass: #E0B23C
- steel: #AAB4C2
- coach: #3F6F8F
- bird: #2B2A3A

## dawn
- high: #7F8FC4
- middle: #E3A9B5
- low: #FAD2A6
- sun: #FFE3A0
- star: #F4E4EC
- cloud: #FBE3DD
- shade: #E0B4BE
- peak: #8C86B0
- peak-light: #E0B2B8
- hill: #6E9270
- hill-light: #B0B083
- window: #FFDF9E
- grass: #74A765

## dusk
- high: #4B4B87
- middle: #C56A7E
- low: #F6A66A
- sun: #FF9A4D
- star: #E9D6EC
- cloud: #F2B09C
- shade: #B4708C
- peak: #56487A
- peak-light: #C9748A
- hill: #4A5F58
- hill-light: #927A62
- pine: #28523F
- pine-dark: #1B3B33
- leaf: #4D6B43
- leaf-dark: #344F38
- wall: #D9AE93
- roof: #8A3F3D
- window: #FFD98A
- grass: #55794C
- earth: #5E4437
- stone: #48332B
- rail: #C79F98
- coach: #35607C

## night
- high: #0D1430
- middle: #15204A
- low: #233262
- sun: #F4F1D8
- star: #C9D4F5
- cloud: #35446F
- shade: #2A3760
- peak: #1B2549
- peak-light: #33426F
- hill: #17332F
- hill-light: #24493F
- pine: #123029
- pine-dark: #0B211E
- leaf: #1A3B30
- leaf-dark: #112A25
- wood: #33251F
- wall: #4A4A63
- roof: #3A2838
- window: #FFD98A
- grass: #24503F
- earth: #2C211E
- stone: #1F1715
- rail: #66718C
- ink: #07060B
- red: #8E3129
- iron: #262A35
- brass: #B48A2B
- steel: #707A8D
- coach: #284C66
- bird: #C9D4F5

## pens
- y: sun
- a: star
- c: cloud
- u: shade
- e: pine
- p: pine-dark
- n: leaf
- o: leaf-dark
- t: wood
- m: wall
- v: roof
- w: window
- l: sun
- g: brass
- i: grass
- x: stone
- j: rail
- k: ink
- r: red
- d: iron
- s: steel
- b: coach
- f: bird

## layers
- sky
  - is: fill
  - colours: high, middle, low
- stars
  - is: row
  - draws: star, star, twinkle
  - every: 11
  - up: 14 to 31
  - only: night
- sun
  - is: thing
  - draws: sun
  - across: 84
  - up: 21
  - only: day
- low-sun
  - is: thing
  - draws: sun
  - across: 84
  - up: 10
  - only: dawn, dusk
- moon
  - is: thing
  - draws: moon
  - across: 84
  - up: 21
  - only: night
- clouds
  - is: row
  - draws: long-cloud, small-cloud
  - every: 70
  - up: 22 to 28
  - speed: 1.5
- peaks
  - is: ridge
  - colour: peak
  - edge: peak-light
  - height: 5 to 25
  - long: 97
  - sharp: yes
  - speed: 2
- hills
  - is: ridge
  - colour: hill
  - edge: hill-light
  - height: 3 to 13
  - long: 120
  - speed: 6
- houses
  - is: row
  - draws: house
  - every: 260
  - speed: 12
- trees
  - is: row
  - draws: pine, tall-pine, oak, pine, bush
  - every: 19
  - speed: 12
- ground
  - is: fill
  - colours: grass, earth, earth
  - ground: yes
- poles
  - is: row
  - draws: pole
  - every: 90
  - even: yes
  - speed: 26
- tufts
  - is: row
  - draws: tuft, pebble, pebble
  - every: 9
  - up: -7 to -4
  - speed: 26
- track
  - is: row
  - draws: track
  - every: 4
  - up: -2
  - even: yes
  - speed: 26
- train
  - is: thing
  - draws: coach, coach, engine
  - across: 12
  - puffs: smoke
  - every: 0.5

## behaviour
- rests-after: 180
- click
  - train: smoke
  - trees: birds
  - sun: next-time
  - low-sun: next-time
  - moon: next-time
  - clouds: stop-or-go

## hooks
- take: playful
- item-done: smoke from train
- phase-done: smoke from train
- answered: birds from trees
- instance-running: smoke from train

## drawings
### star
```
a
```
### twinkle
```
a
```
```
a
```
```
a
```
```
.
```
### sun
```
..yyyy..
.yyyyyy.
yyyyyyyy
yyyyyyyy
yyyyyyyy
yyyyyyyy
.yyyyyy.
..yyyy..
```
### moon
```
..yyy...
.yyy....
yyy.....
yyy.....
yyyy....
yyyyy.yy
.yyyyyy.
..yyyy..
```
### long-cloud
```
.....cccc......
..cccccccccc...
.cccccccccccccc
uuuuuuuuuuuuuu.
```
### small-cloud
```
...ccc....
.cccccccc.
uuuuuuuuuu
```
### pine
```
....e....
...eee...
...epp...
..eeepp..
.eeeeppp.
...epp...
..eeepp..
.eeeeppp.
eeeeepppp
....t....
....t....
```
### tall-pine
```
...e...
..eep..
..eep..
.eeepp.
..eep..
.eeepp.
eeeeppp
.eeepp.
eeeeppp
...t...
...t...
...t...
```
### oak
```
...nnnn....
.nnnnnnnn..
nnnnnnnnoo.
nnnnnnnnooo
.nnnnnnooo.
..nnnoooo..
....tt.....
....tt.....
....tt.....
```
### bush
```
..nnn..
.nnnnn.
nnnnnoo
```
### house
```
......kk.....
....vvkkvv...
..vvvvvvvvvv.
vvvvvvvvvvvvv
.mmmmmmmmmmm.
.mwwmmmmwwmm.
.mwwmkkmwwmm.
.mmmmkkmmmmm.
```
### pole
```
kkkkk
..t..
k.t.k
..t..
..t..
..t..
..t..
..t..
..t..
..t..
..t..
..t..
..t..
..t..
```
### tuft
```
i.i
iii
```
### pebble
```
xx
```
### track
```
jjjj
xx..
```
### engine
```
..................*.....
.................kddk...
.kkkkkkk.........kddk...
.krrrrrk....kk...kddk...
.krwwrrk...kggk..kddk...
.krwwrrkkkkkkkkkkkkkkkk.
.krrrrrkrrrrrrrrrrrrrrrk
.krrrrrkrrrrrgrrrrrrrrlk
.krrrrrkrrrrrrrrrrrrrrrk
kkkkkkkkkkkkkkkkkkkkkkkk
.dkssk.kssk..kssk.kssk.k
..kssk.kssk..kssk.kssk..
...kk...kk....kk...kk...
```
```
..................*.....
.................kddk...
.kkkkkkk.........kddk...
.krrrrrk....kk...kddk...
.krwwrrk...kggk..kddk...
.krwwrrkkkkkkkkkkkkkkkk.
.krrrrrkrrrrrrrrrrrrrrrk
.krrrrrkrrrrrgrrrrrrrrlk
.krrrrrkrrrrrrrrrrrrrrrk
kkkkkkkkkkkkkkkkkkkkkkkk
.dksdk.kdsk..ksdk.kdsk.k
..kdsk.ksdk..kdsk.ksdk..
...kk...kk....kk...kk...
```
### coach
```
.kkkkkkkkkkkkkk.
.kbbbbbbbbbbbbk.
.kbwwbbwwbbwwbk.
.kbwwbbwwbbwwbk.
.kbbbbbbbbbbbbk.
.kggggggggggggk.
kkkkkkkkkkkkkkkk
..kssk....kssk..
..kssk....kssk..
...kk......kk...
```
### smoke
```
.....
..c..
.ccc.
..c..
.....
```
```
.....
.ccc.
.cccu
.ccu.
.....
```
```
.ccc.
ccccc
ccccu
cccuu
.ccu.
```
```
.c.c.
c.c.c
.c.cu
c.c.u
.c.u.
```
```
.....
.c.c.
..c..
.c.u.
.....
```
### birds
```
f.....f
.ff.ff.
...f...
```
```
.......
fff.fff
...f...
```
```
.......
..fff..
ff...ff
```
```
.......
fff.fff
...f...
```
```
f.....f
.ff.ff.
...f...
```
```
.......
fff.fff
...f...
```
```
.......
..fff..
ff...ff
```
```
.......
fff.fff
...f...
```
```
f.....f
.ff.ff.
...f...
```
```
.......
fff.fff
...f...
```
```
.......
..fff..
ff...ff
```
```
.......
fff.fff
...f...
```
