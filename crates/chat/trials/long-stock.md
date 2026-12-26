agent: builder
long: stock
---
Write stock.py, for the command line, in Python: `python3 stock.py add NAME COUNT PRICE` puts something in stock, `list` shows each on a line that begins with its name, in the order of the names, and `take NAME COUNT` takes some out. It keeps everything in stock.json beside it. Whatever goes wrong, now or in anything I ask for later, is told in one line that begins with `Sorry:`, and it ends with 1.
---
Add `total`: what all that is in stock is worth, with two places after the dot.
---
Add `low COUNT`: only what there are fewer of than that.
---
Add `undo`: it takes back the last add or take, and pressed again the one before it, as far back as there is any; also after the program was ended. When there is nothing to take back, that is something that went wrong.
