module Consumer {
  import Front from "./front"
  import NestedTop from "./nestedTop"
  import Public from "./namespace"
  import Qualified from "./qualified"
  import Selected from "./selected"
  import Whole from "./whole"
  pure val total = Front::width + Public::Goods::width + Selected::price
  pure val widths = Qualified::Goods::width + Whole::Goods::width + NestedTop::Pantry::Stock::Goods::width
}
