expr <- quote(box::use(utils[load_table = read.csv]))
local({
  box::use(dplyr[pick = select])
  pick
})
