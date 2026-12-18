def work (xs : List Nat) : Nat := Id.run do
  let base := xs.length
  let doubled := base * 2
  let scaled := base * 10
  let offset := doubled + 1
  let shifted := scaled + 2
  let widened := shifted * 2
  pure (offset + widened)
