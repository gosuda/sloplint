module tour/span

sig Node {
  edge: Node -> Node
}

// a thirteen-line comprehension argument stays below the span rung
pred short[n: Node] {
  reachable[
    {x: Node {
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
    }}
  ]
}

// a long comprehension that is not an argument spans lines without a call
pred plain[n: Node] {
  some {
    x: Node {
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
      x in n.edge
    }
  }
}
